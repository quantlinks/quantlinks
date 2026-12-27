// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Profile C garlic tunnel cells, garlic bundling, session multiplexing,
//! sans-io tunnel build/teardown state machine, and unidirectional traffic
//! simulation.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "cell framing and simulation counters are bounded by validated cell/bundle size limits"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::OverlayError;
use crate::mesh::MeshNodeId;
use crate::wire::{OverlayReader, put_bytes, put_u8};

/// Garlic/tunnel cell magic.
pub const TUNNEL_CELL_MAGIC: [u8; 4] = *b"QLTC";
/// Tunnel cell format version.
pub const TUNNEL_CELL_VERSION: u8 = 1;
/// Maximum payload bytes in one tunnel cell.
pub const MAX_TUNNEL_CELL_PAYLOAD: usize = 1_400;
/// Maximum encoded tunnel cell bytes.
pub const MAX_TUNNEL_CELL_BYTES: usize = 2_048;
/// Number of hops in Profile C unidirectional tunnels.
pub const PROFILE_C_HOPS: usize = 3;
/// Maximum cloves in one garlic bundle.
pub const MAX_GARLIC_CLOVES: usize = 32;
/// Maximum payload bytes in one garlic clove.
pub const MAX_CLOVE_PAYLOAD: usize = 1_024;
/// Maximum encoded garlic bundle bytes.
pub const MAX_GARLIC_BUNDLE_BYTES: usize = 8_192;
/// Maximum session multiplexer stream IDs.
pub const MAX_SESSION_STREAMS: usize = 256;

/// Tunnel cell command tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelCommand {
    /// Create first tunnel hop.
    Create,
    /// Created acknowledgement.
    Created,
    /// Extend tunnel to next hop.
    Extend,
    /// Extended acknowledgement.
    Extended,
    /// Relay cell.
    Relay,
    /// Garlic data cell.
    Data,
    /// Destroy hop/tunnel.
    Destroy,
    /// Destroyed acknowledgement.
    Destroyed,
}

impl TunnelCommand {
    /// Returns the wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Create => 1,
            Self::Created => 2,
            Self::Extend => 3,
            Self::Extended => 4,
            Self::Relay => 5,
            Self::Data => 6,
            Self::Destroy => 7,
            Self::Destroyed => 8,
        }
    }

    /// Parses a wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for unknown tags.
    pub const fn from_u8(tag: u8) -> Result<Self, OverlayError> {
        match tag {
            1 => Ok(Self::Create),
            2 => Ok(Self::Created),
            3 => Ok(Self::Extend),
            4 => Ok(Self::Extended),
            5 => Ok(Self::Relay),
            6 => Ok(Self::Data),
            7 => Ok(Self::Destroy),
            8 => Ok(Self::Destroyed),
            _ => Err(OverlayError::InvalidEncoding("unknown tunnel command")),
        }
    }
}

/// Parsed or encoded tunnel cell frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelCell {
    /// Circuit/tunnel identifier.
    pub circuit_id: u32,
    /// Per-tunnel cell sequence.
    pub sequence: u64,
    /// Cell command.
    pub command: TunnelCommand,
    /// Opaque payload (typically a garlic bundle or handshake material).
    pub payload: Vec<u8>,
}

impl TunnelCell {
    /// Encodes the cell canonically.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] when payload exceeds limits.
    pub fn encode(&self) -> Result<Vec<u8>, OverlayError> {
        if self.payload.len() > MAX_TUNNEL_CELL_PAYLOAD {
            return Err(OverlayError::InvalidEncoding(
                "tunnel cell payload exceeds limit",
            ));
        }
        let mut out = Vec::new();
        out.extend_from_slice(&TUNNEL_CELL_MAGIC);
        put_u8(&mut out, TUNNEL_CELL_VERSION);
        out.extend_from_slice(&self.circuit_id.to_be_bytes());
        out.extend_from_slice(&self.sequence.to_be_bytes());
        put_u8(&mut out, self.command.to_u8());
        put_bytes(&mut out, &self.payload)?;
        if out.len() > MAX_TUNNEL_CELL_BYTES {
            return Err(OverlayError::InvalidEncoding("tunnel cell too large"));
        }
        Ok(out)
    }

