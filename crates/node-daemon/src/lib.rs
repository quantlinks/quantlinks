// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `node-daemon`: privileged `netd` daemon assembly with local authority
//! binding, role-scoped surfaces, crash-only journal reconciliation,
//! plan/apply policy and airtime wiring, workload supervision, emergency stop,
//! time-confidence sourcing, observability hooks, and service-manager assets.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::option_if_let_else,
    clippy::needless_pass_by_value,
    clippy::large_enum_variant,
    clippy::too_many_lines,
    clippy::missing_const_for_fn,
    clippy::must_use_candidate,
    clippy::used_underscore_binding,
    clippy::significant_drop_tightening,
    clippy::arithmetic_side_effects,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; public result APIs use typed DaemonError variants; daemon locks cover coherent multi-field state transitions"
)]

extern crate alloc;

pub mod access;
mod access_delivery;
pub mod access_transport;
pub mod audit;
pub mod connectivity;
pub mod contribution;
pub mod daemon;
pub mod dns_stub;
pub mod error;
pub mod fastpath;
pub mod frame_transport;
pub mod host;
pub mod host_platform;
pub mod identity;
pub mod journal;
pub mod local;
pub mod local_auth;
pub mod mesh;
pub mod mesh_link;
pub mod messaging;
pub mod obs;
pub mod policy;
pub mod radio;
pub mod resolver_host;
pub mod resource;
pub mod role;
pub mod role_entry;
pub mod service;
pub mod service_directory;
pub mod support;
pub mod support_agent;
pub mod telemetry;
pub mod telemetry_export;
pub mod telemetry_ingest;
pub mod time_source;
pub mod update;
pub mod web;
pub mod workloads;
pub mod workspace;

pub use access::{
    AccessRuntime, DaemonResourceProvider, initialize_owner_public, read_owner_public,
};
pub use access_transport::{AccessAdminServer, AccessPairingServer, admin_call, pairing_call};
pub use audit::{
    CONTROL_AUDIT_FILE_NAME, ControlAuditEntry, ControlAuditLog, MAX_CONTROL_AUDIT_ENTRIES,
};
pub use connectivity::{
    CONNECTIVITY_FILE_NAME, ConnectivityMode, ConnectivityStore, MAX_PAUSE_REASON_BYTES,
};
pub use contribution::ContributionLimits;
pub use daemon::{Daemon, DaemonConfig, LaunchCredentials};
pub use dns_stub::{DNS_POLICY_FILE_NAME, DnsPolicyStore, DnsStubRuntime, DnsStubStatus};
pub use error::DaemonError;
pub use host::{HostNetwork, HostNetworkSnapshot, MockHostNetwork, NetworkIntent};
pub use host_platform::{
    CommandRunner, PlatformHostNetwork, PlatformHostOps, SystemCommandRunner, SystemHostOps,
};
pub use identity::{IdentityBackend, IdentityCustody, NODE_KEY_ID, USER_KEY_ID};
pub use journal::{
    Doctor, DoctorReport, FileJournal, InstanceLock, JournalStore, JournaledNetworkState,
    MemoryJournal, ReconcileReport, reconcile_network_state,
};
pub use local::{
    LocalCall, LocalClient, LocalConnection, LocalEndpoint, LocalListener, LocalRequest,
    LocalResponse, LocalServer, MAX_LOCAL_LINE_BYTES,
};
pub use local_auth::{PeerCredentials, PeerValidator, SESSION_TOKEN_BYTES, SessionToken};
pub use mesh::{
    MAX_MESH_INTERFACES, MeshCounters, MeshDispatch, MeshInterface, MeshInterfaceKind,
    MeshInterfaceRegistry, MeshInterfaceRole, MeshRuntime, MeshTransmission,
};
pub use mesh_link::{
    LinkEvent, MAX_RECEIVED_LINK_DATA, MeshLinkCounters, MeshLinkRuntime, MeshLinkStatus,
};
pub use net_local_ipc::LocalIpcError;
pub use obs::{
    NoopObservability, ObservabilityBridge, ObservabilityEvent, ObservabilityHook,
    default_observability_pipeline, observability_config_disabled, observability_config_otlp,
};
pub use policy::{
    MAX_SIGNED_POLICY_BUNDLE_BYTES, PolicyEnforcer, PolicyEvaluation, load_signed_policy_bundle,
};
pub use radio::{MAX_RADIO_RX_QUEUE, RadioDriver, RadioModemSettings, RadioRuntime, RadioStatus};
pub use resource::{
    RESOURCE_STATE_FILE_NAME, ResourceOutbound, ResourceRuntime, ResourceTransferStatus,
};
pub use role::{IdentityRequirement, NodeRole, RoleProfile, Surface};
pub use role_entry::{SelfHostRole, check_role_surfaces, role_table, run_cli};
pub use service::{DaemonState, MAX_RETAINED_LOG_LINES, run_service_cli, serve_foreground};
pub use service_directory::{
    MAX_LEARNED_SERVICE_CATALOGS, SERVICE_DIRECTORY_FILE_NAME, ServiceDirectory,
};
pub use support::{SUPPORT_INBOX_FILE_NAME, SupportRuntime};
pub use support_agent::{
    MAX_AGENT_APPROVAL_AGE_MS, MAX_AGENT_APPROVER_BYTES, SUPPORT_AGENT_UNTRUSTED_NOTICE,
    SupportAgentApproval, SupportAgentBundle, SupportAgentReplyAuthorization,
};
pub use telemetry::{PublicTelemetryCredential, TelemetryConsentStatus, TelemetryRuntime};
pub use telemetry_export::{
    enroll_unlinkable, load_admin_token_file, observation_from_projection,
    submit_public_observation,
};
pub use telemetry_ingest::{TelemetryIngestRuntime, TelemetryIngestStatus};
pub use time_source::{
    BASE_UNCERTAINTY_MS, MAX_PEER_MEDIAN_DISAGREEMENT_MS, TimeConfidenceEstimator, TimeConfig,
    TimeSample, TimeSourceKind,
};
pub use update::{
    UpdateControlConfig, build_update_engine, load_trust_root_json, parse_signed_manifest_json,
    parse_trust_root_json, parse_update_channel,
};
pub use web::{
    NodeWebAuthorizer, NodeWebBackend, ShutdownController, WebPolicy, WebRequest, WebServer,
};
pub use workloads::{
    DtnRuntime, DtnTransmitReport, ServiceGatewayHandler, WORKLOAD_BLOB_STORE,
    WORKLOAD_CONTROL_PLANE, WORKLOAD_DTN_CUSTODY, WORKLOAD_MEDIA_ENGINE, WORKLOAD_PLUGIN_HOST,
    WORKLOAD_RELAY_CORE, WORKLOAD_SITE_GATEWAY, WORKLOAD_SYNC_ROOM, WORKLOAD_TUN_VPN,
    WorkloadServiceSnapshot, WorkloadServices, ensure_workload_allowed, plugin_role,
    workload_ids_for_role, workload_surface,
};
pub use workspace::{
    CONTACTS_FILE_NAME, ContactRecord, ContactStore, EXTRAS_FILE_NAME, MAX_PROFILE_TOML_BYTES,
    MAX_SHARE_LINKS, MAX_SYNC_CONFLICTS, MAX_SYNC_FOLDERS, MAX_WORKSPACE_CONTACTS,
    MAX_WORKSPACE_PROFILES, PROFILES_FILE_NAME, ProfileRecord, ProfileStore, ShareLinkRecord,
    SyncConflictRecord, SyncFolderRecord, WorkspaceExtrasStore, safety_number,
    validate_profile_toml,
};
