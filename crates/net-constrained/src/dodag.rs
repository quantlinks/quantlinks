// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! DODAG/RPL-style constrained topology with Trickle timers and cached paths.
//!
//! Uses the ETX * airtime metric, local neighbor broadcast, and proof-of-work
//! gated on-demand path requests. No flat announce flooding or DHT below E2.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "DODAG rank arithmetic and deterministic PoW loops are bounded by validated metrics and difficulty"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;

use net_crypto::hash::sha384;
use net_envelope::Envelope;

use crate::address::{DagNodeId, Handle};
use crate::error::ConstrainedError;
use crate::wire::{WireReader, put_u8, put_u16, put_u64};

/// DODAG identifier length.
pub const DODAG_ID_LEN: usize = 8;
/// Default cached path TTL in virtual milliseconds (5 minutes).
pub const DEFAULT_PATH_CACHE_TTL_MS: u64 = 300_000;
/// Maximum number of `PoW` attempts for deterministic solving.
pub const MAX_POW_ATTEMPTS: u32 = 1_000_000;
/// Domain separator for path-request `PoW`.
const POW_DOMAIN: &[u8] = b"quantlinks.e0.path-request-pow.v1";
/// Fixed encoded length: requester 4 bytes + target 4 bytes + nonce field 8 bytes + difficulty 1 byte.
const POW_REQUEST_LEN: usize = 4 + 4 + 8 + 1;
/// Fixed `PoW` hash input length.
const POW_INPUT_LEN: usize = POW_DOMAIN.len() + POW_REQUEST_LEN;

/// Link metric: expected transmission count * airtime cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkMetric {
    /// Expected transmission count in milli-units (1.0 ETX = 1000).
    pub etx_milli: u32,
    /// Airtime cost per transmission in milliseconds.
    pub airtime_cost_ms: u32,
}

impl LinkMetric {
    /// Creates a validated link metric.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero ETX or airtime cost.
    pub const fn new(etx_milli: u32, airtime_cost_ms: u32) -> Result<Self, ConstrainedError> {
        if etx_milli == 0 || airtime_cost_ms == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "link metric ETX and airtime must be non-zero",
            ));
        }
        Ok(Self {
            etx_milli,
            airtime_cost_ms,
        })
    }

    /// Returns the combined rank cost (`ETX * airtime`).
    #[must_use]
    pub fn cost(self) -> u64 {
        u64::from(self.etx_milli).saturating_mul(u64::from(self.airtime_cost_ms))
    }
}

/// Trickle timer configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrickleConfig {
    /// Minimum interval in virtual milliseconds.
    pub imin_ms: u64,
    /// Maximum interval in virtual milliseconds.
    pub imax_ms: u64,
    /// Redundancy constant k.
    pub k: u32,
}

impl TrickleConfig {
    /// Creates validated Trickle parameters.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero intervals or imax < imin.
    pub const fn new(imin_ms: u64, imax_ms: u64, k: u32) -> Result<Self, ConstrainedError> {
        if imin_ms == 0 || imax_ms < imin_ms {
            return Err(ConstrainedError::InvalidConfig(
                "Trickle requires 0 < imin <= imax",
            ));
        }
        Ok(Self {
            imin_ms,
            imax_ms,
            k,
        })
    }
}

/// Outcome of a Trickle timer tick.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrickleAction {
    /// Timer deadline not reached yet.
    None,
    /// Redundancy below k; broadcast a DIO.
    Transmit,
    /// Suppressed because redundancy is at least k.
    Suppress,
}

/// Deterministic Trickle timer with exponential interval growth.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrickleTimer {
    /// Configuration.
    config: TrickleConfig,
    /// Current interval in virtual milliseconds.
    interval_ms: u64,
    /// Next scheduled timer firing in virtual milliseconds.
    next_fire_ms: u64,
    /// Broadcasts begun in the current interval.
    transmissions: u32,
    /// Whether the timer was started.
    started: bool,
}

impl TrickleTimer {
    /// Creates an unstarted timer.
    #[must_use]
    pub const fn new(config: TrickleConfig) -> Self {
        Self {
            config,
            interval_ms: config.imin_ms,
            next_fire_ms: 0,
            transmissions: 0,
            started: false,
        }
    }