    /// Decodes a cell strictly from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed/oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_TUNNEL_CELL_BYTES {
            return Err(OverlayError::InvalidEncoding("tunnel cell too large"));
        }
        let mut reader = OverlayReader::new(bytes);
        let magic = reader.take(4)?;
        if magic != TUNNEL_CELL_MAGIC {
            return Err(OverlayError::InvalidEncoding("invalid tunnel cell magic"));
        }
        let version = reader.u8()?;
        if version != TUNNEL_CELL_VERSION {
            return Err(OverlayError::InvalidEncoding(
                "unsupported tunnel cell version",
            ));
        }
        let circuit_id = reader.u32()?;
        let sequence = reader.u64()?;
        let command = TunnelCommand::from_u8(reader.u8()?)?;
        let payload = reader.bytes()?;
        if payload.len() > MAX_TUNNEL_CELL_PAYLOAD {
            return Err(OverlayError::InvalidEncoding(
                "tunnel cell payload exceeds limit",
            ));
        }
        reader.finish()?;
        Ok(Self {
            circuit_id,
            sequence,
            command,
            payload,
        })
    }
}

/// One stream payload inside a garlic bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarlicClove {
    /// Multiplexed stream ID.
    pub stream_id: u32,
    /// Payload bytes for this stream.
    pub payload: Vec<u8>,
}

/// Garlic bundle carrying one or more multiplexed stream cloves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GarlicBundle {
    /// Bundled cloves.
    pub cloves: Vec<GarlicClove>,
}

impl GarlicBundle {
    /// Encodes the bundle canonically.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for empty/oversized bundles.
    pub fn encode(&self) -> Result<Vec<u8>, OverlayError> {
        if self.cloves.is_empty() || self.cloves.len() > MAX_GARLIC_CLOVES {
            return Err(OverlayError::InvalidEncoding(
                "garlic bundle clove count out of bounds",
            ));
        }
        let mut out = Vec::new();
        put_u8(&mut out, 1);
        out.extend_from_slice(
            &u16::try_from(self.cloves.len())
                .unwrap_or(u16::MAX)
                .to_be_bytes(),
        );
        for clove in &self.cloves {
            if clove.payload.len() > MAX_CLOVE_PAYLOAD {
                return Err(OverlayError::InvalidEncoding(
                    "garlic clove payload exceeds limit",
                ));
            }
            out.extend_from_slice(&clove.stream_id.to_be_bytes());
            let len = u16::try_from(clove.payload.len()).unwrap_or(u16::MAX);
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(&clove.payload);
        }
        if out.len() > MAX_GARLIC_BUNDLE_BYTES {
            return Err(OverlayError::InvalidEncoding("garlic bundle too large"));
        }
        Ok(out)
    }

    /// Decodes a bundle strictly from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, OverlayError> {
        if bytes.len() > MAX_GARLIC_BUNDLE_BYTES {
            return Err(OverlayError::InvalidEncoding("garlic bundle too large"));
        }
        let mut reader = OverlayReader::new(bytes);
        let version = reader.u8()?;
        if version != 1 {
            return Err(OverlayError::InvalidEncoding(
                "unsupported garlic bundle version",
            ));
        }
        let count = usize::from(reader.u16()?);
        if count == 0 || count > MAX_GARLIC_CLOVES {
            return Err(OverlayError::InvalidEncoding(
                "garlic bundle clove count out of bounds",
            ));
        }
        let mut cloves = Vec::with_capacity(count);
        for _ in 0..count {
            let stream_id = reader.u32()?;
            let len = usize::from(reader.u16()?);
            if len > MAX_CLOVE_PAYLOAD {
                return Err(OverlayError::InvalidEncoding(
                    "garlic clove payload exceeds limit",
                ));
            }
            let payload = reader.take(len)?.to_vec();
            cloves.push(GarlicClove { stream_id, payload });
        }
        reader.finish()?;
        Ok(Self { cloves })
    }
}

