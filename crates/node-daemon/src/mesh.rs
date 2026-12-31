// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-side mesh interface registry and RNode/KISS frame binding.
//!
//! `net-mesh` owns packet encoding, path selection, and forwarding decisions.
//! This module binds those decisions to the daemon's configured radio
//! interfaces: it maps the existing `[radio]` RNode/KISS modem into one mesh
//! interface, exposes an extensible bounded registry for additional
//! interfaces, decodes inbound frames, and emits per-interface outbound frames
//! for the radio worker. Payload encryption, link protocols, and airtime
//! enforcement remain outside this binding.

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write as _;

use net_config::{
    ConfigDocument, MeshInterfaceKindConfig, MeshInterfaceRoleConfig, RadioConfig, RadioKind,
};
use net_mesh::packet::{MAX_MESH_PAYLOAD_BYTES, broadcast_endpoint};
use net_mesh::{
    DropReason, EndpointId, InterfaceId, MAX_MESH_HOP_LIMIT, MeshError, MeshPacket, MeshRouter,
    PacketKind, PathTable, RouteAction,
};

/// Maximum number of registered mesh interfaces: legacy radio plus declared interfaces.
pub const MAX_MESH_INTERFACES: usize = 17;
/// Magic prefix for a radio-carried mesh frame: per-hop sender plus packet.
pub const MESH_RADIO_MAGIC: &[u8; 4] = b"QLM1";
/// Maximum wire size of a radio-carried mesh frame.
const MAX_MESH_RADIO_FRAME_BYTES: usize = 4 + 16 + 45 + MAX_MESH_PAYLOAD_BYTES;
/// Default route-table capacity for the daemon mesh binding.
const DEFAULT_PATH_CAPACITY: usize = 1_024;
/// Default duplicate-suppression cache size.
const DEFAULT_SEEN_CAPACITY: usize = 4_096;
/// Default announcement route lifetime (one hour).
const DEFAULT_ANNOUNCE_TTL_MS: u64 = 3_600_000;
/// Default duplicate-suppression window (one minute).
const DEFAULT_DEDUPE_TTL_MS: u64 = 60_000;
/// Maximum queued transmissions per neighbour/interface queue.
pub const MAX_NEIGHBOUR_QUEUE_DEPTH: usize = 64;
/// Maximum total queued transmissions across all queues.
pub const MAX_TOTAL_QUEUE_DEPTH: usize = 512;

/// Physical or logical mesh interface kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshInterfaceKind {
    /// External `RNode` serial modem.
    Rnode,
    /// KISS TNC serial modem.
    Kiss,
    /// Direct UDP peer transport.
    Udp,
    /// Direct QUIC peer transport.
    Quic,
    /// LAN discovery transport.
    Lan,
    /// Relay client transport.
    Relay,
}

impl MeshInterfaceKind {
    /// Returns the stable diagnostic key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Rnode => "rnode",
            Self::Kiss => "kiss",
            Self::Udp => "udp",
            Self::Quic => "quic",
            Self::Lan => "lan",
            Self::Relay => "relay",
        }
    }

    /// Maps a configuration interface kind into the daemon representation.
    const fn from_config(kind: MeshInterfaceKindConfig) -> Self {
        match kind {
            MeshInterfaceKindConfig::Rnode => Self::Rnode,
            MeshInterfaceKindConfig::Kiss => Self::Kiss,
            MeshInterfaceKindConfig::Quic => Self::Quic,
            MeshInterfaceKindConfig::Lan => Self::Lan,
            MeshInterfaceKindConfig::Relay => Self::Relay,
            _ => Self::Udp,
        }
    }
}

/// Discovery and forwarding role for a mesh interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshInterfaceRole {
    /// Do not relay traffic beyond this local segment.
    Local,
    /// Relay traffic for other mesh endpoints.
    Relay,
    /// Boundary/uplink toward another network segment.
    Uplink,
}

impl MeshInterfaceRole {
    /// Returns the stable diagnostic key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Relay => "relay",
            Self::Uplink => "uplink",
        }
    }

    /// Maps a configuration interface role into the daemon representation.
    const fn from_config(role: MeshInterfaceRoleConfig) -> Self {
        match role {
            MeshInterfaceRoleConfig::Relay => Self::Relay,
            MeshInterfaceRoleConfig::Uplink => Self::Uplink,
            _ => Self::Local,
        }
    }
}

/// One configured mesh interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshInterface {
    /// Stable local interface identifier.
    pub id: InterfaceId,
    /// Operator-visible interface name.
    pub name: String,
    /// Interface driver kind.
    pub kind: MeshInterfaceKind,
    /// Scoped discovery/forwarding role.
    pub role: MeshInterfaceRole,
    /// Whether the interface is enabled for traffic.
    pub enabled: bool,
    /// Maximum mesh packet bytes allowed on this interface.
    pub mtu: u16,
}

/// Bounded mesh interface registry.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MeshInterfaceRegistry {
    /// Registered interfaces in configuration order.
    interfaces: Vec<MeshInterface>,
}

