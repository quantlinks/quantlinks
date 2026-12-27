// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Declarative configuration schema, TOML authoring, JSON Schema generation,
//! validation, and schema migration.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_envelope::{IntentPreset, PresetRequest, RoutingProfile};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;

/// Current configuration schema version.
pub const CONFIG_SCHEMA_VERSION: u32 = 1;
/// Maximum configuration document bytes accepted from untrusted input.
pub const MAX_CONFIG_BYTES: usize = 1_048_576;

/// Intent preset name serialized in TOML.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum PresetName {
    /// Fast transfer.
    FastTransfer,
    /// Private browse.
    PrivateBrowse,
    /// Anonymous.
    Anonymous,
    /// LAN mesh.
    LanMesh,
    /// Field E0 preset.
    Field,
    /// Deep-space preset.
    DeepSpace,
}

impl PresetName {
    /// Converts to the Phase 4 intent preset.
    #[must_use]
    pub const fn to_intent_preset(self) -> IntentPreset {
        match self {
            Self::FastTransfer => IntentPreset::FastTransfer,
            Self::PrivateBrowse => IntentPreset::PrivateBrowse,
            Self::Anonymous => IntentPreset::Anonymous,
            Self::LanMesh => IntentPreset::LanMesh,
            Self::Field => IntentPreset::Field,
            Self::DeepSpace => IntentPreset::DeepSpace,
        }
    }

    /// Returns the stable preset key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::FastTransfer => "fast-transfer",
            Self::PrivateBrowse => "private-browse",
            Self::Anonymous => "anonymous",
            Self::LanMesh => "lan-mesh",
            Self::Field => "field",
            Self::DeepSpace => "deep-space",
        }
    }
}

/// Routing profile name serialized in TOML.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum RoutingProfileName {
    /// Direct multipath (Profile A).
    DirectMultipath,
    /// Compact spanning mesh (Profile B).
    CompactSpanningMesh,
    /// Garlic mixnet (Profile C).
    GarlicMixnet,
    /// Constrained parcel (Profile D).
    ConstrainedParcel,
}

impl RoutingProfileName {
    /// Converts to the Phase 4 routing profile.
    #[must_use]
    pub const fn to_routing_profile(self) -> RoutingProfile {
        match self {
            Self::DirectMultipath => RoutingProfile::DirectMultipath,
            Self::CompactSpanningMesh => RoutingProfile::CompactSpanningMesh,
            Self::GarlicMixnet => RoutingProfile::GarlicMixnet,
            Self::ConstrainedParcel => RoutingProfile::ConstrainedParcel,
        }
    }

    /// Returns the stable profile key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::DirectMultipath => "direct-multipath",
            Self::CompactSpanningMesh => "compact-spanning-mesh",
            Self::GarlicMixnet => "garlic-mixnet",
            Self::ConstrainedParcel => "constrained-parcel",
        }
    }
}

/// Node role name serialized in TOML.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum NodeRoleName {
    /// Workstation/personal node.
    Desktop,
    /// Server/relay appliance.
    HeadlessRelay,
    /// E0 constrained-site relay.
    FieldRelay,
    /// Fixed-function managed node.
    Appliance,
    /// Ephemeral test node.
    Ci,
}

impl NodeRoleName {
    /// Returns the stable role key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::HeadlessRelay => "headless-relay",
            Self::FieldRelay => "field-relay",
            Self::Appliance => "appliance",
            Self::Ci => "ci",
        }
    }
}

/// DNS mode for VPN sessions.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum DnsMode {
    /// No tunnel DNS.
    Disabled,
    /// Local split DNS only.
    LocalSplit,
    /// Remote tunnel DNS.
    Remote,
}

/// Keystore handle reference (`keystore:<handle>`); config never carries key material.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(transparent)]
#[schemars(transparent, extend("pattern" = "^keystore:[A-Za-z0-9._-]{1,119}$", "minLength" = 10, "maxLength" = 128))]
pub struct SecretRef(String);

impl SecretRef {
    /// Creates a validated keystore handle reference.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::SecretReferenceInvalid`] for malformed or raw secrets.
    pub fn parse(handle: &str) -> Result<Self, ConfigError> {
        if handle.len() > 128 || !handle.starts_with("keystore:") {
            return Err(ConfigError::SecretReferenceInvalid(
                "secret references must be keystore: handles",
            ));
        }
        let suffix = handle.strip_prefix("keystore:").unwrap_or("");
        if suffix.is_empty()
            || !suffix
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.'))
        {
            return Err(ConfigError::SecretReferenceInvalid(
                "keystore handle contains invalid characters",
            ));
        }
        Ok(Self(String::from(handle)))
    }

    /// Returns the handle string.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Node identity and intent preset settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NodeConfig {
    /// Node role.
    pub role: NodeRoleName,
    /// Intent preset.
    pub preset: PresetName,
    /// Optional display name (1-64 printable bytes, no control characters).
    #[schemars(length(min = 1, max = 64))]
    pub display_name: Option<String>,
    /// Optional measured link rate in bits per second for preset validation (must be non-zero when set).
    #[schemars(range(min = 1))]
    pub link_rate_bps: Option<u64>,
}

impl Default for NodeConfig {
    fn default() -> Self {
        Self {
            role: NodeRoleName::Desktop,
            preset: PresetName::FastTransfer,
            display_name: None,
            link_rate_bps: None,
        }
    }
}

