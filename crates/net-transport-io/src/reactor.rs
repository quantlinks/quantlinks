// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Live UDP reactor loop coupling `UdpDriver` sockets to datagram handlers.
//!
//! The reactor runs explicit bounded polls so callers can integrate it with a
//! tokio/compio runtime without unbounded blocking, and tracks per-tick
//! backpressure/shutdown metrics for live transport paths.

use alloc::vec::Vec;
use core::net::SocketAddr;

use crate::driver::{OutboundDatagram, UdpDriver};
use crate::error::IoError;

/// Owned outbound datagram queued by a handler for transmission.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedOutboundDatagram {
    /// Destination socket address.
    pub destination: SocketAddr,
    /// Payload bytes.
    pub payload: Vec<u8>,
}

impl OwnedOutboundDatagram {
    /// Creates an owned outbound datagram.
    #[must_use]
    pub fn new(destination: SocketAddr, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            destination,
            payload: payload.into(),
        }
    }
}

/// Callback interface driven by [`UdpReactor`].
pub trait DatagramHandler {
    /// Processes one received datagram.
    ///
    /// # Errors
    ///
    /// Returns an I/O error when processing cannot continue.
    fn handle_datagram(&mut self, source: SocketAddr, payload: &[u8]) -> Result<(), IoError>;

    /// Drains outbound datagrams to send on the next reactor transmit batch.
    fn drain_outbound(&mut self, out: &mut Vec<OwnedOutboundDatagram>);
}

/// Per-reactor cumulative metrics.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReactorStats {
    /// Number of bounded poll ticks executed.
    pub ticks: u64,
    /// Number of datagrams received.
    pub datagrams_received: u64,
    /// Number of received bytes.
    pub bytes_received: u64,
    /// Number of datagrams sent.
    pub datagrams_sent: u64,
    /// Number of sent bytes.
    pub bytes_sent: u64,
    /// Number of ticks where the socket had no buffered datagrams.
    pub would_block_ticks: u64,
}

/// Result summary for one bounded reactor tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ReactorTick {
    /// Datagrams received during the tick.
    pub received: usize,
    /// Datagrams sent during the tick.
    pub sent: usize,
    /// Whether the socket would have blocked (no work available).
    pub idle: bool,
}

/// Bounded live UDP reactor.
#[derive(Debug)]
pub struct UdpReactor<D: UdpDriver> {
    /// Bound UDP driver.
    driver: D,
    /// Maximum datagrams to receive in a single tick.
    max_datagrams_per_batch: usize,
    /// Cumulative statistics.
    stats: ReactorStats,
    /// Outbound datagrams retained after partial sends or transient errors.
    pending_outbound: Vec<OwnedOutboundDatagram>,
    /// Reusable scratch queue for newly drained outbound datagrams.
    drain_scratch: Vec<OwnedOutboundDatagram>,
}

impl<D: UdpDriver> UdpReactor<D> {
    /// Wraps a UDP driver with a bounded per-tick batch size.
    ///
    /// # Errors
    ///
    /// Returns a configuration error when `max_datagrams_per_batch` is zero or
    /// exceeds the driver's maximum accepted batch size.
    pub fn new(driver: D, max_datagrams_per_batch: usize) -> Result<Self, IoError> {
        if max_datagrams_per_batch == 0
            || max_datagrams_per_batch > crate::driver::MAX_DATAGRAMS_PER_BATCH
        {
            return Err(IoError::InvalidConfig(
                "reactor batch size must be between 1 and 64",
            ));
        }
        Ok(Self {
            driver,
            max_datagrams_per_batch,
            stats: ReactorStats::default(),
            pending_outbound: Vec::new(),
            drain_scratch: Vec::new(),
        })
    }

    /// Returns the number of outbound datagrams still awaiting transmission.
    #[must_use]
    pub const fn pending_outbound_len(&self) -> usize {
        self.pending_outbound.len()
    }

    /// Returns the bound driver.
    #[must_use]
    pub const fn driver(&self) -> &D {
        &self.driver
    }