impl MeshInterfaceRegistry {
    /// Creates an empty registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            interfaces: Vec::new(),
        }
    }

    /// Builds a registry from the daemon's existing single-modem `[radio]`
    /// configuration.
    #[must_use]
    pub fn from_radio_config(config: &RadioConfig) -> Self {
        let mut registry = Self::new();
        if config.enabled {
            let kind = match config.kind {
                RadioKind::Rnode => MeshInterfaceKind::Rnode,
                RadioKind::Kiss | _ => MeshInterfaceKind::Kiss,
            };
            let _result = registry.register(MeshInterface {
                id: InterfaceId(1),
                name: format!("radio-{}", kind.key()),
                kind,
                role: MeshInterfaceRole::Local,
                enabled: true,
                mtu: config.mtu,
            });
        }
        registry
    }

    /// Builds a registry from the legacy `[radio]` section plus declared
    /// `[[network.interfaces]]` entries.
    #[must_use]
    pub fn from_config(document: &ConfigDocument) -> Self {
        let mut registry = Self::from_radio_config(&document.radio);
        for (index, interface) in document.network.interfaces.iter().enumerate() {
            let id = u32::try_from(index.saturating_add(2)).unwrap_or(u32::MAX);
            let _result = registry.register(MeshInterface {
                id: InterfaceId(id),
                name: interface.name.clone(),
                kind: MeshInterfaceKind::from_config(interface.kind),
                role: MeshInterfaceRole::from_config(interface.role),
                enabled: interface.enabled,
                mtu: interface.mtu,
            });
        }
        registry
    }

    /// Registers one interface if its id is unique and capacity remains.
    ///
    /// # Errors
    ///
    /// Returns a limit error for a duplicate id, zero capacity, or too many
    /// interfaces.
    pub fn register(&mut self, interface: MeshInterface) -> Result<(), MeshError> {
        if self.interfaces.len() >= MAX_MESH_INTERFACES {
            return Err(MeshError::LimitExceeded("interface registry"));
        }
        if self
            .interfaces
            .iter()
            .any(|existing| existing.id == interface.id)
        {
            return Err(MeshError::InvalidEncoding("duplicate interface id"));
        }
        self.interfaces.push(interface);
        Ok(())
    }

    /// Returns registered interfaces.
    #[must_use]
    pub fn interfaces(&self) -> &[MeshInterface] {
        &self.interfaces
    }

    /// Enables or disables one interface.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error when the interface id is unknown.
    pub fn set_enabled(&mut self, id: InterfaceId, enabled: bool) -> Result<(), MeshError> {
        let Some(interface) = self.interfaces.iter_mut().find(|entry| entry.id == id) else {
            return Err(MeshError::InvalidEncoding("unknown interface id"));
        };
        interface.enabled = enabled;
        Ok(())
    }

    /// Returns the number of enabled interfaces.
    #[must_use]
    pub fn enabled_count(&self) -> usize {
        self.interfaces
            .iter()
            .filter(|interface| interface.enabled)
            .count()
    }
}

/// One outbound mesh frame for the radio/interface worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshTransmission {
    /// Egress interface.
    pub interface: InterfaceId,
    /// Specific next hop for unicast forwarding; `None` for a flood.
    pub next_hop: Option<EndpointId>,
    /// Whether this is a flood that should go to every enabled interface
    /// except the ingress interface.
    pub flood: bool,
    /// Encoded mesh packet bytes ready for framing on the interface.
    pub bytes: Vec<u8>,
}

/// Result of routing one inbound mesh frame.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MeshDispatch {
    /// Packets delivered to local handlers.
    pub delivered: Vec<MeshPacket>,
    /// Frames to transmit on specific interfaces or flood.
    pub transmissions: Vec<MeshTransmission>,
    /// Dropped packets with reasons.
    pub drops: Vec<DropReason>,
}

/// One learned mesh path for API/UI diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPathInfo {
    /// Destination endpoint.
    pub destination: String,
    /// Next-hop neighbour endpoint.
    pub next_hop: String,
    /// Local interface identifier that reaches the next hop.
    pub interface: u32,
    /// Hop count from the announcement.
    pub hops: u8,
    /// Route sequence from the destination advertisement.
    pub sequence: u64,
    /// Virtual expiry time in milliseconds.
    pub expires_at_ms: u64,
}

/// Aggregated counters for the daemon mesh binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeshCounters {
    /// Inbound frames decoded and routed.
    pub received: u64,
    /// Packets delivered locally.
    pub delivered: u64,
    /// Unicast forwards emitted.
    pub forwarded: u64,
    /// Flood frames emitted.
    pub flooded: u64,
    /// Packets dropped.
    pub dropped: u64,
    /// Frames rejected during decoding or routing.
    pub errors: u64,
}

/// Traffic priority class used by role-scoped per-neighbour queues.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum MeshTrafficClass {
    /// Routing control traffic (announcements, path requests, handshakes).
    Control,
    /// Interactive messages and link data.
    Message,
    /// Bulk resource transfer chunks that yield to messages.
    Bulk,
}

/// Bounded per-neighbour priority queues.
#[derive(Debug, Clone, Default)]
struct NeighbourQueue {
    /// Routing control traffic.
    control: VecDeque<MeshTransmission>,
    /// Interactive message/link traffic.
    message: VecDeque<MeshTransmission>,
    /// Bulk resource traffic.
    bulk: VecDeque<MeshTransmission>,
}

impl NeighbourQueue {
    /// Returns total queued transmissions.
    fn len(&self) -> usize {
        self.control
            .len()
            .saturating_add(self.message.len())
            .saturating_add(self.bulk.len())
    }

    /// Pushes one transmission when the per-neighbour bound permits it.
    fn push(&mut self, class: MeshTrafficClass, transmission: MeshTransmission) -> bool {
        if self.len() >= MAX_NEIGHBOUR_QUEUE_DEPTH {
            return false;
        }
        match class {
            MeshTrafficClass::Control => self.control.push_back(transmission),
            MeshTrafficClass::Message => self.message.push_back(transmission),
            MeshTrafficClass::Bulk => self.bulk.push_back(transmission),
        }
        true
    }