/// Supported mesh interface driver classes.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeshInterfaceKindConfig {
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

impl MeshInterfaceKindConfig {
    /// Returns the stable key.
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
}

/// Routing role for one mesh interface.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum MeshInterfaceRoleConfig {
    /// Local segment only; never relay floods to another local segment.
    Local,
    /// Relay traffic for other mesh endpoints.
    Relay,
    /// Boundary/uplink toward another network segment.
    Uplink,
}

impl MeshInterfaceRoleConfig {
    /// Returns the stable key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Relay => "relay",
            Self::Uplink => "uplink",
        }
    }
}

/// One additional declared mesh interface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MeshInterfaceConfig {
    /// Operator-visible interface name (1-64 printable bytes, unique).
    #[schemars(length(min = 1, max = 64))]
    pub name: String,
    /// Interface driver class.
    pub kind: MeshInterfaceKindConfig,
    /// Scoped routing role.
    pub role: MeshInterfaceRoleConfig,
    /// Whether the interface is enabled.
    pub enabled: bool,
    /// Interface payload MTU in bytes (1-4096).
    #[schemars(range(min = 1, max = 4096))]
    pub mtu: u16,
    /// Optional serial device path for RNode/KISS interfaces.
    #[schemars(length(min = 1, max = 255))]
    pub device: Option<String>,
    /// Optional serial baud rate for RNode/KISS interfaces.
    #[schemars(range(min = 1))]
    pub baud: u32,
}

impl Default for MeshInterfaceConfig {
    fn default() -> Self {
        Self {
            name: String::from("mesh0"),
            kind: MeshInterfaceKindConfig::Udp,
            role: MeshInterfaceRoleConfig::Local,
            enabled: true,
            mtu: 255,
            device: None,
            baud: 115_200,
        }
    }
}

/// Maximum declared additional mesh interfaces.
pub const MAX_CONFIG_MESH_INTERFACES: usize = 16;

/// Network and discovery settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkConfig {
    /// Local listen port (0 = ephemeral).
    pub listen_port: u16,
    /// Maximum connected peers (1-4096).
    #[schemars(range(min = 1, max = 4096))]
    pub max_peers: u32,
    /// Enable DHT discovery (E2+ only).
    pub enable_dht: bool,
    /// DHT bootstrap endpoints (each 1-255 bytes, no control characters).
    #[schemars(inner(length(min = 1, max = 255)))]
    pub dht_bootstrap: Vec<String>,
    /// Allowed routing profiles (non-empty, unique).
    #[schemars(extend("minItems" = 1, "uniqueItems" = true))]
    pub allowed_routing_profiles: Vec<RoutingProfileName>,
    /// Additional mesh interfaces configured alongside the legacy `[radio]` modem.
    #[schemars(length(max = 16))]
    pub interfaces: Vec<MeshInterfaceConfig>,
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            listen_port: 4_433,
            max_peers: 64,
            enable_dht: false,
            dht_bootstrap: Vec::new(),
            allowed_routing_profiles: vec![RoutingProfileName::DirectMultipath],
            interfaces: Vec::new(),
        }
    }
}

/// Cryptography policy settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CryptoConfig {
    /// Minimum suite ID (non-zero; policy bundles may raise but never lower it).
    #[schemars(range(min = 1))]
    pub suite_floor: u16,
    /// Require post-quantum primitives.
    pub require_post_quantum: bool,
    /// Key rotation interval in months (1-120).
    #[schemars(range(min = 1, max = 120))]
    pub rotation_months: u32,
}

impl Default for CryptoConfig {
    fn default() -> Self {
        Self {
            suite_floor: 1,
            require_post_quantum: true,
            rotation_months: 12,
        }
    }
}

/// Routing policy settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RoutingConfig {
    /// Default routing profile.
    pub default_profile: RoutingProfileName,
    /// Permit relay paths.
    pub allow_relay: bool,
    /// Permit garlic mixnet paths (requires `allow_relay = true`).
    pub allow_garlic: bool,
    /// Maximum hop count (1-32).
    #[schemars(range(min = 1, max = 32))]
    pub max_hop_count: u8,
}

impl Default for RoutingConfig {
    fn default() -> Self {
        Self {
            default_profile: RoutingProfileName::DirectMultipath,
            allow_relay: false,
            allow_garlic: false,
            max_hop_count: 4,
        }
    }
}

/// VPN and tunnel settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct VpnConfig {
    /// Enable VPN workload (not available on E0/field-relay).
    pub enabled: bool,
    /// Enable split tunneling (platform capability-dependent).
    pub split_tunnel: bool,
    /// VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters).
    #[schemars(inner(length(min = 1, max = 64)))]
    pub routes: Vec<String>,
    /// DNS mode.
    pub dns_mode: DnsMode,
    /// Enable kill switch (bound to tunnel liveness).
    pub kill_switch: bool,
    /// Preferred mesh endpoint identifier (32 lowercase hex characters) to use
    /// as the VPN exit node. Empty lets the daemon choose.
    pub exit_node: String,
}

impl Default for VpnConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            split_tunnel: false,
            routes: Vec::new(),
            dns_mode: DnsMode::Disabled,
            kill_switch: false,
            exit_node: String::new(),
        }
    }
}