    /// Starts or resets the timer at `now_ms` with a deterministic random value.
    pub const fn start(&mut self, now_ms: u64, rng_value: u64) {
        self.interval_ms = self.config.imin_ms;
        self.transmissions = 0;
        self.next_fire_ms = now_ms.saturating_add(self.sample_delay(rng_value));
        self.started = true;
    }

    /// Returns the current interval in virtual milliseconds.
    #[must_use]
    pub const fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Returns the next scheduled firing time.
    #[must_use]
    pub const fn next_fire_ms(&self) -> u64 {
        self.next_fire_ms
    }

    /// Returns the number of Trickle firings in the current interval.
    #[must_use]
    pub const fn transmissions(&self) -> u32 {
        self.transmissions
    }

    /// Returns the next scheduled interval growth.
    const fn sample_delay(&self, rng_value: u64) -> u64 {
        let half = self.interval_ms / 2;
        if half == 0 {
            return 1;
        }
        half.saturating_add(rng_value % half.saturating_add(1))
    }

    /// Advances to `now_ms` with observed redundant DIO count.
    ///
    /// # Errors
    ///
    /// Returns config errors if the timer was not started.
    pub fn on_tick(
        &mut self,
        now_ms: u64,
        redundancy: u32,
        rng_value: u64,
    ) -> Result<TrickleAction, ConstrainedError> {
        if !self.started {
            return Err(ConstrainedError::InvalidConfig(
                "Trickle timer must be started first",
            ));
        }
        if now_ms < self.next_fire_ms {
            return Ok(TrickleAction::None);
        }
        self.transmissions = self.transmissions.saturating_add(1);
        let action = if redundancy < self.config.k {
            TrickleAction::Transmit
        } else {
            TrickleAction::Suppress
        };
        self.interval_ms = self.interval_ms.saturating_mul(2).min(self.config.imax_ms);
        self.next_fire_ms = now_ms.saturating_add(self.sample_delay(rng_value));
        Ok(action)
    }
}

/// DIO-style local neighbor broadcast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DioMessage {
    /// DODAG identifier.
    pub dodag_id: [u8; DODAG_ID_LEN],
    /// DODAG version.
    pub version: u8,
    /// Node rank.
    pub rank: u64,
    /// Advertising node id.
    pub node: DagNodeId,
    /// Advertising node handle.
    pub handle: Handle,
    /// Current parent, if any.
    pub parent: Option<DagNodeId>,
}

impl DioMessage {
    /// Encodes a DIO message.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if flags are invalid.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(&self.dodag_id);
        put_u8(&mut out, self.version);
        put_u64(&mut out, self.rank);
        out.extend_from_slice(self.node.as_bytes());
        out.extend_from_slice(self.handle.as_bytes());
        match self.parent {
            Some(parent) => {
                put_u8(&mut out, 1);
                out.extend_from_slice(parent.as_bytes());
            }
            None => put_u8(&mut out, 0),
        }
        Ok(out)
    }

    /// Decodes a DIO message strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let dodag_id: [u8; DODAG_ID_LEN] = reader
            .take(DODAG_ID_LEN)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated dodag id"))?;
        let version = reader.u8()?;
        let rank = reader.u64()?;
        let node: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated dio node id"))?;
        let handle: [u8; 8] = reader
            .take(8)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated dio handle"))?;
        let has_parent = reader.u8()?;
        let parent = match has_parent {
            0 => None,
            1 => {
                let parent_bytes: [u8; 4] = reader
                    .take(4)?
                    .try_into()
                    .map_err(|_| ConstrainedError::InvalidEncoding("truncated dio parent"))?;
                Some(DagNodeId::from_bytes(parent_bytes))
            }
            _ => {
                return Err(ConstrainedError::InvalidEncoding("invalid dio parent flag"));
            }
        };
        reader.finish()?;
        Ok(Self {
            dodag_id,
            version,
            rank,
            node: DagNodeId::from_bytes(node),
            handle: Handle::from_bytes(handle),
            parent,
        })
    }
}

/// On-demand path request gated by a proof-of-work nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathRequest {
    /// Requesting node.
    pub requester: DagNodeId,
    /// Target node.
    pub target: DagNodeId,
    /// `PoW` nonce.
    pub nonce: u64,
    /// Required leading zero bits in the SHA-384 digest.
    pub difficulty_bits: u8,
}