/// Session multiplexer mapping named sessions to tunnel stream IDs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionMux {
    /// Next stream ID to allocate.
    next_stream_id: u32,
    /// Stream ID to session name mapping.
    sessions: BTreeMap<u32, String>,
    /// Reverse session name mapping to prevent duplicate names.
    names: BTreeSet<String>,
}

impl Default for SessionMux {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionMux {
    /// Creates an empty session multiplexer.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            next_stream_id: 1,
            sessions: BTreeMap::new(),
            names: BTreeSet::new(),
        }
    }

    /// Opens a named session and returns its multiplexed stream ID.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for empty/duplicate names or
    /// stream exhaustion.
    pub fn open_session(&mut self, name: &str) -> Result<u32, OverlayError> {
        if name.is_empty() {
            return Err(OverlayError::InvalidConfig(
                "session name must be non-empty",
            ));
        }
        if self.names.contains(name) {
            return Err(OverlayError::InvalidConfig("duplicate session name"));
        }
        if self.sessions.len() >= MAX_SESSION_STREAMS {
            return Err(OverlayError::InvalidConfig("too many multiplexed sessions"));
        }
        let stream_id = self.next_stream_id;
        self.next_stream_id = self.next_stream_id.saturating_add(1);
        self.sessions.insert(stream_id, String::from(name));
        self.names.insert(String::from(name));
        Ok(stream_id)
    }

    /// Returns the session name for a stream ID.
    #[must_use]
    pub fn session_name(&self, stream_id: u32) -> Option<&str> {
        self.sessions.get(&stream_id).map(String::as_str)
    }

    /// Builds a garlic bundle from `(stream_id, payload)` messages.
    ///
    /// # Errors
    ///
    /// Returns errors for unknown streams or bundle encoding failures.
    pub fn bundle(&self, messages: &[(u32, Vec<u8>)]) -> Result<GarlicBundle, OverlayError> {
        if messages.is_empty() || messages.len() > MAX_GARLIC_CLOVES {
            return Err(OverlayError::InvalidConfig(
                "bundle message count out of bounds",
            ));
        }
        let mut cloves = Vec::with_capacity(messages.len());
        for (stream_id, payload) in messages {
            if !self.sessions.contains_key(stream_id) {
                return Err(OverlayError::InvalidEncoding("unknown session stream"));
            }
            cloves.push(GarlicClove {
                stream_id: *stream_id,
                payload: payload.clone(),
            });
        }
        let bundle = GarlicBundle { cloves };
        let _encoded = bundle.encode()?;
        Ok(bundle)
    }

    /// Demultiplexes a garlic bundle back into per-stream payloads.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidEncoding`] for unknown streams.
    pub fn demultiplex(
        &self,
        bundle: &GarlicBundle,
    ) -> Result<BTreeMap<u32, Vec<u8>>, OverlayError> {
        let mut out = BTreeMap::new();
        for clove in &bundle.cloves {
            if !self.sessions.contains_key(&clove.stream_id) {
                return Err(OverlayError::InvalidEncoding("unknown session stream"));
            }
            let entry = out.entry(clove.stream_id).or_insert_with(Vec::new);
            entry.extend_from_slice(&clove.payload);
        }
        Ok(out)
    }
}

/// Tunnel direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelDirection {
    /// Client-to-service outbound tunnel.
    Outbound,
    /// Service-to-client inbound tunnel.
    Inbound,
}

/// Tunnel identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TunnelId(u64);

impl TunnelId {
    /// Creates a tunnel identifier.
    #[must_use]
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the raw identifier.
    #[must_use]
    pub const fn get(self) -> u64 {
        self.0
    }
}

/// Sans-io tunnel build/teardown lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelState {
    /// No build started.
    Idle,
    /// Building layers; next expected Created hop index.
    Building {
        /// Next expected hop acknowledgement index.
        next_hop: u8,
    },
    /// Three-hop tunnel is established.
    Established,
    /// Tearing down layers; next expected Destroyed hop index.
    TearingDown {
        /// Next expected hop destruction index.
        next_hop: u8,
    },
    /// Tunnel closed cleanly.
    Closed,
    /// Tunnel failed due to timeout/hop failure.
    Failed,
}

