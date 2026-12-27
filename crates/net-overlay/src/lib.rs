// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-overlay`: E2+ Kademlia DHT records and unannounce, rendezvous and
//! routing profile plumbing, Profile A direct multipath orchestration with
//! relay fallback, and Profile B compact spanning-tree mesh.
//!
//! The crate is deterministic and sans-io: clocks, network delivery, and
//! transport hooks are injected so churn/partition and unannounce timeout tests
//! run without wall-clock flakiness.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; capability structs are intentional"
)]

extern crate alloc;

pub mod dht;
pub mod driver;
pub mod error;
pub mod mesh;
pub mod privacy;
pub mod rendezvous;
pub mod service;
pub mod simulation;
pub mod suspend;
pub mod tunnel;
pub(crate) mod wire;

pub use dht::{
    DEFAULT_K, DHT_KEY_LEN, DhtKey, DhtNode, DhtRecord, ImmutableRecord, MAX_DHT_RECORD_BYTES,
    MAX_DHT_RECORDS, MAX_DHT_VALUE_BYTES, MAX_MUTABLE_NAMESPACE_BYTES, MutableRecord, PeerContact,
    PutOutcome, RoutingTable, ensure_dht_envelope, immutable_key_for, mutable_key_for,
    namespaced_mutable_key_for, validate_mutable_namespace, xor_distance,
};
pub use driver::{
    MAX_INBOUND_REVOCATIONS, MAX_INBOUND_TUNNEL_CELLS, MAX_OVERLAY_PACKET_BYTES, OverlayDriver,
    OverlayPacket,
};
pub use error::OverlayError;
pub use mesh::{
    CgnatFallback, DEFAULT_SOFT_TTL_MS, HOP_PENALTY, LanMode, LanMulticast, LinkMetric,
    MAX_MESH_BEACON_BYTES, MeshNodeId, MeshTreeCrdt, NatType, NeighborLink, RouteResult,
    SignedMeshBeacon, TreeEdge, better_edge, cgnat_policy, cgnat_relay_address, choose_parent,
    greedy_route, path_to_root, tree_distance,
};
pub use privacy::{
    AnonymousSessionId, DEFAULT_BUILD_DELAY_MAX_MS, DEFAULT_BUILD_DELAY_MIN_MS, DeterministicRng,
    F2fDarknet, GuardAllocator, GuardCandidate, GuardSelectionHook, GuardSet, ProfileCPolicy,
    RandomSource, RandomizedBuildDelay, SubnetDiversityHook, enforce_profile_c_session,
    profile_c_policy,
};
pub use rendezvous::{
    AnnounceMode, LowestLatencyRelay, MAX_BINDING_ADDRESSES, MAX_RELAY_ADDRESSES, PathCandidate,
    PeerBinding, ProfileAConfig, ProfileAResult, RelayCandidate, RelayFallback, RendezvousPlan,
    SignedPeerBinding, binding_summary, plan_rendezvous, select_profile_a_paths,
    select_profile_a_with_relay,
};
pub use service::{
    MAX_SERVICE_DESCRIPTORS, MAX_SERVICE_ID_BYTES, MAX_SERVICE_LABEL_BYTES,
    MAX_SERVICE_LOCATOR_BYTES, SERVICE_CATALOG_NAMESPACE, ServiceCatalog, ServiceDescriptor,
    ServiceKind, SignedServiceCatalog, service_catalog_key_for,
};
pub use simulation::MeshSimulation;
pub use suspend::{SuspendController, SuspendOutcome, SuspendPhase, UnannounceRequest};
pub use tunnel::{
    DeliveryOutcome, GarlicBundle, GarlicClove, LatencyPolicy, MAX_CLOVE_PAYLOAD,
    MAX_GARLIC_BUNDLE_BYTES, MAX_GARLIC_CLOVES, MAX_SESSION_STREAMS, MAX_TUNNEL_CELL_BYTES,
    MAX_TUNNEL_CELL_PAYLOAD, PROFILE_C_HOPS, SessionMux, TUNNEL_CELL_MAGIC, TUNNEL_CELL_VERSION,
    Tunnel, TunnelCell, TunnelCommand, TunnelDirection, TunnelId, TunnelSimulation, TunnelState,
    TunnelTelemetry, select_three_hops,
};