impl PathRequest {
    /// Encodes the request.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(self.requester.as_bytes());
        out.extend_from_slice(self.target.as_bytes());
        put_u64(&mut out, self.nonce);
        put_u8(&mut out, self.difficulty_bits);
        out
    }

    /// Decodes a request strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed input or difficulty > 32.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let requester: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated requester"))?;
        let target: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated target"))?;
        let nonce = reader.u64()?;
        let difficulty_bits = reader.u8()?;
        if difficulty_bits > 32 {
            return Err(ConstrainedError::InvalidEncoding(
                "path request difficulty exceeds 32 bits",
            ));
        }
        reader.finish()?;
        Ok(Self {
            requester: DagNodeId::from_bytes(requester),
            target: DagNodeId::from_bytes(target),
            nonce,
            difficulty_bits,
        })
    }

    /// Verifies the proof-of-work gate.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::PolicyRejected`] when proof is insufficient.
    pub fn verify_pow(&self) -> Result<(), ConstrainedError> {
        let digest = pow_digest(self)?;
        if leading_zero_bits(&digest) >= self.difficulty_bits {
            Ok(())
        } else {
            Err(ConstrainedError::PolicyRejected(
                "path request proof-of-work insufficient",
            ))
        }
    }

    /// Solves a path request deterministically by searching nonces.
    ///
    /// # Errors
    ///
    /// Returns config errors for difficulty > 32 or [`ConstrainedError::Timeout`]
    /// if the attempt bound is exhausted.
    pub fn solve(
        requester: DagNodeId,
        target: DagNodeId,
        difficulty_bits: u8,
    ) -> Result<Self, ConstrainedError> {
        if difficulty_bits > 32 {
            return Err(ConstrainedError::InvalidConfig(
                "path request difficulty exceeds 32 bits",
            ));
        }
        let mut payload = [0_u8; POW_INPUT_LEN];
        let requester_offset = POW_DOMAIN.len();
        let target_offset = requester_offset + 4;
        let nonce_offset = target_offset + 4;
        let difficulty_offset = nonce_offset + 8;
        payload[..POW_DOMAIN.len()].copy_from_slice(POW_DOMAIN);
        payload[requester_offset..target_offset].copy_from_slice(requester.as_bytes());
        payload[target_offset..nonce_offset].copy_from_slice(target.as_bytes());
        payload[difficulty_offset] = difficulty_bits;
        for nonce in 0..=u64::from(MAX_POW_ATTEMPTS) {
            payload[nonce_offset..difficulty_offset].copy_from_slice(&nonce.to_be_bytes());
            if let Ok(digest) = sha384(&payload)
                && leading_zero_bits(&digest) >= difficulty_bits
            {
                return Ok(Self {
                    requester,
                    target,
                    nonce,
                    difficulty_bits,
                });
            }
        }
        Err(ConstrainedError::Timeout)
    }
}

/// Writes a path request into a fixed `PoW` hash input buffer.
fn write_pow_payload(request: &PathRequest, payload: &mut [u8; POW_INPUT_LEN]) {
    let requester_offset = POW_DOMAIN.len();
    let target_offset = requester_offset + 4;
    let nonce_offset = target_offset + 4;
    let difficulty_offset = nonce_offset + 8;
    payload[..POW_DOMAIN.len()].copy_from_slice(POW_DOMAIN);
    payload[requester_offset..target_offset].copy_from_slice(request.requester.as_bytes());
    payload[target_offset..nonce_offset].copy_from_slice(request.target.as_bytes());
    payload[nonce_offset..difficulty_offset].copy_from_slice(&request.nonce.to_be_bytes());
    payload[difficulty_offset] = request.difficulty_bits;
}

/// Hashes a path request for its proof-of-work check.
fn pow_digest(request: &PathRequest) -> Result<[u8; 48], ConstrainedError> {
    let mut payload = [0_u8; POW_INPUT_LEN];
    write_pow_payload(request, &mut payload);
    sha384(&payload).map_err(|_| ConstrainedError::Crypto("path request PoW hash failed"))
}

/// Counts leading zero bits in a SHA-384 digest.
fn leading_zero_bits(digest: &[u8; 48]) -> u8 {
    let mut count = 0_u32;
    for byte in digest {
        if *byte == 0 {
            count = count.saturating_add(8);
        } else {
            count = count.saturating_add(byte.leading_zeros());
            break;
        }
    }
    u8::try_from(count).unwrap_or(u8::MAX)
}