/// Three-hop unidirectional Profile C tunnel state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tunnel {
    /// Tunnel identifier.
    id: TunnelId,
    /// Direction.
    direction: TunnelDirection,
    /// Selected hop path (guard, middle, exit/cross).
    hops: [MeshNodeId; PROFILE_C_HOPS],
    /// Lifecycle state.
    state: TunnelState,
}

impl Tunnel {
    /// Creates an idle tunnel state machine.
    #[must_use]
    pub const fn new(id: TunnelId, direction: TunnelDirection) -> Self {
        Self {
            id,
            direction,
            hops: [MeshNodeId::from_bytes([0; 8]); PROFILE_C_HOPS],
            state: TunnelState::Idle,
        }
    }

    /// Returns the tunnel ID.
    #[must_use]
    pub const fn id(&self) -> TunnelId {
        self.id
    }

    /// Returns the tunnel direction.
    #[must_use]
    pub const fn direction(&self) -> TunnelDirection {
        self.direction
    }

    /// Returns the tunnel state.
    #[must_use]
    pub const fn state(&self) -> TunnelState {
        self.state
    }

    /// Returns the hop path once a build started.
    #[must_use]
    pub const fn hops(&self) -> &[MeshNodeId; PROFILE_C_HOPS] {
        &self.hops
    }

    /// Starts building a 3-hop tunnel with distinct hops in guard/middle/exit order.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::TunnelInvalid`] if not idle or hops repeat.
    pub fn start_build(
        &mut self,
        hops: [MeshNodeId; PROFILE_C_HOPS],
    ) -> Result<TunnelState, OverlayError> {
        if self.state != TunnelState::Idle {
            return Err(OverlayError::TunnelInvalid(
                "tunnel build may start only from idle",
            ));
        }
        let [first, second, third] = hops;
        if first == second || first == third || second == third {
            return Err(OverlayError::TunnelInvalid(
                "three tunnel hops must be distinct",
            ));
        }
        self.hops = hops;
        self.state = TunnelState::Building { next_hop: 0 };
        Ok(self.state)
    }

    /// Feeds a Created acknowledgement for the expected hop index.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::TunnelInvalid`] on out-of-order or wrong state.
    pub fn on_created(&mut self, hop_index: u8) -> Result<TunnelState, OverlayError> {
        let TunnelState::Building { next_hop } = self.state else {
            return Err(OverlayError::TunnelInvalid(
                "Created requires building state",
            ));
        };
        if hop_index != next_hop || usize::from(hop_index) >= PROFILE_C_HOPS {
            return Err(OverlayError::TunnelInvalid("Created hop out of order"));
        }
        if usize::from(next_hop) == PROFILE_C_HOPS.saturating_sub(1) {
            self.state = TunnelState::Established;
        } else {
            self.state = TunnelState::Building {
                next_hop: next_hop.saturating_add(1),
            };
        }
        Ok(self.state)
    }

    /// Begins ordered teardown from the established state.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::TunnelInvalid`] unless established.
    pub fn begin_teardown(&mut self) -> Result<TunnelState, OverlayError> {
        if self.state != TunnelState::Established {
            return Err(OverlayError::TunnelInvalid(
                "teardown requires established state",
            ));
        }
        self.state = TunnelState::TearingDown { next_hop: 0 };
        Ok(self.state)
    }