/// Media workload settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MediaConfig {
    /// Enable push-to-talk voice.
    pub ptt_enabled: bool,
    /// Enable one-way live video.
    pub video_enabled: bool,
    /// Maximum video frames per second (1-5).
    #[schemars(range(min = 1, max = 5))]
    pub max_video_fps: u8,
    /// Maximum video bitrate in bits per second (100,000-2,000,000).
    #[schemars(range(min = 100_000, max = 2_000_000))]
    pub max_video_bitrate_bps: u32,
}

impl Default for MediaConfig {
    fn default() -> Self {
        Self {
            ptt_enabled: false,
            video_enabled: false,
            max_video_fps: 2,
            max_video_bitrate_bps: 500_000,
        }
    }
}

/// Plugin runtime settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PluginsConfig {
    /// Enable plugin runtime (not available on E0/field-relay).
    pub enabled: bool,
    /// Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).
    #[schemars(range(min = 1, max = 1_073_741_824))]
    pub max_memory_bytes: u64,
    /// Maximum plugin fuel (non-zero).
    #[schemars(range(min = 1))]
    pub max_fuel: u64,
    /// Maximum plugin disk bytes (non-zero).
    #[schemars(range(min = 1))]
    pub max_disk_bytes: u64,
}

impl Default for PluginsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            max_memory_bytes: 16 * 1024 * 1024,
            max_fuel: 10_000_000,
            max_disk_bytes: 64 * 1024 * 1024,
        }
    }
}

/// Resilience and contact-plan settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ResilienceConfig {
    /// Deep-space/blackout operation mode.
    pub deep_space_mode: bool,
    /// Active contact-plan identifier (1-128 printable bytes, no control characters).
    #[schemars(length(min = 1, max = 128))]
    pub contact_plan_id: Option<String>,
    /// Maximum tolerated RTT in milliseconds (1-600,000).
    #[schemars(range(min = 1, max = 600_000))]
    pub max_rtt_ms: u64,
}

impl Default for ResilienceConfig {
    fn default() -> Self {
        Self {
            deep_space_mode: false,
            contact_plan_id: None,
            max_rtt_ms: 2_000,
        }
    }
}

/// Local DNS stub and forwarding behavior.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DnsConfig {
    /// Enable the local UDP DNS stub/forwarder.
    pub stub_enabled: bool,
    /// Stub listen address (`host:port` or `ip:port`).
    #[schemars(length(min = 3, max = 255))]
    pub stub_listen: String,
    /// Optional upstream UDP DNS resolver (`host:port` or `ip:port`).
    #[schemars(length(min = 3, max = 255))]
    pub upstream: Option<String>,
}

impl Default for DnsConfig {
    fn default() -> Self {
        Self {
            stub_enabled: false,
            stub_listen: String::from("127.0.0.1:5353"),
            upstream: None,
        }
    }
}

/// Bandwidth shaping and storage contribution preferences.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ContributionConfig {
    /// Outbound traffic limit in kilobits per second (`0` means unlimited).
    #[schemars(range(min = 0, max = 10_000_000))]
    pub upload_limit_kbps: u32,
    /// Inbound traffic limit in kilobits per second (`0` means unlimited).
    #[schemars(range(min = 0, max = 10_000_000))]
    pub download_limit_kbps: u32,
    /// Storage offered to store-and-forward and peer storage in MiB (`0` disables contribution).
    #[schemars(range(min = 0, max = 1_048_576))]
    pub storage_limit_mib: u64,
}

/// Telemetry ingest and node-side public submission settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TelemetryConfig {
    /// Start the daemon-owned authenticated public telemetry ingest service.
    pub ingest_enabled: bool,
    /// Ingest bind address (`ip:port` socket address); defaults to loopback.
    #[schemars(length(min = 3, max = 255))]
    pub ingest_listen: String,
    /// Public aggregation window in milliseconds (1 ms to 24 hours).
    #[schemars(range(min = 1, max = 86_400_000))]
    pub ingest_window_ms: u64,
    /// Minimum distinct-node cell threshold (2-10,000).
    #[schemars(range(min = 2, max = 10_000))]
    pub ingest_threshold: u32,
    /// Optional file containing the 64-hex-character ingest admin token.
    #[schemars(length(min = 1, max = 4096))]
    pub ingest_admin_token_file: Option<String>,
    /// Optional HTTP collector endpoint in `host:port` URL form used by the
    /// node-side public telemetry submission client.
    #[schemars(length(min = 8, max = 2048))]
    pub public_submit_url: Option<String>,
}

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            ingest_enabled: false,
            ingest_listen: String::from("127.0.0.1:4319"),
            ingest_window_ms: 3_600_000,
            ingest_threshold: 2,
            ingest_admin_token_file: None,
            public_submit_url: None,
        }
    }
}

/// Radio modem protocol kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RadioKind {
    /// `RNode` firmware serial protocol.
    #[default]
    Rnode,
    /// KISS TNC serial protocol.
    Kiss,
}

impl RadioKind {
    /// Returns the stable configuration key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Rnode => "rnode",
            Self::Kiss => "kiss",
        }
    }
}