    /// Pops the highest-priority queued transmission.
    fn pop(&mut self) -> Option<MeshTransmission> {
        self.control
            .pop_front()
            .or_else(|| self.message.pop_front())
            .or_else(|| self.bulk.pop_front())
    }
}

/// Queue key for one interface and next-hop neighbour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct QueueKey {
    /// Egress interface.
    interface: InterfaceId,
    /// Unicast next hop, or `None` for flood traffic.
    next_hop: Option<EndpointId>,
}

/// Daemon mesh binding with interface registry, optional local endpoint, and
/// sans-io router.
#[derive(Debug, Clone)]
pub struct MeshRuntime {
    /// Registered interfaces derived from daemon configuration.
    registry: MeshInterfaceRegistry,
    /// Local identity-derived endpoint, configured after identity bootstrap.
    local: Option<EndpointId>,
    /// Router created when the local endpoint is configured.
    router: Option<MeshRouter>,
    /// Counters for diagnostics.
    counters: MeshCounters,
    /// Role-scoped per-neighbour/interface priority queues.
    queues: alloc::collections::BTreeMap<QueueKey, NeighbourQueue>,
    /// Total queued transmissions across all queues.
    queued_total: usize,
    /// Per-origin packet sequence.
    next_sequence: u64,
    /// Whether transit forwarding is suspended with the relay workload.
    relay_suspended: bool,
}

impl MeshRuntime {
    /// Creates a runtime from radio configuration; the local endpoint is
    /// configured after identity custody bootstrap.
    #[must_use]
    pub fn from_radio_config(config: &RadioConfig) -> Self {
        Self {
            registry: MeshInterfaceRegistry::from_radio_config(config),
            local: None,
            router: None,
            counters: MeshCounters::default(),
            queues: alloc::collections::BTreeMap::new(),
            queued_total: 0,
            next_sequence: 0,
            relay_suspended: false,
        }
    }

    /// Creates a runtime from the full daemon configuration, including both
    /// the legacy `[radio]` section and declared `[[network.interfaces]]`.
    #[must_use]
    pub fn from_config(document: &ConfigDocument) -> Self {
        Self {
            registry: MeshInterfaceRegistry::from_config(document),
            local: None,
            router: None,
            counters: MeshCounters::default(),
            queues: alloc::collections::BTreeMap::new(),
            queued_total: 0,
            next_sequence: 0,
            relay_suspended: false,
        }
    }

    /// Creates a runtime for a known local endpoint and registry.
    ///
    /// # Errors
    ///
    /// Returns a path-table or router configuration error.
    pub fn with_local_endpoint(
        local: EndpointId,
        registry: MeshInterfaceRegistry,
    ) -> Result<Self, MeshError> {
        let mut runtime = Self {
            registry,
            local: Some(local),
            router: None,
            counters: MeshCounters::default(),
            queues: alloc::collections::BTreeMap::new(),
            queued_total: 0,
            next_sequence: 0,
            relay_suspended: false,
        };
        runtime.configure_router(local)?;
        Ok(runtime)
    }

    /// Configures the local endpoint-derived mesh address.
    ///
    /// # Errors
    ///
    /// Returns a path-table or router configuration error.
    pub fn set_local_endpoint(&mut self, local: EndpointId) -> Result<(), MeshError> {
        self.local = Some(local);
        self.configure_router(local)
    }

    /// Creates the bounded path table and router for `local`.
    fn configure_router(&mut self, local: EndpointId) -> Result<(), MeshError> {
        let paths = PathTable::new(DEFAULT_PATH_CAPACITY)?;
        let router = MeshRouter::new(
            local,
            paths,
            DEFAULT_SEEN_CAPACITY,
            DEFAULT_ANNOUNCE_TTL_MS,
            DEFAULT_DEDUPE_TTL_MS,
        )?;
        self.router = Some(router);
        Ok(())
    }

    /// Suspends or resumes transit forwarding for other endpoints.
    pub(crate) const fn set_relay_suspended(&mut self, suspended: bool) {
        self.relay_suspended = suspended;
    }

    /// Returns the interface registry.
    #[must_use]
    pub const fn registry(&self) -> &MeshInterfaceRegistry {
        &self.registry
    }

    /// Returns mutable access to the interface registry (for future interface
    /// configuration actions).
    pub const fn registry_mut(&mut self) -> &mut MeshInterfaceRegistry {
        &mut self.registry
    }

    /// Returns the configured local endpoint.
    #[must_use]
    pub const fn local_endpoint(&self) -> Option<EndpointId> {
        self.local
    }

    /// Returns diagnostics counters.
    #[must_use]
    pub const fn counters(&self) -> MeshCounters {
        self.counters
    }

    /// Returns a compact diagnostics detail line.
    #[must_use]
    pub fn diagnostics_detail(&self) -> String {
        let paths = self
            .router
            .as_ref()
            .map_or(0, |router| router.paths().len());
        let mut detail = format!(
            "interfaces={} enabled={} local_configured={} paths={} queued={} received={} delivered={} forwarded={} flooded={} dropped={} errors={}",
            self.registry.interfaces.len(),
            self.registry.enabled_count(),
            self.local.is_some(),
            paths,
            self.queued_total,
            self.counters.received,
            self.counters.delivered,
            self.counters.forwarded,
            self.counters.flooded,
            self.counters.dropped,
            self.counters.errors
        );
        if let Some(router) = self.router.as_ref() {
            for entry in router.paths().entries().values().take(4) {
                let _ignored = write!(
                    &mut detail,
                    " route={}>{}@{} h={}",
                    entry.destination, entry.next_hop, entry.interface.0, entry.metric.hops
                );
            }
        }
        detail
    }

