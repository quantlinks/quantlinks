// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Multi-flow connection sharding over independent local UDP sockets.

use core::net::SocketAddr;

use crate::config::SocketConfig;
use crate::driver::{MAX_UDP_PAYLOAD_BYTES, OutboundDatagram, UdpDriver};
use crate::error::IoError;
use crate::offload::{OffloadCapabilities, OffloadPlan};
use crate::platform::PlatformDriver;

/// Default bulk chunk size (one conservative QUIC-sized datagram).
pub const DEFAULT_CHUNK_BYTES: usize = 1_200;
/// Maximum supported shard connections.
pub const MAX_SHARDS: usize = 64;

/// Shard identifier used for deterministic striping and worker isolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShardId(u32);

impl ShardId {
    /// Creates a shard identifier.
    #[must_use]
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the raw shard index.
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }
}

/// Sharding configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShardConfig {
    /// Number of parallel QUIC connections/sockets.
    pub connections: usize,
    /// Payload chunk size in bytes.
    pub chunk_size: usize,
    /// Socket configuration applied to every shard.
    pub socket: SocketConfig,
}

impl ShardConfig {
    /// Creates a sharding configuration with default socket options.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for zero or excessive shard counts or
    /// chunk sizes.
    pub fn new(connections: usize, chunk_size: usize) -> Result<Self, IoError> {
        let config = Self {
            connections,
            chunk_size,
            socket: SocketConfig::default(),
        };
        config.validate()?;
        Ok(config)
    }

    /// Validates shard counts and chunk sizing.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for invalid values.
    pub fn validate(&self) -> Result<(), IoError> {
        if self.connections == 0 || self.connections > MAX_SHARDS {
            return Err(IoError::InvalidConfig(
                "shard connection count must be between 1 and 64",
            ));
        }
        if self.chunk_size == 0 || self.chunk_size > MAX_UDP_PAYLOAD_BYTES {
            return Err(IoError::InvalidConfig(
                "chunk size must be between 1 and 65535 bytes",
            ));
        }
        self.socket.validate()
    }
}

/// One planned chunk assigned to a shard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChunkPlan {
    /// Zero-based chunk index.
    pub chunk_index: usize,
    /// Byte offset in the source payload.
    pub offset: usize,
    /// Chunk length in bytes.
    pub length: usize,
    /// Assigned shard.
    pub shard: ShardId,
}

/// Deterministically stripes `total_len` bytes across shards round-robin.
///
/// # Errors
///
/// Returns [`IoError::InvalidConfig`] when the shard configuration is invalid.
pub fn plan_striped_chunks(
    total_len: usize,
    config: &ShardConfig,
) -> Result<Vec<ChunkPlan>, IoError> {
    config.validate()?;
    let chunk_count = total_len.div_ceil(config.chunk_size);
    let mut plans = Vec::with_capacity(chunk_count);
    for index in 0..chunk_count {
        let offset = index.saturating_mul(config.chunk_size);
        let remaining = total_len.saturating_sub(offset);
        let length = remaining.min(config.chunk_size);
        let shard_index = index.checked_rem(config.connections).unwrap_or(0);
        let shard_u32 = u32::try_from(shard_index)
            .map_err(|_| IoError::InvalidConfig("shard index exceeds u32"))?;
        plans.push(ChunkPlan {
            chunk_index: index,
            offset,
            length,
            shard: ShardId::new(shard_u32),
        });
    }
    Ok(plans)
}

/// Worker slot assigned to a shard for per-connection isolation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkerSlot {
    /// Shard handled by this worker.
    pub shard: ShardId,
    /// Distinct worker slot index.
    pub worker_index: usize,
}

/// Per-shard send statistics.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShardSendStats {
    /// Shard identifier.
    pub shard: ShardId,
    /// Local bound address of the shard socket.
    pub local_addr: SocketAddr,
    /// Number of chunks sent on this shard.
    pub chunks_sent: usize,
    /// Number of bytes sent on this shard.
    pub bytes_sent: usize,
}

/// Report returned by a bulk striped send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BulkSendReport {
    /// Total chunks sent.
    pub chunks_sent: usize,
    /// Total payload bytes sent.
    pub bytes_sent: usize,
    /// Per-shard statistics in shard order.
    pub shards: Vec<ShardSendStats>,
}

/// One shard's dedicated socket and assigned worker slot.
#[derive(Debug)]
struct Shard {
    /// Shard identifier.
    id: ShardId,
    /// Dedicated platform UDP driver bound to its own local socket.
    driver: PlatformDriver,
}

/// A set of parallel connections striped for bulk transfer or VPN flows.
#[derive(Debug)]
pub struct BulkFlowSet {
    /// Validated sharding configuration.
    config: ShardConfig,
    /// Dedicated shards/sockets.
    shards: Vec<Shard>,
    /// Per-shard destination socket.
    destinations: Vec<SocketAddr>,
}

