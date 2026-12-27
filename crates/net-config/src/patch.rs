// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Partial configuration patches used for user and session layers.

use alloc::string::String;
use alloc::vec::Vec;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::error::ConfigError;
use crate::schema::{
    ConfigDocument, DnsMode, MeshInterfaceConfig, NodeRoleName, PresetName, RadioKind,
    RadioRegionPreset, RoutingProfileName, SecretRef,
};

/// Node patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NodePatch {
    /// Node role.
    pub role: Option<NodeRoleName>,
    /// Intent preset.
    pub preset: Option<PresetName>,
    /// Display name.
    pub display_name: Option<String>,
    /// Link rate.
    pub link_rate_bps: Option<u64>,
}

/// Network patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct NetworkPatch {
    /// Listen port.
    pub listen_port: Option<u16>,
    /// Maximum peers.
    pub max_peers: Option<u32>,
    /// DHT enable.
    pub enable_dht: Option<bool>,
    /// DHT bootstrap endpoints.
    pub dht_bootstrap: Option<Vec<String>>,
    /// Allowed routing profiles.
    pub allowed_routing_profiles: Option<Vec<RoutingProfileName>>,
    /// Additional mesh interfaces.
    pub interfaces: Option<Vec<MeshInterfaceConfig>>,
}

/// Crypto patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct CryptoPatch {
    /// Suite floor.
    pub suite_floor: Option<u16>,
    /// Require post-quantum.
    pub require_post_quantum: Option<bool>,
    /// Rotation months.
    pub rotation_months: Option<u32>,
}

/// Routing patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RoutingPatch {
    /// Default profile.
    pub default_profile: Option<RoutingProfileName>,
    /// Allow relay.
    pub allow_relay: Option<bool>,
    /// Allow garlic.
    pub allow_garlic: Option<bool>,
    /// Maximum hops.
    pub max_hop_count: Option<u8>,
}

/// VPN patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct VpnPatch {
    /// Enable VPN.
    pub enabled: Option<bool>,
    /// Enable split tunnel.
    pub split_tunnel: Option<bool>,
    /// Routes.
    pub routes: Option<Vec<String>>,
    /// DNS mode.
    pub dns_mode: Option<DnsMode>,
    /// Kill switch.
    pub kill_switch: Option<bool>,
    /// Preferred exit-node mesh endpoint id.
    pub exit_node: Option<String>,
}

/// Media patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MediaPatch {
    /// PTT enable.
    pub ptt_enabled: Option<bool>,
    /// Video enable.
    pub video_enabled: Option<bool>,
    /// Max FPS.
    pub max_video_fps: Option<u8>,
    /// Max bitrate.
    pub max_video_bitrate_bps: Option<u32>,
}

/// Plugins patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct PluginsPatch {
    /// Enable plugins.
    pub enabled: Option<bool>,
    /// Memory limit.
    pub max_memory_bytes: Option<u64>,
    /// Fuel limit.
    pub max_fuel: Option<u64>,
    /// Disk limit.
    pub max_disk_bytes: Option<u64>,
}

/// Resilience patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ResiliencePatch {
    /// Deep-space mode.
    pub deep_space_mode: Option<bool>,
    /// Contact plan id.
    pub contact_plan_id: Option<String>,
    /// Max RTT.
    pub max_rtt_ms: Option<u64>,
}

/// Radio patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RadioPatch {
    /// Enable radio modem.
    pub enabled: Option<bool>,
    /// Modem serial protocol.
    pub kind: Option<RadioKind>,
    /// Regional radio parameter preset.
    pub region_preset: Option<RadioRegionPreset>,
    /// Serial device path or COM port.
    pub device: Option<String>,
    /// Serial baud rate.
    pub baud: Option<u32>,
    /// E0 payload MTU.
    pub mtu: Option<u16>,
    /// Carrier frequency in Hz.
    pub frequency_hz: Option<u32>,
    /// Channel bandwidth in kHz.
    pub bandwidth_khz: Option<u16>,
    /// LoRa spreading factor.
    pub spreading_factor: Option<u8>,
    /// LoRa coding rate denominator.
    pub coding_rate: Option<u8>,
    /// Transmit power in dBm.
    pub tx_power_dbm: Option<i8>,
}

