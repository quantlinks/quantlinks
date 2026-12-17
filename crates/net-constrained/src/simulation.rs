//! Virtual-time multi-hop DODAG simulator: 255-byte MTU, 10-minute RTT,
//! 100+ nodes, lossy channel, per-message byte budgets, and duty-cycle hook.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "virtual-time simulation counters and deterministic RNG are bounded by configured scenario limits"
)]

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use crate::address::{DagNodeId, Handle, ServiceId};
use crate::dodag::{DEFAULT_PATH_CACHE_TTL_MS, Dodag, LinkMetric, PathRequest, TrickleConfig};
use crate::error::ConstrainedError;
use crate::frame::{
    E0_MAX_MTU, E0_MIN_MTU, E0_PARCEL_OVERHEAD, FrameType, ParcelFrame, ParcelHeader,
};
use crate::parcel::{MessageId, Parcel, ParcelEnvelope, ParcelPriority};

/// Simulator MTU in bytes (E0 maximum).
pub const SIM_MTU_BYTES: usize = 255;
/// Simulator default RTT in virtual milliseconds (10 minutes).
pub const SIM_RTT_MS: u64 = 600_000;
/// Default 100+ node DODAG scenario size.
pub const SIM_DEFAULT_NODES: usize = 120;
/// Maximum control bytes budget per node for the bounded-overhead scenario.
pub const MAX_CONTROL_BYTES_PER_NODE: u64 = 512;

/// Duty-cycle hook invoked before each simulated radio transmission.
pub trait DutyCycleHook {
    /// Returns whether `bytes` may be transmitted from `node` at `now_ms`.
    fn allow_transmission(&mut self, node: DagNodeId, bytes: usize, now_ms: u64) -> bool;
}

/// Duty-cycle hook that always permits transmission.
#[derive(Debug, Clone, Copy, Default)]
pub struct AlwaysAllowDutyCycle;

impl DutyCycleHook for AlwaysAllowDutyCycle {
    fn allow_transmission(&mut self, _node: DagNodeId, _bytes: usize, _now_ms: u64) -> bool {
        true
    }
}

/// Deterministic per-node sliding-window duty-cycle budget hook.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DutyCycleBudget {
    /// Window length in virtual milliseconds.
    window_ms: u64,
    /// Maximum transmitted bytes per node per window.
    max_bytes_per_window: usize,
    /// Per-node (window start, bytes used).
    usage: BTreeMap<DagNodeId, (u64, usize)>,
    /// Number of transmissions rejected by the budget.
    rejections: u64,
}

impl DutyCycleBudget {
    /// Creates a duty-cycle budget hook.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero window or bytes.
    pub const fn new(
        window_ms: u64,
        max_bytes_per_window: usize,
    ) -> Result<Self, ConstrainedError> {
        if window_ms == 0 || max_bytes_per_window == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "duty-cycle window and byte budget must be non-zero",
            ));
        }
        Ok(Self {
            window_ms,
            max_bytes_per_window,
            usage: BTreeMap::new(),
            rejections: 0,
        })
    }

    /// Returns the number of rejected transmissions.
    #[must_use]
    pub const fn rejections(&self) -> u64 {
        self.rejections
    }

    /// Returns bytes transmitted by a node in its current window.
    #[must_use]
    pub fn bytes_used(&self, node: &DagNodeId) -> usize {
        self.usage.get(node).map_or(0, |entry| entry.1)
    }
}

impl DutyCycleHook for DutyCycleBudget {
    fn allow_transmission(&mut self, node: DagNodeId, bytes: usize, now_ms: u64) -> bool {
        let entry = self.usage.entry(node).or_insert((now_ms, 0));
        if now_ms >= entry.0.saturating_add(self.window_ms) {
            *entry = (now_ms, 0);
        }
        if entry.1.saturating_add(bytes) > self.max_bytes_per_window {
            self.rejections = self.rejections.saturating_add(1);
            false
        } else {
            entry.1 = entry.1.saturating_add(bytes);
            true
        }
    }
}