    /// Returns mutable access to the bound driver.
    #[must_use]
    pub const fn driver_mut(&mut self) -> &mut D {
        &mut self.driver
    }

    /// Returns cumulative reactor metrics.
    #[must_use]
    pub const fn stats(&self) -> ReactorStats {
        self.stats
    }

    /// Executes one bounded receive/handle/transmit tick.
    ///
    /// # Errors
    ///
    /// Returns driver errors other than non-blocking `WouldBlock`, or handler
    /// errors.
    pub fn poll_once<H: DatagramHandler>(
        &mut self,
        handler: &mut H,
    ) -> Result<ReactorTick, IoError> {
        self.stats.ticks = self.stats.ticks.saturating_add(1);
        let received = match self.driver.recv_batch(self.max_datagrams_per_batch) {
            Ok(batch) => batch,
            Err(IoError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                self.stats.would_block_ticks = self.stats.would_block_ticks.saturating_add(1);
                Vec::new()
            }
            Err(error) => return Err(error),
        };
        let received_count = received.len();
        for datagram in &received {
            self.stats.datagrams_received = self.stats.datagrams_received.saturating_add(1);
            self.stats.bytes_received = u64::try_from(datagram.payload.len())
                .map_or(self.stats.bytes_received, |bytes| {
                    self.stats.bytes_received.saturating_add(bytes)
                });
            handler.handle_datagram(datagram.source, &datagram.payload)?;
        }

        self.drain_scratch.clear();
        handler.drain_outbound(&mut self.drain_scratch);
        self.pending_outbound.append(&mut self.drain_scratch);
        let mut sent_count = 0_usize;
        if !self.pending_outbound.is_empty() {
            let total_pending = self.pending_outbound.len();
            let dummy_destination = SocketAddr::from(([0, 0, 0, 0], 0));
            let mut offset = 0_usize;
            let send_result = loop {
                let remaining = total_pending.saturating_sub(offset);
                if remaining == 0 {
                    break Ok(sent_count);
                }
                let chunk_len = remaining.min(crate::driver::MAX_DATAGRAMS_PER_BATCH);
                let batch: [OutboundDatagram<'_>; crate::driver::MAX_DATAGRAMS_PER_BATCH] =
                    core::array::from_fn(|index| {
                        if index < chunk_len {
                            self.pending_outbound
                                .get(offset.saturating_add(index))
                                .map_or_else(
                                    || OutboundDatagram::new(dummy_destination, &[]),
                                    |datagram| {
                                        OutboundDatagram::new(
                                            datagram.destination,
                                            datagram.payload.as_slice(),
                                        )
                                    },
                                )
                        } else {
                            OutboundDatagram::new(dummy_destination, &[])
                        }
                    });
                let Some(chunk) = batch.get(..chunk_len) else {
                    break Ok(sent_count);
                };
                match self.driver.send_batch(chunk) {
                    Ok(sent) => {
                        let bounded = sent.min(chunk_len);
                        sent_count = sent_count.saturating_add(bounded);
                        if bounded < chunk_len {
                            break Ok(sent_count);
                        }
                        offset = offset.saturating_add(chunk_len);
                    }
                    Err(error) => break Err(error),
                }
            };
            match send_result {
                Ok(total_sent) => {
                    sent_count = total_sent.min(self.pending_outbound.len());
                    for datagram in self.pending_outbound.iter().take(sent_count) {
                        self.stats.datagrams_sent = self.stats.datagrams_sent.saturating_add(1);
                        self.stats.bytes_sent = u64::try_from(datagram.payload.len())
                            .map_or(self.stats.bytes_sent, |bytes| {
                                self.stats.bytes_sent.saturating_add(bytes)
                            });
                    }
                    drop(self.pending_outbound.drain(..sent_count));
                }
                Err(IoError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    sent_count = 0;
                }
                Err(error) => return Err(error),
            }
        }

        Ok(ReactorTick {
            received: received_count,
            sent: sent_count,
            idle: received_count == 0 && sent_count == 0 && self.pending_outbound.is_empty(),
        })
    }
}