    /// Enqueues one outbound transmission in the role-scoped per-neighbour
    /// queue for its egress interface and next hop.
    ///
    /// # Errors
    ///
    /// Returns a limit error when the per-neighbour or total queue bound is
    /// reached.
    fn enqueue(
        &mut self,
        class: MeshTrafficClass,
        transmission: MeshTransmission,
    ) -> Result<(), MeshError> {
        if self.queued_total >= MAX_TOTAL_QUEUE_DEPTH {
            self.counters.dropped = self.counters.dropped.saturating_add(1);
            return Err(MeshError::LimitExceeded("mesh neighbour queue"));
        }
        let key = QueueKey {
            interface: transmission.interface,
            next_hop: transmission.next_hop,
        };
        let queue = self.queues.entry(key).or_default();
        if !queue.push(class, transmission) {
            self.counters.dropped = self.counters.dropped.saturating_add(1);
            return Err(MeshError::LimitExceeded("mesh neighbour queue"));
        }
        self.queued_total = self.queued_total.saturating_add(1);
        Ok(())
    }

    /// Returns the queue depth for one `(interface, next-hop)` neighbour.
    #[must_use]
    pub fn neighbour_queue_depth(
        &self,
        interface: InterfaceId,
        next_hop: Option<EndpointId>,
    ) -> usize {
        self.queues
            .get(&QueueKey {
                interface,
                next_hop,
            })
            .map_or(0, NeighbourQueue::len)
    }

    /// Originates a broadcast announcement carrying `payload` and queues it
    /// for the radio worker on interface id 1.
    ///
    /// # Errors
    ///
    /// Returns a configuration or limit error when the local endpoint is not
    /// configured, no enabled radio interface exists, or the payload is too
    /// large.
    pub fn originate_announce(&mut self, payload: Vec<u8>) -> Result<u64, MeshError> {
        let local = self.local.ok_or(MeshError::InvalidEncoding(
            "mesh local endpoint is not configured",
        ))?;
        self.next_sequence = self.next_sequence.saturating_add(1);
        let packet = announcement_packet(local, self.next_sequence, payload)?;
        self.queue_flood(local, &packet)?;
        Ok(self.next_sequence)
    }

    /// Originates a broadcast path request for `destination`, learning reverse
    /// paths at each forwarding neighbour so a path response can return.
    ///
    /// # Errors
    ///
    /// Returns a configuration or limit error when the local endpoint is not
    /// configured, no enabled interface exists, or the packet is too large.
    pub fn originate_path_request(&mut self, destination: EndpointId) -> Result<u64, MeshError> {
        let local = self.local.ok_or(MeshError::InvalidEncoding(
            "mesh local endpoint is not configured",
        ))?;
        self.next_sequence = self.next_sequence.saturating_add(1);
        let packet = MeshPacket::new(
            PacketKind::PathRequest,
            local,
            destination,
            MAX_MESH_HOP_LIMIT,
            self.next_sequence,
            Vec::new(),
        )?;
        self.queue_flood(local, &packet)?;
        Ok(self.next_sequence)
    }

    /// Queues one flood packet on every enabled mesh interface.
    fn queue_flood(&mut self, local: EndpointId, packet: &MeshPacket) -> Result<(), MeshError> {
        let enabled = self
            .registry
            .interfaces()
            .iter()
            .filter(|interface| interface.enabled)
            .map(|interface| interface.id)
            .collect::<Vec<_>>();
        if enabled.is_empty() {
            return Err(MeshError::InvalidEncoding("no enabled mesh interface"));
        }
        let bytes = encode_mesh_radio_frame(local, packet)?;
        for interface in enabled {
            self.enqueue(
                MeshTrafficClass::Control,
                MeshTransmission {
                    interface,
                    next_hop: None,
                    flood: true,
                    bytes: bytes.clone(),
                },
            )?;
        }
        Ok(())
    }

    /// Originates a unicast data packet along the current path to
    /// `destination` and queues it for the selected interface.
    ///
    /// # Errors
    ///
    /// Returns a configuration, route, or limit error when the local endpoint
    /// is unconfigured, no unexpired path exists, or the payload is too large.
    pub fn originate_data(
        &mut self,
        destination: EndpointId,
        payload: Vec<u8>,
        now_ms: u64,
    ) -> Result<u64, MeshError> {
        self.originate_unicast(
            PacketKind::Data,
            destination,
            payload,
            now_ms,
            MeshTrafficClass::Message,
        )
    }

    /// Originates a bulk/resource unicast data packet that yields to
    /// interactive messages in per-neighbour queues.
    ///
    /// # Errors
    ///
    /// Returns a configuration, route, or limit error when the local endpoint
    /// is unconfigured, no unexpired path exists, or the payload is too large.
    pub fn originate_bulk_data(
        &mut self,
        destination: EndpointId,
        payload: Vec<u8>,
        now_ms: u64,
    ) -> Result<u64, MeshError> {
        self.originate_unicast(
            PacketKind::Data,
            destination,
            payload,
            now_ms,
            MeshTrafficClass::Bulk,
        )
    }

    /// Originates a unicast link packet along the current path to
    /// `destination` and queues it for the selected interface.
    ///
    /// # Errors
    ///
    /// Returns a configuration, route, or limit error when the local endpoint
    /// is unconfigured, no unexpired path exists, or the payload is too large.
    pub fn originate_link(
        &mut self,
        destination: EndpointId,
        payload: Vec<u8>,
        now_ms: u64,
    ) -> Result<u64, MeshError> {
        self.originate_unicast(
            PacketKind::Link,
            destination,
            payload,
            now_ms,
            MeshTrafficClass::Message,
        )
    }