    /// Feeds a Destroyed acknowledgement for the expected hop index.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::TunnelInvalid`] on out-of-order or wrong state.
    pub fn on_destroyed(&mut self, hop_index: u8) -> Result<TunnelState, OverlayError> {
        let TunnelState::TearingDown { next_hop } = self.state else {
            return Err(OverlayError::TunnelInvalid(
                "Destroyed requires tearing down state",
            ));
        };
        if hop_index != next_hop || usize::from(hop_index) >= PROFILE_C_HOPS {
            return Err(OverlayError::TunnelInvalid("Destroyed hop out of order"));
        }
        if usize::from(next_hop) == PROFILE_C_HOPS.saturating_sub(1) {
            self.state = TunnelState::Closed;
        } else {
            self.state = TunnelState::TearingDown {
                next_hop: next_hop.saturating_add(1),
            };
        }
        Ok(self.state)
    }

    /// Fails the tunnel from a building or tearing-down state.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::TunnelInvalid`] for terminal/established states.
    pub const fn on_timeout(&mut self) -> Result<TunnelState, OverlayError> {
        match self.state {
            TunnelState::Building { .. } | TunnelState::TearingDown { .. } => {
                self.state = TunnelState::Failed;
                Ok(self.state)
            }
            _ => Err(OverlayError::TunnelInvalid(
                "timeout only valid while building or tearing down",
            )),
        }
    }

    /// Returns whether data cells may flow.
    #[must_use]
    pub const fn is_established(&self) -> bool {
        matches!(self.state, TunnelState::Established)
    }
}

/// Profile C latency policy exposed as policy/telemetry (not a latency SLA).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LatencyPolicy {
    /// Minimum expected added latency per hop in milliseconds.
    pub min_ms_per_hop: u32,
    /// Maximum expected added latency per hop in milliseconds.
    pub max_ms_per_hop: u32,
    /// Always false: Profile C makes no latency guarantee.
    pub sla_guaranteed: bool,
}

impl Default for LatencyPolicy {
    fn default() -> Self {
        Self {
            min_ms_per_hop: 20,
            max_ms_per_hop: 250,
            sla_guaranteed: false,
        }
    }
}

impl LatencyPolicy {
    /// Creates a validated latency policy.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for inverted hop latencies.
    pub const fn new(min_ms_per_hop: u32, max_ms_per_hop: u32) -> Result<Self, OverlayError> {
        if min_ms_per_hop > max_ms_per_hop {
            return Err(OverlayError::InvalidConfig(
                "latency policy min must not exceed max",
            ));
        }
        Ok(Self {
            min_ms_per_hop,
            max_ms_per_hop,
            sla_guaranteed: false,
        })
    }

    /// Returns the expected latency range for `hops` hops in milliseconds.
    #[must_use]
    pub fn expected_range_ms(&self, hops: u8) -> (u64, u64) {
        let hop_count = u64::from(hops);
        (
            u64::from(self.min_ms_per_hop).saturating_mul(hop_count),
            u64::from(self.max_ms_per_hop).saturating_mul(hop_count),
        )
    }
}

/// Telemetry counters exposed by the tunnel simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TunnelTelemetry {
    /// Data cells sent.
    pub cells_sent: u64,
    /// Data cells delivered.
    pub cells_delivered: u64,
    /// Data cells dropped due to a dropped hop/relay.
    pub cells_dropped: u64,
    /// Established outbound tunnels.
    pub outbound_established: u32,
    /// Established inbound tunnels.
    pub inbound_established: u32,
}

/// Result of sending a garlic bundle over a tunnel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcome {
    /// Bundle reached the tunnel terminal hop.
    Delivered {
        /// Tunnel used.
        tunnel_id: TunnelId,
        /// Direction of traffic.
        direction: TunnelDirection,
        /// Terminal hop receiving the bundle.
        terminal: MeshNodeId,
    },
    /// A dropped hop/relay discarded the cell.
    Dropped {
        /// Tunnel used.
        tunnel_id: TunnelId,
        /// Hop index where the cell was dropped.
        at_hop: u8,
    },
}

/// Deterministic sans-io simulation of unidirectional 3-hop tunnel traffic and
/// dropped-hop resilience.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TunnelSimulation {
    /// Known relays.
    relays: BTreeSet<MeshNodeId>,
    /// Dropped relays (traffic through them is lost).
    dropped: BTreeSet<MeshNodeId>,
    /// Active/closed tunnels.
    tunnels: BTreeMap<TunnelId, Tunnel>,
    /// Telemetry.
    telemetry: TunnelTelemetry,
    /// Cell sequence counter.
    next_sequence: u64,
    /// Latency policy/telemetry.
    latency: LatencyPolicy,
}