/// Regional LoRa radio presets that supply modem parameters when explicit
/// frequency/bandwidth/SF/CR/TX-power values are not set.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub enum RadioRegionPreset {
    /// United States 902-928 `MHz` ISM band.
    #[serde(rename = "us915")]
    Us915,
    /// Europe 863-870 `MHz` SRD band.
    #[serde(rename = "eu868")]
    Eu868,
    /// Australia/New Zealand 915-928 `MHz` band.
    #[serde(rename = "au915")]
    Au915,
    /// Asia-Pacific 923 `MHz` band.
    #[serde(rename = "as923")]
    As923,
    /// India 865-867 `MHz` band.
    #[serde(rename = "in865")]
    In865,
    /// Korea 920-923 `MHz` band.
    #[serde(rename = "kr920")]
    Kr920,
}

impl RadioRegionPreset {
    /// Returns the stable configuration key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Us915 => "us915",
            Self::Eu868 => "eu868",
            Self::Au915 => "au915",
            Self::As923 => "as923",
            Self::In865 => "in865",
            Self::Kr920 => "kr920",
        }
    }

    /// Returns the preset default frequency, bandwidth, spreading factor,
    /// coding rate, and TX power.
    #[must_use]
    pub const fn parameters(self) -> RadioParameters {
        match self {
            Self::Us915 => RadioParameters {
                frequency_hz: 915_000_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
            Self::Eu868 => RadioParameters {
                frequency_hz: 868_100_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
            Self::Au915 => RadioParameters {
                frequency_hz: 915_200_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
            Self::As923 => RadioParameters {
                frequency_hz: 923_200_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
            Self::In865 => RadioParameters {
                frequency_hz: 865_000_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
            Self::Kr920 => RadioParameters {
                frequency_hz: 920_900_000,
                bandwidth_khz: 125,
                spreading_factor: 9,
                coding_rate: 5,
                tx_power_dbm: 14,
            },
        }
    }
}

/// Resolved radio modem parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RadioParameters {
    /// Carrier frequency in Hz.
    pub frequency_hz: u32,
    /// Channel bandwidth in kHz.
    pub bandwidth_khz: u16,
    /// LoRa spreading factor.
    pub spreading_factor: u8,
    /// LoRa coding rate denominator.
    pub coding_rate: u8,
    /// Transmit power in dBm.
    pub tx_power_dbm: i8,
}

/// External LoRa modem (USB serial `RNode` or KISS TNC) settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RadioConfig {
    /// Enable the external radio modem.
    pub enabled: bool,
    /// Modem serial protocol.
    pub kind: RadioKind,
    /// Optional regional preset used for radio parameters not set explicitly.
    pub region_preset: Option<RadioRegionPreset>,
    /// Serial device path or COM port (required when enabled).
    #[schemars(length(min = 1, max = 255))]
    pub device: Option<String>,
    /// Serial baud rate (non-zero).
    #[schemars(range(min = 1))]
    pub baud: u32,
    /// E0 payload MTU in bytes (1-255).
    #[schemars(range(min = 1, max = 255))]
    pub mtu: u16,
    /// Carrier frequency in Hz (required when enabled).
    #[schemars(range(min = 1))]
    pub frequency_hz: Option<u32>,
    /// Channel bandwidth in kHz (required when enabled).
    #[schemars(range(min = 1))]
    pub bandwidth_khz: Option<u16>,
    /// LoRa spreading factor (7-12).
    #[schemars(range(min = 7, max = 12))]
    pub spreading_factor: Option<u8>,
    /// LoRa coding rate denominator (5-8 for 4/5-4/8).
    #[schemars(range(min = 5, max = 8))]
    pub coding_rate: Option<u8>,
    /// Transmit power in dBm (-20 to 30).
    #[schemars(range(min = -20, max = 30))]
    pub tx_power_dbm: Option<i8>,
}

impl Default for RadioConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: RadioKind::Rnode,
            region_preset: None,
            device: None,
            baud: 115_200,
            mtu: 255,
            frequency_hz: None,
            bandwidth_khz: None,
            spreading_factor: None,
            coding_rate: None,
            tx_power_dbm: None,
        }
    }
}

impl RadioConfig {
    /// Resolves explicit modem parameters with fallback to the configured
    /// regional preset. Explicit values always override preset defaults.
    #[must_use]
    pub fn effective_parameters(&self) -> Option<RadioParameters> {
        let preset = self.region_preset.map(RadioRegionPreset::parameters);
        Some(RadioParameters {
            frequency_hz: self
                .frequency_hz
                .or_else(|| preset.map(|params| params.frequency_hz))?,
            bandwidth_khz: self
                .bandwidth_khz
                .or_else(|| preset.map(|params| params.bandwidth_khz))?,
            spreading_factor: self
                .spreading_factor
                .or_else(|| preset.map(|params| params.spreading_factor))?,
            coding_rate: self
                .coding_rate
                .or_else(|| preset.map(|params| params.coding_rate))?,
            tx_power_dbm: self
                .tx_power_dbm
                .or_else(|| preset.map(|params| params.tx_power_dbm))?,
        })
    }
}

/// Automatic live frame transport settings for cross-envelope messaging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MessagingConfig {
    /// Optional UDP bind address (`host:port` or `ip:port`); `null` uses an automatic ephemeral UDP bind.
    #[schemars(length(min = 3, max = 255))]
    pub udp_bind: Option<String>,
    /// UDP peer endpoints (`host:port`) that receive outbound frames.
    #[schemars(inner(length(min = 3, max = 255)))]
    pub udp_peers: Vec<String>,
    /// Expected mesh `EndpointId` (32 hex chars) for each `udp_peers` entry.
    #[schemars(inner(length(min = 32, max = 32)))]
    pub udp_peer_ids: Vec<String>,
    /// Automatically bridge live radio modem frames when `[radio]` is enabled.
    pub bridge_radio: bool,
    /// Transport worker poll interval in milliseconds (1-5,000).
    #[schemars(range(min = 1, max = 5_000))]
    pub poll_interval_ms: u64,
    /// Maximum outbound frames drained per poll pass (1-1,024).
    #[schemars(range(min = 1, max = 1_024))]
    pub max_frames_per_poll: u32,
}