    /// Originates a unicast packet of `kind` along the current path.
    fn originate_unicast(
        &mut self,
        kind: PacketKind,
        destination: EndpointId,
        payload: Vec<u8>,
        now_ms: u64,
        class: MeshTrafficClass,
    ) -> Result<u64, MeshError> {
        let local = self.local.ok_or(MeshError::InvalidEncoding(
            "mesh local endpoint is not configured",
        ))?;
        let (route_interface, route_next_hop) = self
            .router
            .as_ref()
            .and_then(|router| router.paths().lookup(destination, now_ms))
            .map(|route| (route.interface, route.next_hop))
            .ok_or(MeshError::InvalidEncoding("no route to mesh destination"))?;
        if !self
            .registry
            .interfaces()
            .iter()
            .any(|interface| interface.enabled && interface.id == route_interface)
        {
            return Err(MeshError::InvalidEncoding("route interface is disabled"));
        }
        self.next_sequence = self.next_sequence.saturating_add(1);
        let packet = MeshPacket::new(
            kind,
            local,
            destination,
            MAX_MESH_HOP_LIMIT,
            self.next_sequence,
            payload,
        )?;
        let bytes = encode_mesh_radio_frame(local, &packet)?;
        self.enqueue(
            class,
            MeshTransmission {
                interface: route_interface,
                next_hop: Some(route_next_hop),
                flood: false,
                bytes,
            },
        )?;
        Ok(self.next_sequence)
    }

    /// Drains queued locally originated frames in priority order: control
    /// first, then messages, then bulk traffic, interleaving neighbours fairly.
    pub fn drain_outbound(&mut self) -> Vec<MeshTransmission> {
        let mut drained = Vec::new();
        loop {
            let mut progress = false;
            let keys: Vec<QueueKey> = self.queues.keys().copied().collect();
            for key in keys {
                if let Some(queue) = self.queues.get_mut(&key)
                    && let Some(transmission) = queue.pop()
                {
                    drained.push(transmission);
                    self.queued_total = self.queued_total.saturating_sub(1);
                    progress = true;
                }
            }
            if !progress {
                break;
            }
        }
        self.queues.retain(|_, queue| queue.len() > 0);
        drained
    }

    /// Returns unexpired learned paths as printable API/UI records.
    #[must_use]
    pub fn paths_at(&self, now_ms: u64) -> Vec<MeshPathInfo> {
        let Some(router) = self.router.as_ref() else {
            return Vec::new();
        };
        router
            .paths()
            .entries()
            .values()
            .filter(|entry| entry.expires_at_ms > now_ms)
            .map(|entry| MeshPathInfo {
                destination: entry.destination.to_string(),
                next_hop: entry.next_hop.to_string(),
                interface: entry.interface.0,
                hops: entry.metric.hops,
                sequence: entry.sequence,
                expires_at_ms: entry.expires_at_ms,
            })
            .collect()
    }

