//! Daemon-side mesh interface registry and RNode/KISS frame binding.
//!
//! `net-mesh` owns packet encoding, path selection, and forwarding decisions.
//! This module binds those decisions to the daemon's configured radio
//! interfaces: it maps the existing `[radio]` RNode/KISS modem into one mesh
//! interface, exposes an extensible bounded registry for additional
//! interfaces, decodes inbound frames, and emits per-interface outbound frames
//! for the radio worker. Payload encryption, link protocols, and airtime
//! enforcement remain outside this binding.

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

use net_config::{RadioConfig, RadioKind};
use net_mesh::packet::broadcast_endpoint;
use net_mesh::{
    DropReason, EndpointId, InterfaceId, MAX_MESH_HOP_LIMIT, MeshError, MeshPacket, MeshRouter,
    PacketKind, PathTable, RouteAction,
};

/// Maximum number of configured mesh interfaces.
pub const MAX_MESH_INTERFACES: usize = 16;
/// Default route-table capacity for the daemon mesh binding.
const DEFAULT_PATH_CAPACITY: usize = 1_024;
/// Default duplicate-suppression cache size.
const DEFAULT_SEEN_CAPACITY: usize = 4_096;
/// Default announcement route lifetime (one hour).
const DEFAULT_ANNOUNCE_TTL_MS: u64 = 3_600_000;
/// Default duplicate-suppression window (one minute).
const DEFAULT_DEDUPE_TTL_MS: u64 = 60_000;

/// Physical or logical mesh interface kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeshInterfaceKind {
    /// External `RNode` serial modem.
    Rnode,
    /// KISS TNC serial modem.
    Kiss,
}

impl MeshInterfaceKind {
    /// Returns the stable diagnostic key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Rnode => "rnode",
            Self::Kiss => "kiss",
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
        format!(
            "interfaces={} enabled={} local_configured={} paths={} received={} delivered={} forwarded={} flooded={} dropped={} errors={}",
            self.registry.interfaces.len(),
            self.registry.enabled_count(),
            self.local.is_some(),
            paths,
            self.counters.received,
            self.counters.delivered,
            self.counters.forwarded,
            self.counters.flooded,
            self.counters.dropped,
            self.counters.errors
        )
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
        let actions = router.route(decoded, from, ingress, now_ms);
        self.counters.received = self.counters.received.saturating_add(1);
        let mut dispatch = MeshDispatch::default();
        for action in actions {
            match action {
                RouteAction::Deliver(delivered) => {
                    self.counters.delivered = self.counters.delivered.saturating_add(1);
                    dispatch.delivered.push(delivered);
                }
                RouteAction::Forward {
                    interface,
                    next_hop,
                    packet: forwarded_packet,
                } => {
                    if let Ok(encoded) = forwarded_packet.encode() {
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
                    if let Ok(encoded) = flood_packet.encode() {
                        for interface in self.registry.interfaces() {
                            if interface.enabled && interface.id != ingress {
                                self.counters.flooded = self.counters.flooded.saturating_add(1);
                                dispatch.transmissions.push(MeshTransmission {
                                    interface: interface.id,
                                    next_hop: None,
                                    flood: true,
                                    bytes: encoded.clone(),
                                });
                            }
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
        Ok(dispatch)
    }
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
        assert_eq!(dispatch.transmissions.len(), 1);
        assert_eq!(dispatch.transmissions[0].interface, InterfaceId(2));
        assert!(dispatch.transmissions[0].flood);
        assert_eq!(runtime.counters().flooded, 1);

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
}