impl Default for MessagingConfig {
    fn default() -> Self {
        Self {
            udp_bind: None,
            udp_peers: Vec::new(),
            udp_peer_ids: Vec::new(),
            bridge_radio: true,
            poll_interval_ms: 20,
            max_frames_per_poll: 256,
        }
    }
}

/// Store-and-forward custody location, quota, and message expiry settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StoreForwardConfig {
    /// Optional store-and-forward storage directory. Relative paths resolve
    /// under `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`.
    #[schemars(length(min = 1, max = 4096))]
    pub location: Option<String>,
    /// Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`).
    #[schemars(range(min = 1, max = 1_099_511_627_776_i64))]
    pub max_bytes: u64,
    /// Maximum queued store-and-forward messages (1-1,000,000).
    #[schemars(range(min = 1, max = 1_000_000))]
    pub max_entries: u32,
    /// Default message expiry in seconds (1 second to 365 days).
    #[schemars(range(min = 1, max = 31_536_000))]
    pub message_expiry_secs: u64,
    /// Maximum stored sneakernet bundles (1-65,535).
    #[schemars(range(min = 1, max = 65_535))]
    pub max_sneakernet_bundles: u32,
    /// Maximum total sneakernet bundle bytes (1 B to 1 `TiB`).
    #[schemars(range(min = 1, max = 1_099_511_627_776_i64))]
    pub max_sneakernet_bytes: u64,
}

impl Default for StoreForwardConfig {
    fn default() -> Self {
        Self {
            location: None,
            max_bytes: 64 * 1024 * 1024,
            max_entries: 4_096,
            message_expiry_secs: 30 * 24 * 60 * 60,
            max_sneakernet_bundles: 64,
            max_sneakernet_bytes: 4 * 1024 * 1024,
        }
    }
}

/// Secret handle references (never key material).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SecretsConfig {
    /// Node key keystore handle.
    pub node_key_handle: Option<SecretRef>,
    /// User identity key keystore handle.
    pub user_identity_handle: Option<SecretRef>,
}

/// Complete declarative configuration document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigDocument {
    /// Schema version (must be `1`).
    #[schemars(extend("const" = 1))]
    pub version: u32,
    /// Node settings.
    pub node: NodeConfig,
    /// Network settings.
    pub network: NetworkConfig,
    /// Crypto settings.
    pub crypto: CryptoConfig,
    /// Routing settings.
    pub routing: RoutingConfig,
    /// VPN settings.
    pub vpn: VpnConfig,
    /// Media settings.
    pub media: MediaConfig,
    /// Plugin settings.
    pub plugins: PluginsConfig,
    /// Resilience settings.
    pub resilience: ResilienceConfig,
    /// External radio modem settings.
    pub radio: RadioConfig,
    /// Store-and-forward location, storage quota, and message expiry settings.
    pub store_forward: StoreForwardConfig,
    /// Automatic live frame transport settings.
    pub messaging: MessagingConfig,
    /// Bandwidth shaping and storage contribution preferences.
    pub contribution: ContributionConfig,
    /// Local DNS stub and forwarding settings.
    pub dns: DnsConfig,
    /// Telemetry ingest and node-side submission settings.
    pub telemetry: TelemetryConfig,
    /// Secret handle references.
    pub secrets: SecretsConfig,
}

impl Default for ConfigDocument {
    fn default() -> Self {
        Self {
            version: CONFIG_SCHEMA_VERSION,
            node: NodeConfig::default(),
            network: NetworkConfig::default(),
            crypto: CryptoConfig::default(),
            routing: RoutingConfig::default(),
            vpn: VpnConfig::default(),
            media: MediaConfig::default(),
            plugins: PluginsConfig::default(),
            resilience: ResilienceConfig::default(),
            radio: RadioConfig::default(),
            store_forward: StoreForwardConfig::default(),
            messaging: MessagingConfig::default(),
            contribution: ContributionConfig::default(),
            dns: DnsConfig::default(),
            telemetry: TelemetryConfig::default(),
            secrets: SecretsConfig::default(),
        }
    }
}

impl ConfigDocument {
    /// Creates a valid default v1 document.
    #[must_use]
    pub fn defaults() -> Self {
        Self::default()
    }