impl TunnelSimulation {
    /// Creates a simulation with known relays and latency policy.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for an empty relay set.
    pub fn new(
        relay_ids: impl IntoIterator<Item = MeshNodeId>,
        latency: LatencyPolicy,
    ) -> Result<Self, OverlayError> {
        let relays: BTreeSet<MeshNodeId> = relay_ids.into_iter().collect();
        if relays.is_empty() {
            return Err(OverlayError::InvalidConfig(
                "tunnel simulation requires relays",
            ));
        }
        Ok(Self {
            relays,
            dropped: BTreeSet::new(),
            tunnels: BTreeMap::new(),
            telemetry: TunnelTelemetry::default(),
            next_sequence: 1,
            latency,
        })
    }

    /// Adds a relay.
    pub fn add_relay(&mut self, relay: MeshNodeId) {
        let _inserted = self.relays.insert(relay);
    }

    /// Marks a relay as dropped.
    pub fn drop_relay(&mut self, relay: MeshNodeId) {
        let _inserted = self.dropped.insert(relay);
    }

    /// Restores a dropped relay.
    pub fn restore_relay(&mut self, relay: &MeshNodeId) {
        let _removed = self.dropped.remove(relay);
    }

    /// Returns whether a relay is currently dropped.
    #[must_use]
    pub fn is_dropped(&self, relay: &MeshNodeId) -> bool {
        self.dropped.contains(relay)
    }

    /// Returns telemetry counters.
    #[must_use]
    pub const fn telemetry(&self) -> TunnelTelemetry {
        self.telemetry
    }

    /// Returns the latency policy.
    #[must_use]
    pub const fn latency_policy(&self) -> LatencyPolicy {
        self.latency
    }

    /// Returns the expected latency range for an established tunnel.
    #[must_use]
    pub fn tunnel_latency_range_ms(&self, tunnel_id: TunnelId) -> Option<(u64, u64)> {
        self.tunnels.get(&tunnel_id).map(|_| {
            self.latency
                .expected_range_ms(u8::try_from(PROFILE_C_HOPS).unwrap_or(3))
        })
    }

    /// Returns a tunnel's current state.
    #[must_use]
    pub fn tunnel_state(&self, tunnel_id: TunnelId) -> Option<TunnelState> {
        self.tunnels.get(&tunnel_id).map(Tunnel::state)
    }

    /// Builds and establishes a 3-hop unidirectional tunnel.
    ///
    /// # Errors
    ///
    /// Returns duplicate ID, missing relay, dropped hop, or state errors.
    pub fn build_tunnel(
        &mut self,
        id: TunnelId,
        direction: TunnelDirection,
        hops: [MeshNodeId; PROFILE_C_HOPS],
    ) -> Result<(), OverlayError> {
        if self.tunnels.contains_key(&id) {
            return Err(OverlayError::InvalidConfig("duplicate tunnel id"));
        }
        for hop in &hops {
            if !self.relays.contains(hop) {
                return Err(OverlayError::RecordNotFound);
            }
        }
        let mut tunnel = Tunnel::new(id, direction);
        tunnel.start_build(hops)?;
        for hop_index in 0..PROFILE_C_HOPS {
            let Some(hop) = hops.get(hop_index) else {
                return Err(OverlayError::TunnelInvalid("missing hop"));
            };
            if self.dropped.contains(hop) {
                tunnel.on_timeout()?;
                return Err(OverlayError::RouteUnavailable);
            }
            let hop_u8 = u8::try_from(hop_index)
                .map_err(|_| OverlayError::TunnelInvalid("hop index overflow"))?;
            tunnel.on_created(hop_u8)?;
        }
        match direction {
            TunnelDirection::Outbound => {
                self.telemetry.outbound_established =
                    self.telemetry.outbound_established.saturating_add(1);
            }
            TunnelDirection::Inbound => {
                self.telemetry.inbound_established =
                    self.telemetry.inbound_established.saturating_add(1);
            }
        }
        self.tunnels.insert(id, tunnel);
        Ok(())
    }