/// Messaging transport patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct MessagingPatch {
    /// UDP bind address.
    pub udp_bind: Option<String>,
    /// UDP peer endpoints.
    pub udp_peers: Option<Vec<String>>,
    /// Expected mesh endpoint ids for UDP peers.
    pub udp_peer_ids: Option<Vec<String>>,
    /// Bridge radio frames automatically.
    pub bridge_radio: Option<bool>,
    /// Poll interval milliseconds.
    pub poll_interval_ms: Option<u64>,
    /// Max frames per poll.
    pub max_frames_per_poll: Option<u32>,
}

/// Local DNS stub patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct DnsPatch {
    /// Enable local DNS stub.
    pub stub_enabled: Option<bool>,
    /// Stub listen address.
    pub stub_listen: Option<String>,
    /// Optional upstream UDP resolver.
    pub upstream: Option<String>,
}

/// Bandwidth shaping and storage contribution patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ContributionPatch {
    /// Outbound traffic limit in kilobits per second (`0` unlimited).
    pub upload_limit_kbps: Option<u32>,
    /// Inbound traffic limit in kilobits per second (`0` unlimited).
    pub download_limit_kbps: Option<u32>,
    /// Storage offered to store-and-forward and peer storage in MiB.
    pub storage_limit_mib: Option<u64>,
}

/// Telemetry ingest and public submission patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct TelemetryPatch {
    /// Enable daemon-owned ingest.
    pub ingest_enabled: Option<bool>,
    /// Ingest bind address.
    pub ingest_listen: Option<String>,
    /// Aggregation window milliseconds.
    pub ingest_window_ms: Option<u64>,
    /// Cell threshold.
    pub ingest_threshold: Option<u32>,
    /// Admin token file path.
    pub ingest_admin_token_file: Option<String>,
    /// Node-side public submission URL.
    pub public_submit_url: Option<String>,
}

/// Store-and-forward patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct StoreForwardPatch {
    /// Storage directory for custody data.
    pub location: Option<String>,
    /// Maximum custody bytes.
    pub max_bytes: Option<u64>,
    /// Maximum queued messages.
    pub max_entries: Option<u32>,
    /// Default message expiry in seconds.
    pub message_expiry_secs: Option<u64>,
    /// Maximum stored sneakernet bundles.
    pub max_sneakernet_bundles: Option<u32>,
    /// Maximum total sneakernet bundle bytes.
    pub max_sneakernet_bytes: Option<u64>,
}

/// Secrets patch.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct SecretsPatch {
    /// Node key handle.
    pub node_key_handle: Option<SecretRef>,
    /// User identity handle.
    pub user_identity_handle: Option<SecretRef>,
}

/// Partial configuration patch with unknown-key rejection.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct ConfigPatch {
    /// Schema version.
    pub version: Option<u32>,
    /// Node patch.
    pub node: Option<NodePatch>,
    /// Network patch.
    pub network: Option<NetworkPatch>,
    /// Crypto patch.
    pub crypto: Option<CryptoPatch>,
    /// Routing patch.
    pub routing: Option<RoutingPatch>,
    /// VPN patch.
    pub vpn: Option<VpnPatch>,
    /// Media patch.
    pub media: Option<MediaPatch>,
    /// Plugins patch.
    pub plugins: Option<PluginsPatch>,
    /// Resilience patch.
    pub resilience: Option<ResiliencePatch>,
    /// Radio patch.
    pub radio: Option<RadioPatch>,
    /// Store-and-forward patch.
    pub store_forward: Option<StoreForwardPatch>,
    /// Messaging transport patch.
    pub messaging: Option<MessagingPatch>,
    /// Contribution bandwidth/storage patch.
    pub contribution: Option<ContributionPatch>,
    /// DNS stub/forwarder patch.
    pub dns: Option<DnsPatch>,
    /// Telemetry ingest/submission patch.
    pub telemetry: Option<TelemetryPatch>,
    /// Secrets patch.
    pub secrets: Option<SecretsPatch>,
}