    /// Parses a TOML config document, applying schema migrations and validation.
    ///
    /// # Errors
    ///
    /// Returns syntax, unknown-key, version, migration, or validation errors.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        if text.len() > MAX_CONFIG_BYTES {
            return Err(ConfigError::InvalidConfig(
                "configuration exceeds size limit",
            ));
        }
        let migrated = migrate_toml_str(text)?;
        let document: Self = toml::from_str(&migrated).map_err(|error| {
            let message = error.to_string();
            if message.contains("unknown field") {
                ConfigError::UnknownKey(message)
            } else {
                ConfigError::InvalidToml(message)
            }
        })?;
        document.validate()?;
        Ok(document)
    }

    /// Serializes the document to TOML.
    ///
    /// # Errors
    ///
    /// Returns validation or serialization errors.
    pub fn to_toml(&self) -> Result<String, ConfigError> {
        self.validate()?;
        toml::to_string_pretty(self).map_err(|error| ConfigError::Serialization(error.to_string()))
    }

    /// Returns the generated JSON Schema for form/CLI rendering.
    #[must_use]
    pub fn json_schema() -> schemars::Schema {
        schemars::schema_for!(Self)
    }

    /// Validates schema version, ranges, identifiers, and secret references.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError::InvalidValue`], [`ConfigError::UnsupportedVersion`], or
    /// [`ConfigError::SecretReferenceInvalid`].
    #[allow(
        clippy::too_many_lines,
        reason = "schema validation enumerates every config field bound"
    )]
    pub fn validate(&self) -> Result<(), ConfigError> {
        if self.version != CONFIG_SCHEMA_VERSION {
            return Err(ConfigError::UnsupportedVersion(self.version));
        }
        if let Some(name) = &self.node.display_name
            && (name.is_empty() || name.len() > 64 || name.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "node.display_name must be 1-64 printable bytes".into(),
            ));
        }
        if self.node.link_rate_bps == Some(0) {
            return Err(ConfigError::InvalidValue(
                "node.link_rate_bps must be non-zero".into(),
            ));
        }
        if !(1..=4_096).contains(&self.network.max_peers) {
            return Err(ConfigError::InvalidValue(
                "network.max_peers must be 1-4096".into(),
            ));
        }
        for endpoint in &self.network.dht_bootstrap {
            if endpoint.is_empty() || endpoint.len() > 255 || endpoint.chars().any(char::is_control)
            {
                return Err(ConfigError::InvalidValue(
                    "network.dht_bootstrap endpoint is invalid".into(),
                ));
            }
        }
        if self.network.allowed_routing_profiles.is_empty() {
            return Err(ConfigError::InvalidValue(
                "network.allowed_routing_profiles must not be empty".into(),
            ));
        }
        let mut profiles = BTreeSet::new();
        for profile in &self.network.allowed_routing_profiles {
            if !profiles.insert(profile.key()) {
                return Err(ConfigError::InvalidValue(
                    "network.allowed_routing_profiles contains duplicates".into(),
                ));
            }
        }
        if self.network.interfaces.len() > MAX_CONFIG_MESH_INTERFACES {
            return Err(ConfigError::InvalidValue(
                "network.interfaces exceeds 16 interfaces".into(),
            ));
        }
        let mut interface_names = BTreeSet::new();
        for interface in &self.network.interfaces {
            if interface.name.is_empty()
                || interface.name.len() > 64
                || interface.name.chars().any(char::is_control)
            {
                return Err(ConfigError::InvalidValue(
                    "network.interfaces name must be 1-64 printable bytes".into(),
                ));
            }
            if !interface_names.insert(interface.name.clone()) {
                return Err(ConfigError::InvalidValue(
                    "network.interfaces contains duplicate interface names".into(),
                ));
            }
            if interface.enabled {
                return Err(ConfigError::InvalidValue(
                    "enabled network.interfaces entries are not supported; the legacy [radio] modem is the only attached mesh interface".into(),
                ));
            }
            if interface.mtu == 0 || interface.mtu > 4_096 {
                return Err(ConfigError::InvalidValue(
                    "network.interfaces mtu must be 1-4096".into(),
                ));
            }
            if matches!(
                interface.kind,
                MeshInterfaceKindConfig::Rnode | MeshInterfaceKindConfig::Kiss
            ) {
                if interface.baud == 0 {
                    return Err(ConfigError::InvalidValue(
                        "network.interfaces baud must be non-zero".into(),
                    ));
                }
                if let Some(device) = &interface.device
                    && (device.is_empty()
                        || device.len() > 255
                        || device.chars().any(char::is_control))
                {
                    return Err(ConfigError::InvalidValue(
                        "network.interfaces device must be 1-255 printable bytes".into(),
                    ));
                }
                if interface.enabled && interface.device.is_none() {
                    return Err(ConfigError::InvalidValue(
                        "enabled rnode/kiss network.interfaces entry requires device".into(),
                    ));
                }
            }
        }
        if self.crypto.suite_floor == 0 {
            return Err(ConfigError::InvalidValue(
                "crypto.suite_floor must be non-zero".into(),
            ));
        }
        if !(1..=120).contains(&self.crypto.rotation_months) {
            return Err(ConfigError::InvalidValue(
                "crypto.rotation_months must be 1-120".into(),
            ));
        }
        if !(1..=32).contains(&self.routing.max_hop_count) {
            return Err(ConfigError::InvalidValue(
                "routing.max_hop_count must be 1-32".into(),
            ));
        }
        if self.routing.allow_garlic && !self.routing.allow_relay {
            return Err(ConfigError::InvalidValue(
                "routing.allow_garlic requires allow_relay".into(),
            ));
        }
        for route in &self.vpn.routes {
            if route.is_empty()
                || route.len() > 64
                || route.chars().any(char::is_control)
                || !route.contains('/')
            {
                return Err(ConfigError::InvalidValue(
                    "vpn.routes entries must be CIDR-like prefixes".into(),
                ));
            }
            if vpn_route_is_default(route) {
                return Err(ConfigError::InvalidValue(
                    "vpn.routes must not include a default route".into(),
                ));
            }
        }
        if !self.vpn.exit_node.is_empty()
            && (self.vpn.exit_node.len() != 32
                || !self
                    .vpn
                    .exit_node
                    .bytes()
                    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        {
            return Err(ConfigError::InvalidValue(
                "vpn.exit_node must be a 32-character lowercase hex mesh endpoint or empty".into(),
            ));
        }
        if !(1..=5).contains(&self.media.max_video_fps) {
            return Err(ConfigError::InvalidValue(
                "media.max_video_fps must be 1-5".into(),
            ));
        }
        if !(100_000..=2_000_000).contains(&self.media.max_video_bitrate_bps) {
            return Err(ConfigError::InvalidValue(
                "media.max_video_bitrate_bps must be 100 kbps-2 Mbps".into(),
            ));
        }
        if self.plugins.max_memory_bytes == 0
            || self.plugins.max_memory_bytes > 1024 * 1024 * 1024
            || self.plugins.max_fuel == 0
            || self.plugins.max_disk_bytes == 0
        {
            return Err(ConfigError::InvalidValue(
                "plugins limits must be non-zero and bounded".into(),
            ));
        }
        if let Some(id) = &self.resilience.contact_plan_id
            && (id.is_empty() || id.len() > 128 || id.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "resilience.contact_plan_id is invalid".into(),
            ));
        }
        if !(1..=600_000).contains(&self.resilience.max_rtt_ms) {
            return Err(ConfigError::InvalidValue(
                "resilience.max_rtt_ms must be 1-600000".into(),
            ));
        }
        if let Some(device) = &self.radio.device
            && (device.is_empty() || device.len() > 255 || device.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "radio.device must be 1-255 printable bytes".into(),
            ));
        }
        if self.radio.baud == 0 {
            return Err(ConfigError::InvalidValue(
                "radio.baud must be non-zero".into(),
            ));
        }
        if !(1..=255).contains(&self.radio.mtu) {
            return Err(ConfigError::InvalidValue("radio.mtu must be 1-255".into()));
        }
        if self.radio.frequency_hz == Some(0) || self.radio.bandwidth_khz == Some(0) {
            return Err(ConfigError::InvalidValue(
                "radio frequency and bandwidth must be non-zero".into(),
            ));
        }
        if self
            .radio
            .spreading_factor
            .is_some_and(|sf| !(7..=12).contains(&sf))
            || self
                .radio
                .coding_rate
                .is_some_and(|cr| !(5..=8).contains(&cr))
            || self
                .radio
                .tx_power_dbm
                .is_some_and(|power| !(-20..=30).contains(&power))
        {
            return Err(ConfigError::InvalidValue(
                "radio modem parameters out of range".into(),
            ));
        }
        if self.radio.enabled
            && (self.radio.device.is_none() || self.radio.effective_parameters().is_none())
        {
            return Err(ConfigError::InvalidValue(
                "enabled radio requires device and either explicit frequency/bandwidth/SF/CR/TX power or a region_preset".into(),
            ));
        }
        if self.telemetry.ingest_listen.len() < 3
            || self.telemetry.ingest_listen.len() > 255
            || self.telemetry.ingest_listen.chars().any(char::is_control)
            || self
                .telemetry
                .ingest_listen
                .parse::<core::net::SocketAddr>()
                .is_err()
        {
            return Err(ConfigError::InvalidValue(
                "telemetry.ingest_listen must be an ip:port socket address".into(),
            ));
        }
        if !(1..=86_400_000).contains(&self.telemetry.ingest_window_ms)
            || !(2..=10_000).contains(&self.telemetry.ingest_threshold)
        {
            return Err(ConfigError::InvalidValue(
                "telemetry ingest window/threshold out of range".into(),
            ));
        }
        if let Some(path) = &self.telemetry.ingest_admin_token_file
            && (path.is_empty() || path.len() > 4_096 || path.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "telemetry.ingest_admin_token_file must be 1-4096 printable bytes".into(),
            ));
        }
        if self.telemetry.ingest_enabled && self.telemetry.ingest_admin_token_file.is_none() {
            return Err(ConfigError::InvalidValue(
                "telemetry.ingest_enabled requires telemetry.ingest_admin_token_file".into(),
            ));
        }
        if let Some(url) = &self.telemetry.public_submit_url
            && (url.len() < 8
                || url.len() > 2_048
                || url.chars().any(char::is_control)
                || !url.starts_with("http://"))
        {
            return Err(ConfigError::InvalidValue(
                "telemetry.public_submit_url must be an http:// endpoint".into(),
            ));
        }
        if let Some(bind) = &self.messaging.udp_bind
            && (bind.len() < 3
                || bind.len() > 255
                || bind.chars().any(char::is_control)
                || !bind.contains(':'))
        {
            return Err(ConfigError::InvalidValue(
                "messaging.udp_bind must be a host:port or ip:port address".into(),
            ));
        }
        for peer in &self.messaging.udp_peers {
            if peer.len() < 3
                || peer.len() > 255
                || peer.chars().any(char::is_control)
                || !peer.contains(':')
            {
                return Err(ConfigError::InvalidValue(
                    "messaging.udp_peers entries must be host:port addresses".into(),
                ));
            }
        }
        if self.messaging.udp_peer_ids.len() != self.messaging.udp_peers.len() {
            return Err(ConfigError::InvalidValue(
                "messaging.udp_peer_ids must contain one endpoint id per udp_peers entry".into(),
            ));
        }
        for peer_id in &self.messaging.udp_peer_ids {
            if peer_id.len() != 32 || !peer_id.chars().all(|ch| ch.is_ascii_hexdigit()) {
                return Err(ConfigError::InvalidValue(
                    "messaging.udp_peer_ids entries must be 32 hex-character mesh endpoint ids"
                        .into(),
                ));
            }
        }
        if !(1..=5_000).contains(&self.messaging.poll_interval_ms)
            || !(1..=1_024).contains(&self.messaging.max_frames_per_poll)
        {
            return Err(ConfigError::InvalidValue(
                "messaging poll_interval_ms/max_frames_per_poll out of range".into(),
            ));
        }
        if self.dns.stub_listen.is_empty()
            || self.dns.stub_listen.len() > 255
            || self.dns.stub_listen.chars().any(char::is_control)
        {
            return Err(ConfigError::InvalidValue(
                "dns.stub_listen must be 1-255 printable bytes".into(),
            ));
        }
        if let Some(upstream) = &self.dns.upstream
            && (upstream.is_empty()
                || upstream.len() > 255
                || upstream.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "dns.upstream must be 1-255 printable bytes".into(),
            ));
        }
        if self.contribution.upload_limit_kbps > 10_000_000
            || self.contribution.download_limit_kbps > 10_000_000
            || self.contribution.storage_limit_mib > 1_048_576
        {
            return Err(ConfigError::InvalidValue(
                "contribution limits exceed supported bounds".into(),
            ));
        }
        if let Some(location) = &self.store_forward.location
            && (location.is_empty()
                || location.len() > 4_096
                || location.chars().any(char::is_control))
        {
            return Err(ConfigError::InvalidValue(
                "store_forward.location must be 1-4096 printable bytes".into(),
            ));
        }
        if self.store_forward.max_bytes == 0
            || self.store_forward.max_bytes > 1_099_511_627_776
            || !(1..=1_000_000).contains(&self.store_forward.max_entries)
            || !(1..=31_536_000).contains(&self.store_forward.message_expiry_secs)
            || self.store_forward.max_sneakernet_bundles == 0
            || self.store_forward.max_sneakernet_bundles > 65_535
            || self.store_forward.max_sneakernet_bytes == 0
            || self.store_forward.max_sneakernet_bytes > 1_099_511_627_776
        {
            return Err(ConfigError::InvalidValue(
                "store_forward quotas and message expiry are out of range".into(),
            ));
        }
        if let Some(handle) = &self.secrets.node_key_handle {
            validate_secret_ref(handle)?;
        }
        if let Some(handle) = &self.secrets.user_identity_handle {
            validate_secret_ref(handle)?;
        }
        Ok(())
    }

    /// Resolves the configured intent preset into a Phase 4 `PresetRequest`.
    ///
    /// # Errors
    ///
    /// Returns validation errors from the preset request.
    pub fn resolve_preset_request(&self) -> Result<PresetRequest, ConfigError> {
        self.validate()?;
        let request = PresetRequest::defaults_for(
            self.node.preset.to_intent_preset(),
            self.node.link_rate_bps,
        );
        request.validate()?;
        Ok(request)
    }
}