/// Cached path response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathResponse {
    /// Requester node.
    pub requester: DagNodeId,
    /// Target node.
    pub target: DagNodeId,
    /// Ordered node path from requester to target.
    pub path: Vec<DagNodeId>,
    /// Cache expiry in virtual milliseconds.
    pub expires_at_ms: u64,
    /// Whether this response came from the path cache.
    pub cache_hit: bool,
}

impl PathResponse {
    /// Encodes the response.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if path length overflows.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(self.requester.as_bytes());
        out.extend_from_slice(self.target.as_bytes());
        let count = u16::try_from(self.path.len())
            .map_err(|_| ConstrainedError::InvalidEncoding("path too long"))?;
        put_u16(&mut out, count);
        for node in &self.path {
            out.extend_from_slice(node.as_bytes());
        }
        put_u64(&mut out, self.expires_at_ms);
        put_u8(&mut out, u8::from(self.cache_hit));
        Ok(out)
    }

    /// Decodes a response strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let requester: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated response requester"))?;
        let target: [u8; 4] = reader
            .take(4)?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated response target"))?;
        let count = usize::from(reader.u16()?);
        if count > 256 {
            return Err(ConstrainedError::InvalidEncoding(
                "path response count exceeds limit",
            ));
        }
        let mut path = Vec::with_capacity(count);
        for _ in 0..count {
            let node: [u8; 4] = reader
                .take(4)?
                .try_into()
                .map_err(|_| ConstrainedError::InvalidEncoding("truncated path node"))?;
            path.push(DagNodeId::from_bytes(node));
        }
        let expires_at_ms = reader.u64()?;
        let hit = reader.u8()?;
        let cache_hit = match hit {
            0 => false,
            1 => true,
            _ => {
                return Err(ConstrainedError::InvalidEncoding(
                    "invalid path response cache flag",
                ));
            }
        };
        reader.finish()?;
        Ok(Self {
            requester: DagNodeId::from_bytes(requester),
            target: DagNodeId::from_bytes(target),
            path,
            expires_at_ms,
            cache_hit,
        })
    }
}

/// Discovery mechanisms and their envelope constraints.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscoveryMechanism {
    /// Local neighbor broadcast (DIO).
    LocalBroadcast,
    /// On-demand path request with `PoW` and cached response.
    OnDemandPathRequest,
    /// DHT discovery (E2+ only).
    Dht,
    /// Flat announce flooding (always forbidden).
    FlatAnnounceFlood,
}

/// Enforces constrained-plane discovery policy: no flat flooding, no DHT below
/// E2, and DODAG local/on-demand discovery allowed at E0/E1.
///
/// # Errors
///
/// Returns [`ConstrainedError::PolicyRejected`] for forbidden combinations.
pub fn ensure_constrained_discovery(
    envelope: Envelope,
    mechanism: DiscoveryMechanism,
) -> Result<(), ConstrainedError> {
    match mechanism {
        DiscoveryMechanism::FlatAnnounceFlood => Err(ConstrainedError::PolicyRejected(
            "flat announce flooding is forbidden on the constrained plane",
        )),
        DiscoveryMechanism::Dht => {
            if envelope >= Envelope::E2 {
                Ok(())
            } else {
                Err(ConstrainedError::PolicyRejected(
                    "DHT discovery requires E2 or above",
                ))
            }
        }
        DiscoveryMechanism::LocalBroadcast | DiscoveryMechanism::OnDemandPathRequest => {
            if envelope <= Envelope::E1 {
                Ok(())
            } else {
                Err(ConstrainedError::PolicyRejected(
                    "constrained DODAG discovery is for E0/E1 paths",
                ))
            }
        }
    }
}

/// Per-node DODAG state.
#[derive(Debug, Clone, PartialEq, Eq)]
struct DodagNodeState {
    /// Short handle for the node.
    handle: Handle,
    /// Rank from root.
    rank: u64,
    /// Selected parent.
    parent: Option<DagNodeId>,
    /// Neighbor set.
    neighbors: BTreeSet<DagNodeId>,
    /// Trickle timer.
    timer: TrickleTimer,
}