    /// Tears down a tunnel in hop order.
    ///
    /// # Errors
    ///
    /// Returns missing tunnel or state-order errors.
    pub fn teardown_tunnel(&mut self, id: TunnelId) -> Result<(), OverlayError> {
        let tunnel = self
            .tunnels
            .get_mut(&id)
            .ok_or(OverlayError::RecordNotFound)?;
        tunnel.begin_teardown()?;
        for hop_index in 0..PROFILE_C_HOPS {
            let hop_u8 = u8::try_from(hop_index)
                .map_err(|_| OverlayError::TunnelInvalid("hop index overflow"))?;
            tunnel.on_destroyed(hop_u8)?;
        }
        Ok(())
    }

    /// Sends a garlic bundle over an established tunnel, simulating dropped hops.
    ///
    /// # Errors
    ///
    /// Returns missing tunnel, not established, or cell encoding errors.
    pub fn send_garlic(
        &mut self,
        id: TunnelId,
        bundle: &GarlicBundle,
    ) -> Result<DeliveryOutcome, OverlayError> {
        let bundle_bytes = bundle.encode()?;
        let Some(tunnel) = self.tunnels.get(&id) else {
            return Err(OverlayError::RecordNotFound);
        };
        if !tunnel.is_established() {
            return Err(OverlayError::TunnelInvalid(
                "data requires established tunnel",
            ));
        }
        let circuit_id = u32::try_from(id.get()).unwrap_or(u32::MAX);
        let cell = TunnelCell {
            circuit_id,
            sequence: self.next_sequence,
            command: TunnelCommand::Data,
            payload: bundle_bytes,
        };
        let _encoded = cell.encode()?;
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.telemetry.cells_sent = self.telemetry.cells_sent.saturating_add(1);
        let hops = *tunnel.hops();
        let direction = tunnel.direction();
        for (hop_index, hop) in hops.iter().enumerate() {
            if self.dropped.contains(hop) {
                self.telemetry.cells_dropped = self.telemetry.cells_dropped.saturating_add(1);
                let hop_u8 = u8::try_from(hop_index)
                    .map_err(|_| OverlayError::TunnelInvalid("hop index overflow"))?;
                return Ok(DeliveryOutcome::Dropped {
                    tunnel_id: id,
                    at_hop: hop_u8,
                });
            }
        }
        let Some(terminal) = hops.last().copied() else {
            return Err(OverlayError::TunnelInvalid("empty tunnel hops"));
        };
        self.telemetry.cells_delivered = self.telemetry.cells_delivered.saturating_add(1);
        Ok(DeliveryOutcome::Delivered {
            tunnel_id: id,
            direction,
            terminal,
        })
    }
}

/// Builds a deterministic three-hop path from a list of relays.
///
/// # Errors
///
/// Returns [`OverlayError::InvalidConfig`] for fewer than three distinct relays.
pub fn select_three_hops(
    relays: &[MeshNodeId],
) -> Result<[MeshNodeId; PROFILE_C_HOPS], OverlayError> {
    let mut distinct = BTreeSet::new();
    for relay in relays {
        let _inserted = distinct.insert(*relay);
    }
    if distinct.len() < PROFILE_C_HOPS {
        return Err(OverlayError::InvalidConfig(
            "Profile C requires at least three distinct relays",
        ));
    }
    let mut iter = relays.iter().filter(|relay| distinct.contains(relay));
    let first = iter
        .next()
        .copied()
        .ok_or(OverlayError::InvalidConfig("missing relay"))?;
    let second = iter
        .next()
        .copied()
        .ok_or(OverlayError::InvalidConfig("missing relay"))?;
    let third = iter
        .next()
        .copied()
        .ok_or(OverlayError::InvalidConfig("missing relay"))?;
    Ok([first, second, third])
}
