// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-config`: layered declarative TOML configuration with JSON Schema,
//! restrict-only signed system policy, deterministic provenance, explain
//! views, and plan/apply diffs.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod error;
pub mod loader;
pub mod patch;
pub mod plan;
pub mod policy;
pub mod preset;
pub mod provenance;
pub mod resolver;
pub mod schema;
pub mod settings;

pub use error::ConfigError;
pub use loader::{
    ConfigLayerPaths, load_config_document_file, load_config_patch_file, load_layered_config,
    load_signed_policy_file, write_config_document_file,
};
pub use patch::{
    ConfigPatch, ContributionPatch, CryptoPatch, DnsPatch, MediaPatch, MessagingPatch,
    NetworkPatch, NodePatch, PluginsPatch, RadioPatch, ResiliencePatch, RoutingPatch, SecretsPatch,
    StoreForwardPatch, TelemetryPatch, VpnPatch,
};
pub use plan::{
    AirtimeImpact, AppliedConfig, BlastRadius, ChangeClass, ChangeKind, ConfigChange, ConfigPlan,
    ConfigPlanner,
};
pub use policy::{ConfigPolicy, MAX_CONFIG_POLICY_BYTES, SignedConfigPolicy};
pub use provenance::{
    ConfigLayer, ConfigProvenanceEntry, CryptoExplainView, ExplainValue, PolicyExplainView,
    ResilienceExplainView,
};
pub use resolver::{ConfigPolicyLayer, ConfigResolver, EffectiveConfig, flatten_document};
pub use schema::{
    CONFIG_SCHEMA_VERSION, ConfigDocument, ContributionConfig, CryptoConfig, DnsConfig, DnsMode,
    MAX_CONFIG_BYTES, MAX_CONFIG_MESH_INTERFACES, MediaConfig, MeshInterfaceConfig,
    MeshInterfaceKindConfig, MeshInterfaceRoleConfig, MessagingConfig, NetworkConfig, NodeConfig,
    NodeRoleName, PluginsConfig, PresetName, RadioConfig, RadioKind, RadioParameters,
    RadioRegionPreset, ResilienceConfig, RoutingConfig, RoutingProfileName, SecretRef,
    SecretsConfig, StoreForwardConfig, TelemetryConfig, VpnConfig, migrate_toml_str,
};