/// Cached path entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedPath {
    /// Path response.
    response: PathResponse,
}

/// Statistics for DODAG control overhead and path cache behavior.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DodagStats {
    /// Local DIO broadcasts transmitted.
    pub dio_transmits: u64,
    /// DIO transmissions suppressed by Trickle redundancy.
    pub dio_suppressed: u64,
    /// DIO control bytes emitted.
    pub control_bytes: u64,
    /// Path requests handled.
    pub path_requests: u64,
    /// Path responses served from cache.
    pub path_cache_hits: u64,
    /// Path responses computed.
    pub path_cache_misses: u64,
}

/// DODAG topology and discovery state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dodag {
    /// Root node id.
    root: DagNodeId,
    /// Root handle.
    root_handle: Handle,
    /// DODAG identifier.
    network_id: [u8; DODAG_ID_LEN],
    /// DODAG version.
    version: u8,
    /// Nodes keyed by id.
    nodes: BTreeMap<DagNodeId, DodagNodeState>,
    /// Bidirectional links and metrics.
    links: BTreeMap<(DagNodeId, DagNodeId), LinkMetric>,
    /// Cached path responses.
    path_cache: BTreeMap<(DagNodeId, DagNodeId), CachedPath>,
    /// Trickle configuration.
    trickle_config: TrickleConfig,
    /// Path cache TTL in milliseconds.
    path_cache_ttl_ms: u64,
    /// Receiver-enforced minimum path-request proof-of-work difficulty.
    minimum_request_difficulty: u8,
    /// Current virtual time.
    now_ms: u64,
    /// Control/path statistics.
    stats: DodagStats,
}