/// Virtual-time simulation configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationConfig {
    /// E0 MTU in bytes (64..=255).
    pub mtu_bytes: usize,
    /// Virtual RTT in milliseconds (scenario uses 10 minutes).
    pub rtt_ms: u64,
    /// Deterministic channel loss in permille (0..=1000).
    pub loss_permille: u32,
    /// Number of DODAG nodes (scenario uses 100+).
    pub node_count: usize,
    /// Number of parcel messages sent across the DODAG.
    pub message_count: usize,
    /// Proof-of-work difficulty bits for path requests.
    pub pow_difficulty: u8,
    /// Deterministic RNG seed.
    pub rng_seed: u64,
}

impl Default for SimulationConfig {
    fn default() -> Self {
        Self {
            mtu_bytes: SIM_MTU_BYTES,
            rtt_ms: SIM_RTT_MS,
            loss_permille: 100,
            node_count: SIM_DEFAULT_NODES,
            message_count: 8,
            pow_difficulty: 4,
            rng_seed: 0x51ed_2701_2026_1217,
        }
    }
}

impl SimulationConfig {
    /// Validates simulation parameters.
    ///
    /// # Errors
    ///
    /// Returns config errors for out-of-range parameters.
    pub const fn validate(&self) -> Result<(), ConstrainedError> {
        if self.mtu_bytes < E0_MIN_MTU || self.mtu_bytes > E0_MAX_MTU {
            return Err(ConstrainedError::InvalidConfig(
                "simulation MTU must be within E0 bounds",
            ));
        }
        if self.rtt_ms == 0 {
            return Err(ConstrainedError::InvalidConfig(
                "simulation RTT must be non-zero",
            ));
        }
        if self.loss_permille > 1000 {
            return Err(ConstrainedError::InvalidConfig(
                "simulation loss must be 0..=1000 permille",
            ));
        }
        if self.node_count < 4 || self.message_count == 0 || self.pow_difficulty > 16 {
            return Err(ConstrainedError::InvalidConfig(
                "simulation node/message/PoW parameters out of bounds",
            ));
        }
        Ok(())
    }
}

/// Packet scheduled in the virtual-time lossy channel.
#[derive(Debug, Clone, PartialEq, Eq)]
struct InFlight {
    /// Message identifier.
    message_id: MessageId,
    /// Ordered path nodes still to traverse.
    remaining_nodes: Vec<DagNodeId>,
    /// Frame bytes on wire.
    frame_bytes: usize,
    /// Arrival time at next hop.
    arrival_ms: u64,
    /// Hops traversed so far.
    hops_traversed: usize,
}

/// Simulation report with per-message byte budget and control overhead data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationReport {
    /// Configured node count.
    pub node_count: usize,
    /// Messages delivered end-to-end.
    pub delivered: usize,
    /// Messages dropped by channel loss.
    pub dropped: usize,
    /// Transmissions rejected by duty-cycle hook.
    pub duty_cycle_rejections: u64,
    /// Total control-plane bytes emitted.
    pub control_bytes: u64,
    /// Total data-plane bytes across hops.
    pub data_bytes: u64,
    /// Largest single frame in bytes.
    pub max_frame_bytes: usize,
    /// Largest hop count for a data message.
    pub max_hop_count: usize,
    /// Path requests handled by the DODAG.
    pub path_requests: u64,
    /// Path responses served from cache.
    pub path_cache_hits: u64,
    /// Per-message transmitted bytes across hops.
    pub bytes_by_message: BTreeMap<MessageId, u64>,
    /// Virtual elapsed milliseconds.
    pub elapsed_ms: u64,
    /// Whether every frame respected the configured MTU.
    pub all_frames_within_mtu: bool,
    /// Whether every per-message budget was respected.
    pub all_messages_within_budget: bool,
    /// Whether control overhead stayed within the per-node bound.
    pub control_overhead_bounded: bool,
}