/// Returns whether a VPN route uses prefix length 0.
fn vpn_route_is_default(route: &str) -> bool {
    let Some((_, prefix)) = route.rsplit_once('/') else {
        return false;
    };
    prefix.parse::<u8>().is_ok_and(|length| length == 0)
}

/// Validates a secret reference is a keystore handle and not raw material.
fn validate_secret_ref(handle: &SecretRef) -> Result<(), ConfigError> {
    let _parsed = SecretRef::parse(handle.as_str())?;
    if handle.as_str().contains("PRIVATE KEY") || handle.as_str().contains('\n') {
        return Err(ConfigError::SecretReferenceInvalid(
            "config must not contain raw key material",
        ));
    }
    Ok(())
}

/// Migrates legacy v0 TOML into the current schema.
///
/// # Errors
///
/// Returns migration, syntax, or version errors.
pub fn migrate_toml_str(text: &str) -> Result<String, ConfigError> {
    let mut value: toml::Value =
        toml::from_str(text).map_err(|error| ConfigError::InvalidToml(error.to_string()))?;
    let table = value
        .as_table_mut()
        .ok_or(ConfigError::MigrationFailed("root must be a TOML table"))?;
    let version = table
        .get("version")
        .and_then(toml::Value::as_integer)
        .unwrap_or(0);
    match version {
        0 => {
            let _previous_version = table.insert("version".into(), toml::Value::Integer(1));
            if let Some(toml::Value::Table(crypto)) = table.get_mut("crypto")
                && let Some(legacy) = crypto.remove("min_suite")
            {
                let _previous_suite = crypto.insert("suite_floor".into(), legacy);
            }
            if let Some(toml::Value::Table(network)) = table.get_mut("network")
                && let Some(legacy) = network.remove("dht")
            {
                let _previous_dht = network.insert("enable_dht".into(), legacy);
            }
        }
        1 => {}
        other => {
            return Err(ConfigError::UnsupportedVersion(
                u32::try_from(other).unwrap_or(u32::MAX),
            ));
        }
    }
    toml::to_string_pretty(&value).map_err(|error| ConfigError::Serialization(error.to_string()))
}