impl Dodag {
    /// Creates a DODAG rooted at `root`.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid Trickle config or zero TTL.
    pub fn new(
        root: DagNodeId,
        root_handle: Handle,
        dodag_id: [u8; DODAG_ID_LEN],
        trickle_config: TrickleConfig,
        path_cache_ttl_ms: u64,
    ) -> Result<Self, ConstrainedError> {
        if path_cache_ttl_ms == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "path cache TTL must be non-zero",
            ));
        }
        let timer = TrickleTimer::new(trickle_config);
        let root_state = DodagNodeState {
            handle: root_handle,
            rank: 0,
            parent: None,
            neighbors: BTreeSet::new(),
            timer,
        };
        let mut nodes = BTreeMap::new();
        let _inserted = nodes.insert(root, root_state);
        Ok(Self {
            root,
            root_handle,
            network_id: dodag_id,
            version: 1,
            nodes,
            links: BTreeMap::new(),
            path_cache: BTreeMap::new(),
            trickle_config,
            path_cache_ttl_ms,
            minimum_request_difficulty: 4,
            now_ms: 0,
            stats: DodagStats::default(),
        })
    }

    /// Returns the root node id.
    #[must_use]
    pub const fn root(&self) -> DagNodeId {
        self.root
    }

    /// Returns the root handle.
    #[must_use]
    pub const fn root_handle(&self) -> Handle {
        self.root_handle
    }

    /// Returns the DODAG identifier.
    #[must_use]
    pub const fn dodag_id(&self) -> [u8; DODAG_ID_LEN] {
        self.network_id
    }

    /// Returns the DODAG version.
    #[must_use]
    pub const fn version(&self) -> u8 {
        self.version
    }

    /// Sets the receiver-enforced minimum path-request proof-of-work difficulty.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidConfig`] when difficulty exceeds 32.
    pub const fn set_minimum_request_difficulty(
        &mut self,
        bits: u8,
    ) -> Result<(), ConstrainedError> {
        if bits > 32 {
            return Err(ConstrainedError::InvalidConfig(
                "minimum path request difficulty exceeds 32 bits",
            ));
        }
        self.minimum_request_difficulty = bits;
        Ok(())
    }

    /// Returns the number of nodes.
    #[must_use]
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Returns statistics.
    #[must_use]
    pub const fn stats(&self) -> DodagStats {
        self.stats
    }

    /// Returns current virtual time.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Adds a node.
    ///
    /// # Errors
    ///
    /// Returns config errors for duplicate node ids.
    pub fn add_node(&mut self, id: DagNodeId, handle: Handle) -> Result<(), ConstrainedError> {
        if self.nodes.contains_key(&id) {
            return Err(ConstrainedError::InvalidConfig("duplicate DODAG node"));
        }
        let timer = TrickleTimer::new(self.trickle_config);
        let _inserted = self.nodes.insert(
            id,
            DodagNodeState {
                handle,
                rank: u64::MAX,
                parent: None,
                neighbors: BTreeSet::new(),
                timer,
            },
        );
        Ok(())
    }

    /// Adds or replaces a bidirectional link with the given metric.
    ///
    /// # Errors
    ///
    /// Returns config errors if either endpoint is unknown.
    pub fn add_link(
        &mut self,
        left: DagNodeId,
        right: DagNodeId,
        metric: LinkMetric,
    ) -> Result<(), ConstrainedError> {
        if left == right {
            return Err(ConstrainedError::InvalidConfig(
                "DODAG link endpoints must differ",
            ));
        }
        if !self.nodes.contains_key(&left) || !self.nodes.contains_key(&right) {
            return Err(ConstrainedError::InvalidConfig(
                "DODAG link endpoint is unknown",
            ));
        }
        let _inserted_a = self.links.insert((left, right), metric);
        let _inserted_b = self.links.insert((right, left), metric);
        if let Some(node) = self.nodes.get_mut(&left) {
            let _inserted = node.neighbors.insert(right);
        }
        if let Some(node) = self.nodes.get_mut(&right) {
            let _inserted = node.neighbors.insert(left);
        }
        Ok(())
    }

    /// Removes a bidirectional link.
    pub fn remove_link(&mut self, left: DagNodeId, right: DagNodeId) {
        let _removed_a = self.links.remove(&(left, right));
        let _removed_b = self.links.remove(&(right, left));
        if let Some(node) = self.nodes.get_mut(&left) {
            let _removed = node.neighbors.remove(&right);
        }
        if let Some(node) = self.nodes.get_mut(&right) {
            let _removed = node.neighbors.remove(&left);
        }
    }

    /// Recomputes ranks and parents from the root over current links.
    pub fn build_dodag(&mut self) {
        for node in self.nodes.values_mut() {
            node.rank = u64::MAX;
            node.parent = None;
        }
        if let Some(root) = self.nodes.get_mut(&self.root) {
            root.rank = 0;
            root.parent = None;
        }
        let mut settled: BTreeSet<DagNodeId> = BTreeSet::new();
        let _root_settled = settled.insert(self.root);
        loop {
            let mut best: Option<(DagNodeId, u64, DagNodeId)> = None;
            let mut candidates: Vec<(DagNodeId, u64, DagNodeId)> = Vec::new();
            for (node_id, node) in &self.nodes {
                if settled.contains(node_id) {
                    continue;
                }
                for neighbor in &node.neighbors {
                    let Some(metric) = self.links.get(&(*node_id, *neighbor)) else {
                        continue;
                    };
                    let Some(neighbor_state) = self.nodes.get(neighbor) else {
                        continue;
                    };
                    if neighbor_state.rank == u64::MAX {
                        continue;
                    }
                    let candidate_rank = neighbor_state.rank.saturating_add(metric.cost());
                    candidates.push((*node_id, candidate_rank, *neighbor));
                }
            }
            for (node_id, rank, parent) in candidates {
                let better = match best {
                    Some((_, current_rank, _)) => rank < current_rank,
                    None => true,
                };
                if better {
                    best = Some((node_id, rank, parent));
                }
            }
            let Some((node_id, rank, parent)) = best else {
                break;
            };
            if let Some(node) = self.nodes.get_mut(&node_id) {
                node.rank = rank;
                node.parent = Some(parent);
            }
            let _inserted = settled.insert(node_id);
        }
    }

    /// Returns a node's rank, if it is reachable.
    #[must_use]
    pub fn rank_of(&self, node: &DagNodeId) -> Option<u64> {
        self.nodes
            .get(node)
            .and_then(|state| (state.rank != u64::MAX).then_some(state.rank))
    }

    /// Returns a node's selected parent, if any.
    #[must_use]
    pub fn parent_of(&self, node: &DagNodeId) -> Option<DagNodeId> {
        self.nodes.get(node).and_then(|state| state.parent)
    }

    /// Returns a node's handle.
    #[must_use]
    pub fn handle_of(&self, node: &DagNodeId) -> Option<Handle> {
        self.nodes.get(node).map(|state| state.handle)
    }

    /// Returns the path from root to `node` (inclusive), or `None` if unreachable.
    #[must_use]
    pub fn path_from_root(&self, node: DagNodeId) -> Option<Vec<DagNodeId>> {
        let mut chain = Vec::new();
        let mut current = node;
        let mut guard = 0_usize;
        loop {
            if guard > self.nodes.len() {
                return None;
            }
            guard = guard.saturating_add(1);
            let state = self.nodes.get(&current)?;
            if state.rank == u64::MAX {
                return None;
            }
            chain.push(current);
            match state.parent {
                Some(parent) => current = parent,
                None => break,
            }
        }
        if current != self.root {
            return None;
        }
        chain.reverse();
        Some(chain)
    }

    /// Starts Trickle timers for all nodes at the current virtual time.
    pub fn start_timers(&mut self, rng_seed: u64) {
        for (index, node) in self.nodes.values_mut().enumerate() {
            let rng = rng_seed
                .wrapping_add(u64::try_from(index).unwrap_or(0).wrapping_mul(0x9e37_79b9))
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            node.timer.start(self.now_ms, rng);
        }
    }

    /// Performs a local neighbor Trickle broadcast for `sender`.
    ///
    /// # Errors
    ///
    /// Returns state errors if the sender is unknown or timer is not started.
    pub fn local_broadcast(
        &mut self,
        sender: DagNodeId,
        now_ms: u64,
        rng_value: u64,
    ) -> Result<Option<DioMessage>, ConstrainedError> {
        self.now_ms = now_ms;
        let neighbor_snapshot = self
            .nodes
            .get(&sender)
            .ok_or(ConstrainedError::InvalidConfig("unknown DODAG node"))?
            .neighbors
            .clone();
        let own_rank = self
            .nodes
            .get(&sender)
            .map(|state| state.rank)
            .ok_or(ConstrainedError::InvalidConfig("unknown DODAG node"))?;
        let redundancy = neighbor_snapshot
            .iter()
            .filter(|neighbor| {
                self.nodes
                    .get(neighbor)
                    .is_some_and(|candidate| candidate.rank <= own_rank)
            })
            .count();
        let redundancy_u32 = u32::try_from(redundancy).unwrap_or(u32::MAX);
        let (action, message) = {
            let state = self
                .nodes
                .get_mut(&sender)
                .ok_or(ConstrainedError::InvalidConfig("unknown DODAG node"))?;
            let action = state.timer.on_tick(now_ms, redundancy_u32, rng_value)?;
            let message = if action == TrickleAction::Transmit {
                Some(DioMessage {
                    dodag_id: self.network_id,
                    version: self.version,
                    rank: own_rank,
                    node: sender,
                    handle: state.handle,
                    parent: state.parent,
                })
            } else {
                None
            };
            (action, message)
        };
        match action {
            TrickleAction::Transmit => {
                self.stats.dio_transmits = self.stats.dio_transmits.saturating_add(1);
                if let Some(dio) = &message {
                    let encoded = dio.encode()?;
                    self.stats.control_bytes = self
                        .stats
                        .control_bytes
                        .saturating_add(u64::try_from(encoded.len()).unwrap_or(0));
                }
            }
            TrickleAction::Suppress => {
                self.stats.dio_suppressed = self.stats.dio_suppressed.saturating_add(1);
            }
            TrickleAction::None => {}
        }
        Ok(message)
    }

    /// Processes a received local DIO and updates parent/rank if improved.
    ///
    /// # Errors
    ///
    /// Returns config errors for unknown receiver or incompatible DODAG id/version.
    pub fn on_dio(
        &mut self,
        receiver: DagNodeId,
        dio: &DioMessage,
        now_ms: u64,
        rng_value: u64,
    ) -> Result<bool, ConstrainedError> {
        let incoming_network = dio.dodag_id;
        let local_network = self.network_id;
        if incoming_network != local_network || dio.version != self.version {
            return Err(ConstrainedError::PolicyRejected(
                "DIO DODAG id/version mismatch",
            ));
        }
        if !self.nodes.contains_key(&receiver) || !self.nodes.contains_key(&dio.node) {
            return Err(ConstrainedError::InvalidConfig("unknown DODAG node"));
        }
        let Some(metric) = self.links.get(&(receiver, dio.node)) else {
            return Err(ConstrainedError::PolicyRejected(
                "DIO received from non-neighbor",
            ));
        };
        let offered_rank = dio.rank.saturating_add(metric.cost());
        let mut changed = false;
        if let Some(state) = self.nodes.get_mut(&receiver) {
            let is_better = offered_rank < state.rank
                || (offered_rank == state.rank && state.parent == Some(dio.node));
            if is_better && state.parent != Some(dio.node) {
                state.rank = offered_rank;
                state.parent = Some(dio.node);
                state.timer.start(now_ms, rng_value);
                changed = true;
            }
        }
        self.now_ms = now_ms;
        Ok(changed)
    }

    /// Handles an on-demand path request, verifying `PoW` and using/populating
    /// the bounded path cache.
    ///
    /// # Errors
    ///
    /// Returns `PoW`, existence, or route errors.
    pub fn handle_path_request(
        &mut self,
        request: &PathRequest,
        now_ms: u64,
    ) -> Result<PathResponse, ConstrainedError> {
        if request.difficulty_bits < self.minimum_request_difficulty {
            return Err(ConstrainedError::PolicyRejected(
                "path request proof-of-work difficulty below receiver minimum",
            ));
        }
        request.verify_pow()?;
        if !self.nodes.contains_key(&request.requester) || !self.nodes.contains_key(&request.target)
        {
            return Err(ConstrainedError::InvalidConfig("unknown path endpoint"));
        }
        self.now_ms = now_ms;
        let key = (request.requester, request.target);
        if let Some(cached) = self.path_cache.get(&key)
            && cached.response.expires_at_ms > now_ms
        {
            self.stats.path_requests = self.stats.path_requests.saturating_add(1);
            self.stats.path_cache_hits = self.stats.path_cache_hits.saturating_add(1);
            let mut response = cached.response.clone();
            response.cache_hit = true;
            return Ok(response);
        }
        let path = self.compute_path(request.requester, request.target)?;
        let response = PathResponse {
            requester: request.requester,
            target: request.target,
            path,
            expires_at_ms: now_ms.saturating_add(self.path_cache_ttl_ms),
            cache_hit: false,
        };
        let _inserted = self.path_cache.insert(
            key,
            CachedPath {
                response: response.clone(),
            },
        );
        self.stats.path_requests = self.stats.path_requests.saturating_add(1);
        self.stats.path_cache_misses = self.stats.path_cache_misses.saturating_add(1);
        Ok(response)
    }

    /// Computes a path between two connected nodes through the DODAG tree.
    fn compute_path(
        &self,
        requester: DagNodeId,
        target: DagNodeId,
    ) -> Result<Vec<DagNodeId>, ConstrainedError> {
        if requester == target {
            return Ok(vec![requester]);
        }
        let mut req_up = vec![requester];
        let mut current = requester;
        let mut guard = 0_usize;
        while current != self.root {
            guard = guard.saturating_add(1);
            if guard > self.nodes.len() {
                return Err(ConstrainedError::RouteUnavailable);
            }
            let Some(parent) = self.parent_of(&current) else {
                return Err(ConstrainedError::RouteUnavailable);
            };
            req_up.push(parent);
            current = parent;
        }
        let mut target_up = vec![target];
        let mut target_cursor = target;
        let mut target_guard = 0_usize;
        while target_cursor != self.root {
            target_guard = target_guard.saturating_add(1);
            if target_guard > self.nodes.len() {
                return Err(ConstrainedError::RouteUnavailable);
            }
            let Some(parent) = self.parent_of(&target_cursor) else {
                return Err(ConstrainedError::RouteUnavailable);
            };
            target_up.push(parent);
            target_cursor = parent;
        }
        let mut target_to_lca = Vec::new();
        let mut common_ancestor = None;
        for node in &target_up {
            if req_up.contains(node) {
                common_ancestor = Some(*node);
                break;
            }
            target_to_lca.push(*node);
        }
        let lca_node = common_ancestor.ok_or(ConstrainedError::RouteUnavailable)?;
        let mut path = Vec::new();
        for node in &req_up {
            path.push(*node);
            if *node == lca_node {
                break;
            }
        }
        target_to_lca.reverse();
        path.extend(target_to_lca);
        Ok(path)
    }
}