/// Deterministic virtual-time multi-hop simulator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualTimeSimulator {
    /// Configuration.
    config: SimulationConfig,
    /// DODAG topology/discovery state.
    dodag: Dodag,
    /// Virtual time.
    now_ms: u64,
    /// In-flight packets.
    in_flight: Vec<InFlight>,
    /// Deterministic RNG state.
    rng_state: u64,
    /// Report under construction.
    report: SimulationReport,
}

impl VirtualTimeSimulator {
    /// Creates a simulator with a 100+ node DODAG and lossy virtual channel.
    ///
    /// # Errors
    ///
    /// Returns config or DODAG construction errors.
    pub fn new(config: SimulationConfig) -> Result<Self, ConstrainedError> {
        config.validate()?;
        let dodag_id = *b"QLDODAG1";
        let root_handle = handle_for_node(0);
        let trickle = TrickleConfig::new(1_000, 65_536, 2)?;
        let mut dodag = Dodag::new(
            DagNodeId::from_u32(0),
            root_handle,
            dodag_id,
            trickle,
            DEFAULT_PATH_CACHE_TTL_MS,
        )?;
        for index in 1..config.node_count {
            dodag.add_node(dag_node(index)?, handle_for_node(index))?;
        }
        for index in 1..config.node_count {
            let parent = (index.saturating_sub(1)) / 3;
            let etx =
                1_000_u32.saturating_add(u32::try_from(index % 9).unwrap_or(0).saturating_mul(75));
            let airtime = 20_u32.saturating_add(u32::try_from(index % 7).unwrap_or(0));
            let metric = LinkMetric::new(etx, airtime)?;
            dodag.add_link(dag_node(parent)?, dag_node(index)?, metric)?;
        }
        dodag.build_dodag();
        dodag.start_timers(config.rng_seed);
        let report = SimulationReport {
            node_count: config.node_count,
            delivered: 0,
            dropped: 0,
            duty_cycle_rejections: 0,
            control_bytes: 0,
            data_bytes: 0,
            max_frame_bytes: 0,
            max_hop_count: 0,
            path_requests: 0,
            path_cache_hits: 0,
            bytes_by_message: BTreeMap::new(),
            elapsed_ms: 0,
            all_frames_within_mtu: true,
            all_messages_within_budget: true,
            control_overhead_bounded: true,
        };
        Ok(Self {
            config,
            dodag,
            now_ms: 0,
            in_flight: Vec::new(),
            rng_state: config.rng_seed,
            report,
        })
    }

    /// Returns current virtual time.
    #[must_use]
    pub const fn now_ms(&self) -> u64 {
        self.now_ms
    }

    /// Returns the DODAG.
    #[must_use]
    pub const fn dodag(&self) -> &Dodag {
        &self.dodag
    }

    /// Advances the deterministic xorshift RNG.
    const fn next_random(&mut self) -> u64 {
        let mut value = self.rng_state;
        value ^= value.wrapping_shl(13);
        value ^= value.wrapping_shr(7);
        value ^= value.wrapping_shl(17);
        self.rng_state = value;
        value
    }

