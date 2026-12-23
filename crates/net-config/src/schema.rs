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
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            listen_port: 4_433,
            max_peers: 64,
            enable_dht: false,
            dht_bootstrap: Vec::new(),
            allowed_routing_profiles: vec![RoutingProfileName::DirectMultipath],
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
}

impl Default for VpnConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            split_tunnel: false,
            routes: Vec::new(),
            dns_mode: DnsMode::Disabled,
            kill_switch: false,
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

/// External LoRa modem (USB serial `RNode` or KISS TNC) settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RadioConfig {
    /// Enable the external radio modem.
    pub enabled: bool,
    /// Modem serial protocol.
    pub kind: RadioKind,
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

/// Automatic live frame transport settings for cross-envelope messaging.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MessagingConfig {
    /// Optional UDP bind address (`host:port` or `ip:port`); `null` disables UDP transport.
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
            && (self.radio.device.is_none()
                || self.radio.frequency_hz.is_none()
                || self.radio.bandwidth_khz.is_none()
                || self.radio.spreading_factor.is_none()
                || self.radio.coding_rate.is_none()
                || self.radio.tx_power_dbm.is_none())
        {
            return Err(ConfigError::InvalidValue(
                "enabled radio requires device, frequency, bandwidth, SF, CR, and TX power".into(),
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