    /// Decodes a radio-carried mesh frame (sender + packet) and routes it on
    /// interface id 1.
    ///
    /// # Errors
    ///
    /// Returns a decoding or routing error for malformed frames or an
    /// unconfigured local endpoint.
    pub fn ingest_radio_frame(
        &mut self,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<MeshDispatch, MeshError> {
        let (from, packet) = decode_mesh_radio_parts(bytes)?;
        self.ingest_wire(from, InterfaceId(1), packet, now_ms)
    }

    /// Decodes and routes one inbound mesh frame from `from` on `ingress`.
    ///
    /// # Errors
    ///
    /// Returns a decoding or routing error; configuration errors increment the
    /// error counter before returning.
    pub fn ingest_wire(
        &mut self,
        from: EndpointId,
        ingress: InterfaceId,
        bytes: &[u8],
        now_ms: u64,
    ) -> Result<MeshDispatch, MeshError> {
        let decoded = match MeshPacket::decode(bytes) {
            Ok(packet) => packet,
            Err(error) => {
                self.counters.errors = self.counters.errors.saturating_add(1);
                return Err(error);
            }
        };
        let Some(router) = self.router.as_mut() else {
            self.counters.errors = self.counters.errors.saturating_add(1);
            return Err(MeshError::InvalidEncoding(
                "mesh local endpoint is not configured",
            ));
        };
        let local = router.local();
        let actions = router.route(decoded, from, ingress, now_ms);
        self.counters.received = self.counters.received.saturating_add(1);
        let mut dispatch = MeshDispatch::default();
        let mut path_response_to: Option<EndpointId> = None;
        for action in actions {
            if self.relay_suspended
                && matches!(action, RouteAction::Forward { .. } | RouteAction::Flood(_))
            {
                self.counters.dropped = self.counters.dropped.saturating_add(1);
                continue;
            }
            match action {
                RouteAction::Deliver(delivered) => {
                    if delivered.kind == PacketKind::PathRequest
                        && delivered.destination == router.local()
                    {
                        path_response_to = Some(delivered.source);
                    }
                    self.counters.delivered = self.counters.delivered.saturating_add(1);
                    dispatch.delivered.push(delivered);
                }
                RouteAction::Forward {
                    interface,
                    next_hop,
                    packet: forwarded_packet,
                } => {
                    if let Ok(encoded) = encode_mesh_radio_frame(local, &forwarded_packet) {
                        self.counters.forwarded = self.counters.forwarded.saturating_add(1);
                        dispatch.transmissions.push(MeshTransmission {
                            interface,
                            next_hop: Some(next_hop),
                            flood: false,
                            bytes: encoded,
                        });
                    } else {
                        self.counters.errors = self.counters.errors.saturating_add(1);
                    }
                }
                RouteAction::Flood(flood_packet) => {
                    if let Ok(encoded) = encode_mesh_radio_frame(local, &flood_packet) {
                        let ingress_iface = self
                            .registry
                            .interfaces()
                            .iter()
                            .find(|interface| interface.id == ingress);
                        let ingress_role = ingress_iface.map(|interface| interface.role);
                        let radio_ingress = ingress_iface.is_some_and(|interface| {
                            matches!(
                                interface.kind,
                                MeshInterfaceKind::Rnode | MeshInterfaceKind::Kiss
                            )
                        });
                        for interface in self.registry.interfaces() {
                            if !interface.enabled {
                                continue;
                            }
                            if interface.id == ingress && !radio_ingress {
                                continue;
                            }
                            // Scoped discovery/forwarding: a local segment must
                            // not relay floods back onto another local segment.
                            if interface.id != ingress
                                && ingress_role == Some(MeshInterfaceRole::Local)
                                && interface.role == MeshInterfaceRole::Local
                            {
                                continue;
                            }
                            self.counters.flooded = self.counters.flooded.saturating_add(1);
                            dispatch.transmissions.push(MeshTransmission {
                                interface: interface.id,
                                next_hop: None,
                                flood: true,
                                bytes: encoded.clone(),
                            });
                        }
                    } else {
                        self.counters.errors = self.counters.errors.saturating_add(1);
                    }
                }
                RouteAction::Drop(reason) => {
                    self.counters.dropped = self.counters.dropped.saturating_add(1);
                    dispatch.drops.push(reason);
                }
            }
        }
        if let Some(destination) = path_response_to {
            self.append_path_response(local, destination, now_ms, &mut dispatch);
        }
        Ok(dispatch)
    }

    /// Queues a path response back to the requester along the learned reverse
    /// path and appends the resulting transmissions to `dispatch`.
    fn append_path_response(
        &mut self,
        local: EndpointId,
        destination: EndpointId,
        now_ms: u64,
        dispatch: &mut MeshDispatch,
    ) {
        self.next_sequence = self.next_sequence.saturating_add(1);
        let Ok(response) = MeshPacket::new(
            PacketKind::PathResponse,
            local,
            destination,
            MAX_MESH_HOP_LIMIT,
            self.next_sequence,
            Vec::new(),
        ) else {
            return;
        };
        let Some((interface, next_hop)) = self
            .router
            .as_ref()
            .and_then(|router| router.paths().lookup(destination, now_ms))
            .map(|route| (route.interface, route.next_hop))
        else {
            return;
        };
        if !self
            .registry
            .interfaces()
            .iter()
            .any(|entry| entry.enabled && entry.id == interface)
        {
            return;
        }
        let Ok(encoded) = encode_mesh_radio_frame(local, &response) else {
            return;
        };
        dispatch.transmissions.push(MeshTransmission {
            interface,
            next_hop: Some(next_hop),
            flood: false,
            bytes: encoded,
        });
    }
}

/// Encodes a mesh packet with its per-hop sender for transmission over a
/// shared radio interface.
///
/// # Errors
///
/// Returns a limit error when the packet cannot be encoded or the sender is
/// the broadcast endpoint.
pub fn encode_mesh_radio_frame(
    sender: EndpointId,
    packet: &MeshPacket,
) -> Result<Vec<u8>, MeshError> {
    if sender == broadcast_endpoint() {
        return Err(MeshError::InvalidEncoding("broadcast radio sender"));
    }
    let encoded = packet.encode()?;
    let mut out = Vec::with_capacity(
        MESH_RADIO_MAGIC
            .len()
            .saturating_add(16)
            .saturating_add(encoded.len()),
    );
    out.extend_from_slice(MESH_RADIO_MAGIC);
    out.extend_from_slice(sender.as_bytes());
    out.extend_from_slice(&encoded);
    Ok(out)
}

/// Decodes a radio-carried mesh frame into `(sender, packet_bytes)`.
///
/// # Errors
///
/// Returns a decoding or limit error for malformed or oversized frames.
pub fn decode_mesh_radio_frame(bytes: &[u8]) -> Result<(EndpointId, Vec<u8>), MeshError> {
    let (sender, packet) = decode_mesh_radio_parts(bytes)?;
    let _decoded = MeshPacket::decode(packet)?;
    Ok((sender, packet.to_vec()))
}

/// Splits a radio-carried mesh frame into `(sender, packet_bytes)` without
/// decoding the inner mesh packet.
fn decode_mesh_radio_parts(bytes: &[u8]) -> Result<(EndpointId, &[u8]), MeshError> {
    if bytes.len() > MAX_MESH_RADIO_FRAME_BYTES {
        return Err(MeshError::LimitExceeded("radio frame"));
    }
    let magic = bytes
        .get(..4)
        .ok_or(MeshError::InvalidEncoding("truncated radio frame"))?;
    if magic != MESH_RADIO_MAGIC {
        return Err(MeshError::InvalidEncoding("invalid radio frame magic"));
    }
    let sender_bytes: [u8; 16] = bytes
        .get(4..20)
        .ok_or(MeshError::InvalidEncoding("missing radio sender"))?
        .try_into()
        .map_err(|_| MeshError::InvalidEncoding("truncated radio sender"))?;
    let sender = EndpointId::from_bytes(sender_bytes);
    if sender == broadcast_endpoint() {
        return Err(MeshError::InvalidEncoding("broadcast radio sender"));
    }
    let packet = bytes
        .get(20..)
        .ok_or(MeshError::InvalidEncoding("missing radio packet"))?;
    Ok((sender, packet))
}

/// Builds a broadcast announcement packet at the maximum hop limit.
///
/// # Errors
///
/// Returns a packet limit error when the payload exceeds the mesh budget.
pub fn announcement_packet(
    source: EndpointId,
    sequence: u64,
    payload: Vec<u8>,
) -> Result<MeshPacket, MeshError> {
    MeshPacket::new(
        PacketKind::Announce,
        source,
        broadcast_endpoint(),
        MAX_MESH_HOP_LIMIT,
        sequence,
        payload,
    )
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::unwrap_used,
        clippy::indexing_slicing,
        reason = "mesh binding tests assert fixed interface traffic and dispatch vectors"
    )]

    use super::*;
    use net_mesh::MAX_MESH_HOP_LIMIT;

    fn id(byte: u8) -> EndpointId {
        EndpointId::from_bytes([byte; 16])
    }

    fn radio(enabled: bool, kind: RadioKind) -> RadioConfig {
        RadioConfig {
            enabled,
            kind,
            device: Some(String::from("/dev/ttyACM0")),
            ..RadioConfig::default()
        }
    }

    #[test]
    fn radio_config_maps_to_rnode_and_kiss_interfaces() {
        let rnode = MeshInterfaceRegistry::from_radio_config(&radio(true, RadioKind::Rnode));
        assert_eq!(rnode.interfaces().len(), 1);
        assert_eq!(rnode.interfaces()[0].kind, MeshInterfaceKind::Rnode);
        assert_eq!(rnode.interfaces()[0].role, MeshInterfaceRole::Local);
        let kiss = MeshInterfaceRegistry::from_radio_config(&radio(true, RadioKind::Kiss));
        assert_eq!(kiss.interfaces()[0].kind, MeshInterfaceKind::Kiss);
        let disabled = MeshInterfaceRegistry::from_radio_config(&radio(false, RadioKind::Rnode));
        assert_eq!(disabled.interfaces(), &[]);
    }

    #[test]
    fn runtime_routes_announcement_and_unicast_between_radio_interfaces() {
        let a = id(1);
        let b = id(2);
        let c = id(3);
        let mut registry = MeshInterfaceRegistry::new();
        registry
            .register(MeshInterface {
                id: InterfaceId(1),
                name: String::from("rnode0"),
                kind: MeshInterfaceKind::Rnode,
                role: MeshInterfaceRole::Local,
                enabled: true,
                mtu: 255,
            })
            .unwrap();
        registry
            .register(MeshInterface {
                id: InterfaceId(2),
                name: String::from("kiss0"),
                kind: MeshInterfaceKind::Kiss,
                role: MeshInterfaceRole::Relay,
                enabled: true,
                mtu: 255,
            })
            .unwrap();
        let mut runtime = MeshRuntime::with_local_endpoint(b, registry).unwrap();

        let announce_a = announcement_packet(a, 1, vec![1])
            .unwrap()
            .encode()
            .unwrap();
        let dispatch = runtime
            .ingest_wire(a, InterfaceId(1), &announce_a, 100)
            .unwrap();
        assert_eq!(dispatch.delivered.len(), 1);
        assert_eq!(dispatch.transmissions.len(), 2);
        assert!(
            dispatch
                .transmissions
                .iter()
                .any(|tx| tx.interface == InterfaceId(1) && tx.flood)
        );
        assert!(
            dispatch
                .transmissions
                .iter()
                .any(|tx| tx.interface == InterfaceId(2) && tx.flood)
        );
        for transmission in &dispatch.transmissions {
            assert!(transmission.bytes.starts_with(MESH_RADIO_MAGIC));
            let (sender, _) = decode_mesh_radio_frame(&transmission.bytes).unwrap();
            assert_eq!(sender, b);
        }
        assert_eq!(runtime.counters().flooded, 2);

        let announce_c = announcement_packet(c, 1, vec![2])
            .unwrap()
            .encode()
            .unwrap();
        let _actions = runtime
            .ingest_wire(c, InterfaceId(2), &announce_c, 110)
            .unwrap();
        let data = MeshPacket::new(PacketKind::Data, a, c, 8, 9, vec![7])
            .unwrap()
            .encode()
            .unwrap();
        let routed = runtime.ingest_wire(a, InterfaceId(1), &data, 120).unwrap();
        assert_eq!(routed.delivered.len(), 0);
        assert_eq!(routed.transmissions.len(), 1);
        assert_eq!(routed.transmissions[0].interface, InterfaceId(2));
        assert_eq!(routed.transmissions[0].next_hop, Some(c));
        assert!(routed.transmissions[0].bytes.starts_with(MESH_RADIO_MAGIC));
        let (sender, packet_bytes) =
            decode_mesh_radio_frame(&routed.transmissions[0].bytes).unwrap();
        assert_eq!(sender, b);
        let forwarded = MeshPacket::decode(&packet_bytes).unwrap();
        assert_eq!(forwarded.kind, PacketKind::Data);
        assert_eq!(forwarded.source, a);
        assert_eq!(forwarded.destination, c);
        assert_eq!(runtime.counters().forwarded, 1);
        assert!(
            runtime
                .diagnostics_detail()
                .contains("interfaces=2 enabled=2 local_configured=true")
        );
    }

    #[test]
    fn unconfigured_runtime_rejects_and_counts_bad_frames() {
        let mut runtime = MeshRuntime::from_radio_config(&radio(true, RadioKind::Rnode));
        let announce = announcement_packet(id(1), 1, vec![1])
            .unwrap()
            .encode()
            .unwrap();
        assert!(
            runtime
                .ingest_wire(id(1), InterfaceId(1), &announce, 100)
                .is_err()
        );
        assert!(
            runtime
                .ingest_wire(id(1), InterfaceId(1), &[0_u8, 1], 100)
                .is_err()
        );
        assert_eq!(runtime.counters().errors, 2);
        let packet = MeshPacket::new(
            PacketKind::Data,
            id(1),
            broadcast_endpoint(),
            MAX_MESH_HOP_LIMIT,
            1,
            vec![1],
        )
        .unwrap();
        assert_eq!(packet.hop_limit, MAX_MESH_HOP_LIMIT);
    }

    #[test]
    fn radio_frame_round_trip_routes_and_exposes_paths() {
        let a = id(1);
        let b = id(2);
        let mut registry = MeshInterfaceRegistry::new();
        registry
            .register(MeshInterface {
                id: InterfaceId(1),
                name: String::from("rnode0"),
                kind: MeshInterfaceKind::Rnode,
                role: MeshInterfaceRole::Local,
                enabled: true,
                mtu: 255,
            })
            .unwrap();
        let mut runtime = MeshRuntime::with_local_endpoint(b, registry).unwrap();
        let announce = announcement_packet(a, 7, vec![1]).unwrap();
        let frame = encode_mesh_radio_frame(a, &announce).unwrap();
        let (sender, packet_bytes) = decode_mesh_radio_frame(&frame).unwrap();
        assert_eq!(sender, a);
        assert!(!packet_bytes.is_empty());
        let dispatch = runtime.ingest_radio_frame(&frame, 500).unwrap();
        assert_eq!(dispatch.delivered.len(), 1);
        let paths = runtime.paths_at(500);
        assert_eq!(paths.len(), 1);
        assert_eq!(paths[0].next_hop, a.to_string());
        assert_eq!(paths[0].hops, 1);
        assert!(runtime.diagnostics_detail().contains("route="));
        assert!(runtime.paths_at(4_000_000).is_empty());
    }

    #[test]
    fn originates_announce_and_routed_data_frames() {
        let a = id(1);
        let c = id(3);
        let mut registry = MeshInterfaceRegistry::new();
        registry
            .register(MeshInterface {
                id: InterfaceId(1),
                name: String::from("rnode0"),
                kind: MeshInterfaceKind::Rnode,
                role: MeshInterfaceRole::Local,
                enabled: true,
                mtu: 255,
            })
            .unwrap();
        let mut runtime = MeshRuntime::with_local_endpoint(a, registry).unwrap();
        assert_eq!(runtime.originate_announce(vec![1, 2, 3]).unwrap(), 1);
        let announce = runtime.drain_outbound();
        assert_eq!(announce.len(), 1);
        assert!(announce[0].flood);
        assert!(runtime.drain_outbound().is_empty());

        let announce_c = announcement_packet(c, 3, vec![4]).unwrap();
        let frame = encode_mesh_radio_frame(c, &announce_c).unwrap();
        let _actions = runtime.ingest_radio_frame(&frame, 100).unwrap();
        assert_eq!(runtime.originate_data(c, vec![9, 9], 100).unwrap(), 2);
        let data = runtime.drain_outbound();
        assert_eq!(data.len(), 1);
        assert!(!data[0].flood);
        assert_eq!(data[0].next_hop, Some(c));
        assert!(runtime.originate_data(id(9), vec![1], 100).is_err());
    }

    #[test]
    fn single_radio_rebroadcasts_floods_and_answers_path_requests() {
        let a = id(1);
        let b = id(2);
        let c = id(3);
        let mut registry = MeshInterfaceRegistry::new();
        registry
            .register(MeshInterface {
                id: InterfaceId(1),
                name: String::from("rnode0"),
                kind: MeshInterfaceKind::Rnode,
                role: MeshInterfaceRole::Local,
                enabled: true,
                mtu: 255,
            })
            .unwrap();
        let mut runtime = MeshRuntime::with_local_endpoint(b, registry).unwrap();

        let announce = announcement_packet(a, 1, vec![1]).unwrap();
        let frame = encode_mesh_radio_frame(a, &announce).unwrap();
        let dispatch = runtime.ingest_radio_frame(&frame, 100).unwrap();
        assert_eq!(dispatch.delivered.len(), 1);
        assert_eq!(dispatch.transmissions.len(), 1);
        assert!(dispatch.transmissions[0].flood);
        assert_eq!(dispatch.transmissions[0].interface, InterfaceId(1));
        let (sender, packet_bytes) =
            decode_mesh_radio_frame(&dispatch.transmissions[0].bytes).unwrap();
        assert_eq!(sender, b);
        let flooded = MeshPacket::decode(&packet_bytes).unwrap();
        assert_eq!(flooded.kind, PacketKind::Announce);
        assert_eq!(flooded.source, a);

        let request = MeshPacket::new(
            PacketKind::PathRequest,
            c,
            b,
            MAX_MESH_HOP_LIMIT,
            2,
            Vec::new(),
        )
        .unwrap();
        let request_frame = encode_mesh_radio_frame(c, &request).unwrap();
        let answered = runtime.ingest_radio_frame(&request_frame, 110).unwrap();
        assert_eq!(answered.delivered.len(), 1);
        assert_eq!(answered.transmissions.len(), 1);
        assert!(!answered.transmissions[0].flood);
        assert_eq!(answered.transmissions[0].next_hop, Some(c));
        let (response_sender, response_bytes) =
            decode_mesh_radio_frame(&answered.transmissions[0].bytes).unwrap();
        assert_eq!(response_sender, b);
        let response = MeshPacket::decode(&response_bytes).unwrap();
        assert_eq!(response.kind, PacketKind::PathResponse);
        assert_eq!(response.source, b);
        assert_eq!(response.destination, c);
        assert!(!answered.drops.contains(&DropReason::LocalSourceLoop));
    }
}