    /// Runs the offline 100+ node DODAG scenario with bounded control overhead,
    /// path requests, lossy multi-hop delivery, and duty-cycle hook checks.
    ///
    /// # Errors
    ///
    /// Returns DODAG/simulation errors for invalid scenario state.
    pub fn run(
        mut self,
        hook: &mut impl DutyCycleHook,
    ) -> Result<SimulationReport, ConstrainedError> {
        // Bounded DODAG control rounds: local neighbor broadcasts via Trickle.
        for round in 0..3_u64 {
            let time = self.now_ms;
            for index in 0..self.config.node_count {
                let node = dag_node(index)?;
                let rng = self.next_random();
                if let Some(dio) = self.dodag.local_broadcast(node, time, rng)? {
                    let encoded = dio.encode()?;
                    let bytes = encoded.len();
                    if hook.allow_transmission(node, bytes, time) {
                        self.report.control_bytes = self
                            .report
                            .control_bytes
                            .saturating_add(u64::try_from(bytes).unwrap_or(0));
                    } else {
                        self.report.duty_cycle_rejections =
                            self.report.duty_cycle_rejections.saturating_add(1);
                    }
                }
            }
            // Advance to the next Trickle rough interval (bounded virtual step).
            self.now_ms = self
                .now_ms
                .saturating_add(1_000_u64.saturating_mul(round.saturating_add(1)));
        }

        // Build data messages across the DODAG using PoW-gated path requests.
        for message_index in 0..self.config.message_count {
            let target = DagNodeId::from_u32(0);
            let requester_index = self
                .config
                .node_count
                .saturating_sub(1)
                .saturating_sub(message_index % 5);
            let requester = dag_node(requester_index)?;
            let request = PathRequest::solve(requester, target, self.config.pow_difficulty)?;
            let response = self.dodag.handle_path_request(&request, self.now_ms)?;
            if response.path.len() < 2 {
                return Err(ConstrainedError::RouteUnavailable);
            }
            let hop_count = response.path.len().saturating_sub(1);
            self.report.max_hop_count = self.report.max_hop_count.max(hop_count);
            let payload = vec![u8::try_from(message_index % 251).unwrap_or(0); 48];
            let label = "phase10-sim";
            let message_id = MessageId::derive(label, &payload)?;
            let source_handle = self
                .dodag
                .handle_of(&requester)
                .ok_or(ConstrainedError::RouteUnavailable)?;
            let destination_handle = self.dodag.root_handle();
            let envelope = ParcelEnvelope {
                message_id,
                source: source_handle,
                destination: destination_handle,
                expiry_ms: self.now_ms.saturating_add(86_400_000),
                priority: ParcelPriority::Normal,
                custody: true,
                sequence: u64::try_from(message_index).unwrap_or(0).saturating_add(1),
            };
            let parcel = Parcel { envelope, payload };
            let parcel_bytes = parcel.encode()?;
            let max_payload = self.config.mtu_bytes.saturating_sub(E0_PARCEL_OVERHEAD);
            if parcel_bytes.len() > max_payload {
                return Err(ConstrainedError::InvalidConfig(
                    "simulation parcel exceeds MTU payload budget",
                ));
            }
            let header = ParcelHeader::new(
                FrameType::Data,
                0,
                15,
                0,
                0x0001,
                u16::try_from(message_index).unwrap_or(0),
            )?;
            let frame = ParcelFrame::new(
                header,
                u16::try_from(message_index).unwrap_or(0),
                parcel_bytes,
                [0_u8; 16],
            );
            let encoded = frame.encode()?;
            let frame_bytes = encoded.len();
            if frame_bytes > self.config.mtu_bytes {
                self.report.all_frames_within_mtu = false;
            }
            self.report.max_frame_bytes = self.report.max_frame_bytes.max(frame_bytes);
            let budget = u64::try_from(frame_bytes)
                .unwrap_or(u64::MAX)
                .saturating_mul(u64::try_from(hop_count).unwrap_or(u64::MAX));
            let _inserted = self.report.bytes_by_message.insert(message_id, budget);
            let mut remaining = response.path;
            let first = remaining.first().copied().unwrap_or(requester);
            let _removed = remaining.remove(0);
            let tx_bytes = frame_bytes;
            if hook.allow_transmission(first, tx_bytes, self.now_ms) {
                let delay = self.config.rtt_ms / 2;
                self.in_flight.push(InFlight {
                    message_id,
                    remaining_nodes: remaining,
                    frame_bytes,
                    arrival_ms: self.now_ms.saturating_add(delay),
                    hops_traversed: 0,
                });
            } else {
                self.report.duty_cycle_rejections =
                    self.report.duty_cycle_rejections.saturating_add(1);
                self.report.dropped = self.report.dropped.saturating_add(1);
            }
        }

        // Drain in-flight packets on the lossy virtual-time channel.
        while !self.in_flight.is_empty() {
            let next_index = self
                .in_flight
                .iter()
                .enumerate()
                .min_by_key(|(_, packet)| packet.arrival_ms)
                .map(|(index, _)| index)
                .ok_or(ConstrainedError::RouteUnavailable)?;
            let packet = self
                .in_flight
                .get(next_index)
                .cloned()
                .ok_or(ConstrainedError::RouteUnavailable)?;
            let _removed = self.in_flight.remove(next_index);
            self.now_ms = self.now_ms.max(packet.arrival_ms);
            let random = self.next_random();
            let loss_threshold = u64::from(self.config.loss_permille);
            if random % 1_000 < loss_threshold && !packet.remaining_nodes.is_empty() {
                self.report.dropped = self.report.dropped.saturating_add(1);
                continue;
            }
            self.report.data_bytes = self
                .report
                .data_bytes
                .saturating_add(u64::try_from(packet.frame_bytes).unwrap_or(0));
            let mut next_nodes = packet.remaining_nodes.clone();
            let current_hop = next_nodes.first().copied();
            let _removed_hop = if current_hop.is_some() {
                next_nodes.remove(0);
                true
            } else {
                false
            };
            if packet.remaining_nodes.is_empty() {
                self.report.delivered = self.report.delivered.saturating_add(1);
                continue;
            }
            let Some(next_node) = current_hop else {
                self.report.delivered = self.report.delivered.saturating_add(1);
                continue;
            };
            if hook.allow_transmission(next_node, packet.frame_bytes, self.now_ms) {
                let delay = self.config.rtt_ms / 2;
                self.in_flight.push(InFlight {
                    message_id: packet.message_id,
                    remaining_nodes: next_nodes,
                    frame_bytes: packet.frame_bytes,
                    arrival_ms: self.now_ms.saturating_add(delay),
                    hops_traversed: packet.hops_traversed.saturating_add(1),
                });
            } else {
                self.report.duty_cycle_rejections =
                    self.report.duty_cycle_rejections.saturating_add(1);
                self.report.dropped = self.report.dropped.saturating_add(1);
            }
        }
        let stats = self.dodag.stats();
        self.report.path_requests = stats.path_requests;
        self.report.path_cache_hits = stats.path_cache_hits;
        self.report.control_bytes = self.report.control_bytes.max(stats.control_bytes);
        self.report.elapsed_ms = self.now_ms;
        let mtu = u64::try_from(self.config.mtu_bytes).unwrap_or(0);
        self.report.all_messages_within_budget =
            self.report.bytes_by_message.values().all(|bytes| {
                let hops = if self.report.max_hop_count == 0 {
                    1
                } else {
                    u64::try_from(self.report.max_hop_count).unwrap_or(1)
                };
                *bytes <= mtu.saturating_mul(hops.max(1))
            });
        self.report.control_overhead_bounded = self.report.control_bytes
            <= (u64::try_from(self.config.node_count).unwrap_or(0))
                .saturating_mul(MAX_CONTROL_BYTES_PER_NODE);
        Ok(self.report)
    }
}

/// Converts a scenario node index into a DAG node id.
fn dag_node(index: usize) -> Result<DagNodeId, ConstrainedError> {
    let value = u32::try_from(index)
        .map_err(|_| ConstrainedError::InvalidConfig("simulation node index overflow"))?;
    Ok(DagNodeId::from_u32(value))
}

/// Builds deterministic 8-byte handles for simulated nodes.
fn handle_for_node(index: usize) -> Handle {
    let value = u64::try_from(index).unwrap_or(0).wrapping_add(1);
    let mut bytes = [0_u8; 8];
    bytes[..8].copy_from_slice(&value.to_be_bytes());
    Handle::from_bytes(bytes)
}

/// Default service id used by simulator fixtures.
#[must_use]
pub const fn simulation_service() -> ServiceId {
    ServiceId::new(1)
}

/// Returns the parcel frame overhead constant for scenario assertions.
#[must_use]
pub const fn simulation_overhead() -> usize {
    E0_PARCEL_OVERHEAD
}