impl BulkFlowSet {
    /// Binds one independent local socket per shard and validates destinations.
    ///
    /// # Errors
    ///
    /// Returns configuration errors if the shard count or destination count
    /// mismatch, or OS socket bind errors.
    pub fn bind(
        config: ShardConfig,
        bind_addr: SocketAddr,
        destinations: Vec<SocketAddr>,
    ) -> Result<Self, IoError> {
        config.validate()?;
        if destinations.len() != config.connections {
            return Err(IoError::InvalidConfig(
                "destination count must equal shard connection count",
            ));
        }
        let mut shards = Vec::with_capacity(config.connections);
        for index in 0..config.connections {
            let shard_u32 = u32::try_from(index)
                .map_err(|_| IoError::InvalidConfig("shard index exceeds u32"))?;
            let driver = PlatformDriver::bind(bind_addr, &config.socket)?;
            shards.push(Shard {
                id: ShardId::new(shard_u32),
                driver,
            });
        }
        Ok(Self {
            config,
            shards,
            destinations,
        })
    }

    /// Returns the number of shards.
    #[must_use]
    pub const fn shard_count(&self) -> usize {
        self.shards.len()
    }

    /// Returns the local socket addresses, one distinct socket per shard.
    #[must_use]
    pub fn local_addrs(&self) -> Vec<SocketAddr> {
        self.shards
            .iter()
            .filter_map(|shard| shard.driver.local_addr().ok())
            .collect()
    }

    /// Returns the offload capabilities of a shard.
    #[must_use]
    pub fn shard_capabilities(&self, shard: ShardId) -> Option<OffloadCapabilities> {
        self.shards
            .iter()
            .find(|entry| entry.id == shard)
            .map(|entry| entry.driver.offload_capabilities())
    }

    /// Returns the effective offload plan of a shard.
    #[must_use]
    pub fn shard_plan(&self, shard: ShardId) -> Option<OffloadPlan> {
        self.shards
            .iter()
            .find(|entry| entry.id == shard)
            .map(|entry| entry.driver.offload_plan())
    }

    /// Assigns each connection a distinct worker slot for packet/AEAD isolation.
    #[must_use]
    pub fn worker_slots(&self) -> Vec<WorkerSlot> {
        self.shards
            .iter()
            .enumerate()
            .map(|(index, shard)| WorkerSlot {
                shard: shard.id,
                worker_index: index,
            })
            .collect()
    }

    /// Stripes a payload into chunks and sends each chunk on its assigned shard.
    ///
    /// # Errors
    ///
    /// Returns planning or OS send errors. Partial sends are reported as an
    /// error from the failing shard.
    pub fn send_payload(&mut self, payload: &[u8]) -> Result<BulkSendReport, IoError> {
        self.config.validate()?;
        let chunk_size = self.config.chunk_size;
        let chunk_count = payload.len().div_ceil(chunk_size);
        let shard_count = self.shards.len();
        let mut per_shard_chunks = alloc::vec![0_usize; shard_count];
        let mut per_shard_bytes = alloc::vec![0_usize; shard_count];
        let mut batch: Vec<OutboundDatagram<'_>> = Vec::with_capacity(chunk_count);

        // Round-robin striping means shard `shard_offset` owns chunk indices
        // `shard_offset, shard_offset + shard_count, ...`.
        for shard_offset in 0..shard_count {
            let Some(shard) = self.shards.get(shard_offset) else {
                continue;
            };
            let destination = self
                .destinations
                .get(shard_offset)
                .copied()
                .ok_or(IoError::InvalidConfig("destination missing for shard"))?;
            batch.clear();
            let mut chunk_index = shard_offset;
            while chunk_index < chunk_count {
                let offset = chunk_index.saturating_mul(chunk_size);
                let remaining = payload.len().saturating_sub(offset);
                let length = remaining.min(chunk_size);
                let Some(chunk) = payload.get(offset..offset.saturating_add(length)) else {
                    return Err(IoError::InvalidConfig("chunk plan out of bounds"));
                };
                batch.push(OutboundDatagram::new(destination, chunk));
                chunk_index = chunk_index.saturating_add(shard_count);
            }
            let sent = shard.driver.send_batch(&batch)?;
            let bytes: usize = batch
                .iter()
                .take(sent)
                .map(|datagram| datagram.payload.len())
                .sum();
            if let Some(slot) = per_shard_chunks.get_mut(shard_offset) {
                *slot = sent;
            }
            if let Some(slot) = per_shard_bytes.get_mut(shard_offset) {
                *slot = bytes;
            }
            if sent < batch.len() {
                return Err(IoError::Io(std::io::Error::new(
                    std::io::ErrorKind::WriteZero,
                    "partial shard batch send",
                )));
            }
        }
        let mut stats = Vec::with_capacity(shard_count);
        let mut total_chunks = 0_usize;
        let mut total_bytes = 0_usize;
        for (index, shard) in self.shards.iter().enumerate() {
            let local_addr = shard.driver.local_addr()?;
            let chunks = per_shard_chunks.get(index).copied().unwrap_or(0);
            let bytes = per_shard_bytes.get(index).copied().unwrap_or(0);
            total_chunks = total_chunks.saturating_add(chunks);
            total_bytes = total_bytes.saturating_add(bytes);
            stats.push(ShardSendStats {
                shard: shard.id,
                local_addr,
                chunks_sent: chunks,
                bytes_sent: bytes,
            });
        }
        Ok(BulkSendReport {
            chunks_sent: total_chunks,
            bytes_sent: total_bytes,
            shards: stats,
        })
    }
}