impl ConfigPatch {
    /// Parses a TOML patch strictly (unknown keys rejected).
    ///
    /// # Errors
    ///
    /// Returns TOML syntax or unknown-key errors.
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        toml::from_str(text).map_err(|error| {
            let message = error.to_string();
            if message.contains("unknown field") {
                ConfigError::UnknownKey(message)
            } else {
                ConfigError::InvalidToml(message)
            }
        })
    }

    /// Applies this patch to a document and returns the touched key paths.
    ///
    /// # Errors
    ///
    /// Returns version errors when the patch carries an unsupported version.
    #[allow(
        clippy::too_many_lines,
        reason = "patch application enumerates every typed field for explicit provenance"
    )]
    pub fn apply_to(&self, document: &mut ConfigDocument) -> Result<Vec<String>, ConfigError> {
        let mut touched = Vec::new();
        if let Some(version) = self.version {
            document.version = version;
            touched.push(String::from("version"));
        }
        if let Some(node) = &self.node {
            if let Some(role) = node.role {
                document.node.role = role;
                touched.push(String::from("node.role"));
            }
            if let Some(preset) = node.preset {
                document.node.preset = preset;
                touched.push(String::from("node.preset"));
            }
            if let Some(display_name) = &node.display_name {
                document.node.display_name = Some(display_name.clone());
                touched.push(String::from("node.display_name"));
            }
            if let Some(link_rate) = node.link_rate_bps {
                document.node.link_rate_bps = Some(link_rate);
                touched.push(String::from("node.link_rate_bps"));
            }
        }
        if let Some(network) = &self.network {
            if let Some(listen_port) = network.listen_port {
                document.network.listen_port = listen_port;
                touched.push(String::from("network.listen_port"));
            }
            if let Some(max_peers) = network.max_peers {
                document.network.max_peers = max_peers;
                touched.push(String::from("network.max_peers"));
            }
            if let Some(enable_dht) = network.enable_dht {
                document.network.enable_dht = enable_dht;
                touched.push(String::from("network.enable_dht"));
            }
            if let Some(bootstrap) = &network.dht_bootstrap {
                document.network.dht_bootstrap.clone_from(bootstrap);
                touched.push(String::from("network.dht_bootstrap"));
            }
            if let Some(profiles) = &network.allowed_routing_profiles {
                document
                    .network
                    .allowed_routing_profiles
                    .clone_from(profiles);
                touched.push(String::from("network.allowed_routing_profiles"));
            }
            if let Some(interfaces) = &network.interfaces {
                document.network.interfaces.clone_from(interfaces);
                touched.push(String::from("network.interfaces"));
            }
        }
        if let Some(crypto) = &self.crypto {
            if let Some(suite_floor) = crypto.suite_floor {
                document.crypto.suite_floor = suite_floor;
                touched.push(String::from("crypto.suite_floor"));
            }
            if let Some(require_pq) = crypto.require_post_quantum {
                document.crypto.require_post_quantum = require_pq;
                touched.push(String::from("crypto.require_post_quantum"));
            }
            if let Some(rotation) = crypto.rotation_months {
                document.crypto.rotation_months = rotation;
                touched.push(String::from("crypto.rotation_months"));
            }
        }
        if let Some(routing) = &self.routing {
            if let Some(profile) = routing.default_profile {
                document.routing.default_profile = profile;
                touched.push(String::from("routing.default_profile"));
            }
            if let Some(allow_relay) = routing.allow_relay {
                document.routing.allow_relay = allow_relay;
                touched.push(String::from("routing.allow_relay"));
            }
            if let Some(allow_garlic) = routing.allow_garlic {
                document.routing.allow_garlic = allow_garlic;
                touched.push(String::from("routing.allow_garlic"));
            }
            if let Some(max_hop) = routing.max_hop_count {
                document.routing.max_hop_count = max_hop;
                touched.push(String::from("routing.max_hop_count"));
            }
        }
        if let Some(vpn) = &self.vpn {
            if let Some(enabled) = vpn.enabled {
                document.vpn.enabled = enabled;
                touched.push(String::from("vpn.enabled"));
            }
            if let Some(split) = vpn.split_tunnel {
                document.vpn.split_tunnel = split;
                touched.push(String::from("vpn.split_tunnel"));
            }
            if let Some(routes) = &vpn.routes {
                document.vpn.routes.clone_from(routes);
                touched.push(String::from("vpn.routes"));
            }
            if let Some(dns_mode) = vpn.dns_mode {
                document.vpn.dns_mode = dns_mode;
                touched.push(String::from("vpn.dns_mode"));
            }
            if let Some(kill_switch) = vpn.kill_switch {
                document.vpn.kill_switch = kill_switch;
                touched.push(String::from("vpn.kill_switch"));
            }
            if let Some(exit_node) = &vpn.exit_node {
                document.vpn.exit_node = exit_node.trim().to_ascii_lowercase();
                touched.push(String::from("vpn.exit_node"));
            }
        }
        if let Some(media) = &self.media {
            if let Some(ptt) = media.ptt_enabled {
                document.media.ptt_enabled = ptt;
                touched.push(String::from("media.ptt_enabled"));
            }
            if let Some(video) = media.video_enabled {
                document.media.video_enabled = video;
                touched.push(String::from("media.video_enabled"));
            }
            if let Some(fps) = media.max_video_fps {
                document.media.max_video_fps = fps;
                touched.push(String::from("media.max_video_fps"));
            }
            if let Some(bitrate) = media.max_video_bitrate_bps {
                document.media.max_video_bitrate_bps = bitrate;
                touched.push(String::from("media.max_video_bitrate_bps"));
            }
        }
        if let Some(plugins) = &self.plugins {
            if let Some(enabled) = plugins.enabled {
                document.plugins.enabled = enabled;
                touched.push(String::from("plugins.enabled"));
            }
            if let Some(memory) = plugins.max_memory_bytes {
                document.plugins.max_memory_bytes = memory;
                touched.push(String::from("plugins.max_memory_bytes"));
            }
            if let Some(fuel) = plugins.max_fuel {
                document.plugins.max_fuel = fuel;
                touched.push(String::from("plugins.max_fuel"));
            }
            if let Some(disk) = plugins.max_disk_bytes {
                document.plugins.max_disk_bytes = disk;
                touched.push(String::from("plugins.max_disk_bytes"));
            }
        }
        if let Some(resilience) = &self.resilience {
            if let Some(deep_space) = resilience.deep_space_mode {
                document.resilience.deep_space_mode = deep_space;
                touched.push(String::from("resilience.deep_space_mode"));
            }
            if let Some(plan) = &resilience.contact_plan_id {
                document.resilience.contact_plan_id = Some(plan.clone());
                touched.push(String::from("resilience.contact_plan_id"));
            }
            if let Some(rtt) = resilience.max_rtt_ms {
                document.resilience.max_rtt_ms = rtt;
                touched.push(String::from("resilience.max_rtt_ms"));
            }
        }
        if let Some(radio) = &self.radio {
            if let Some(enabled) = radio.enabled {
                document.radio.enabled = enabled;
                touched.push(String::from("radio.enabled"));
            }
            if let Some(kind) = radio.kind {
                document.radio.kind = kind;
                touched.push(String::from("radio.kind"));
            }
            if let Some(preset) = radio.region_preset {
                document.radio.region_preset = Some(preset);
                touched.push(String::from("radio.region_preset"));
            }
            if let Some(device) = &radio.device {
                document.radio.device = Some(device.clone());
                touched.push(String::from("radio.device"));
            }
            if let Some(baud) = radio.baud {
                document.radio.baud = baud;
                touched.push(String::from("radio.baud"));
            }
            if let Some(mtu) = radio.mtu {
                document.radio.mtu = mtu;
                touched.push(String::from("radio.mtu"));
            }
            if let Some(frequency) = radio.frequency_hz {
                document.radio.frequency_hz = Some(frequency);
                touched.push(String::from("radio.frequency_hz"));
            }
            if let Some(bandwidth) = radio.bandwidth_khz {
                document.radio.bandwidth_khz = Some(bandwidth);
                touched.push(String::from("radio.bandwidth_khz"));
            }
            if let Some(sf) = radio.spreading_factor {
                document.radio.spreading_factor = Some(sf);
                touched.push(String::from("radio.spreading_factor"));
            }
            if let Some(cr) = radio.coding_rate {
                document.radio.coding_rate = Some(cr);
                touched.push(String::from("radio.coding_rate"));
            }
            if let Some(power) = radio.tx_power_dbm {
                document.radio.tx_power_dbm = Some(power);
                touched.push(String::from("radio.tx_power_dbm"));
            }
        }
        if let Some(store_forward) = &self.store_forward {
            if let Some(location) = &store_forward.location {
                document.store_forward.location = Some(location.clone());
                touched.push(String::from("store_forward.location"));
            }
            if let Some(max_bytes) = store_forward.max_bytes {
                document.store_forward.max_bytes = max_bytes;
                touched.push(String::from("store_forward.max_bytes"));
            }
            if let Some(max_entries) = store_forward.max_entries {
                document.store_forward.max_entries = max_entries;
                touched.push(String::from("store_forward.max_entries"));
            }
            if let Some(expiry) = store_forward.message_expiry_secs {
                document.store_forward.message_expiry_secs = expiry;
                touched.push(String::from("store_forward.message_expiry_secs"));
            }
            if let Some(bundles) = store_forward.max_sneakernet_bundles {
                document.store_forward.max_sneakernet_bundles = bundles;
                touched.push(String::from("store_forward.max_sneakernet_bundles"));
            }
            if let Some(bytes) = store_forward.max_sneakernet_bytes {
                document.store_forward.max_sneakernet_bytes = bytes;
                touched.push(String::from("store_forward.max_sneakernet_bytes"));
            }
        }
        if let Some(messaging) = &self.messaging {
            if let Some(bind) = &messaging.udp_bind {
                document.messaging.udp_bind = Some(bind.clone());
                touched.push(String::from("messaging.udp_bind"));
            }
            if let Some(peers) = &messaging.udp_peers {
                document.messaging.udp_peers.clone_from(peers);
                touched.push(String::from("messaging.udp_peers"));
            }
            if let Some(peer_ids) = &messaging.udp_peer_ids {
                document.messaging.udp_peer_ids.clone_from(peer_ids);
                touched.push(String::from("messaging.udp_peer_ids"));
            }
            if let Some(bridge_radio) = messaging.bridge_radio {
                document.messaging.bridge_radio = bridge_radio;
                touched.push(String::from("messaging.bridge_radio"));
            }
            if let Some(interval) = messaging.poll_interval_ms {
                document.messaging.poll_interval_ms = interval;
                touched.push(String::from("messaging.poll_interval_ms"));
            }
            if let Some(max_frames) = messaging.max_frames_per_poll {
                document.messaging.max_frames_per_poll = max_frames;
                touched.push(String::from("messaging.max_frames_per_poll"));
            }
        }
        if let Some(dns) = &self.dns {
            if let Some(enabled) = dns.stub_enabled {
                document.dns.stub_enabled = enabled;
                touched.push(String::from("dns.stub_enabled"));
            }
            if let Some(listen) = &dns.stub_listen {
                document.dns.stub_listen.clone_from(listen);
                touched.push(String::from("dns.stub_listen"));
            }
            if let Some(upstream) = &dns.upstream {
                document.dns.upstream = Some(upstream.clone());
                touched.push(String::from("dns.upstream"));
            }
        }
        if let Some(contribution) = &self.contribution {
            if let Some(limit) = contribution.upload_limit_kbps {
                document.contribution.upload_limit_kbps = limit;
                touched.push(String::from("contribution.upload_limit_kbps"));
            }
            if let Some(limit) = contribution.download_limit_kbps {
                document.contribution.download_limit_kbps = limit;
                touched.push(String::from("contribution.download_limit_kbps"));
            }
            if let Some(limit) = contribution.storage_limit_mib {
                document.contribution.storage_limit_mib = limit;
                touched.push(String::from("contribution.storage_limit_mib"));
            }
        }
        if let Some(telemetry) = &self.telemetry {
            if let Some(enabled) = telemetry.ingest_enabled {
                document.telemetry.ingest_enabled = enabled;
                touched.push(String::from("telemetry.ingest_enabled"));
            }
            if let Some(listen) = &telemetry.ingest_listen {
                document.telemetry.ingest_listen.clone_from(listen);
                touched.push(String::from("telemetry.ingest_listen"));
            }
            if let Some(window) = telemetry.ingest_window_ms {
                document.telemetry.ingest_window_ms = window;
                touched.push(String::from("telemetry.ingest_window_ms"));
            }
            if let Some(threshold) = telemetry.ingest_threshold {
                document.telemetry.ingest_threshold = threshold;
                touched.push(String::from("telemetry.ingest_threshold"));
            }
            if let Some(path) = &telemetry.ingest_admin_token_file {
                document.telemetry.ingest_admin_token_file = Some(path.clone());
                touched.push(String::from("telemetry.ingest_admin_token_file"));
            }
            if let Some(url) = &telemetry.public_submit_url {
                document.telemetry.public_submit_url = Some(url.clone());
                touched.push(String::from("telemetry.public_submit_url"));
            }
        }
        if let Some(secrets) = &self.secrets {
            if let Some(handle) = &secrets.node_key_handle {
                document.secrets.node_key_handle = Some(handle.clone());
                touched.push(String::from("secrets.node_key_handle"));
            }
            if let Some(handle) = &secrets.user_identity_handle {
                document.secrets.user_identity_handle = Some(handle.clone());
                touched.push(String::from("secrets.user_identity_handle"));
            }
        }
        Ok(touched)
    }
}
