// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Expansion of intent presets into concrete routing settings, and
//! consistency rules between a preset and the rest of a document.
//!
//! [`ConfigDocument::validate`] stays permissive so that documents written
//! before these rules existed still load. Callers enforce
//! [`check_preset_transition`] when a document changes.

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_envelope::{EnvelopeError, MediaMode, PresetRequest, RoutingProfile};

use crate::error::ConfigError;
use crate::schema::{ConfigDocument, PresetName, RoutingProfileName};

/// Every intent preset, in presentation order.
pub const ALL_PRESETS: [PresetName; 6] = [
    PresetName::FastTransfer,
    PresetName::PrivateBrowse,
    PresetName::Anonymous,
    PresetName::LanMesh,
    PresetName::Field,
    PresetName::DeepSpace,
];

/// Coarse connectivity class a preset belongs to.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkMode {
    /// Internet-connected operation.
    Internet,
    /// Local mesh without public discovery.
    Lan,
    /// Constrained parcel links.
    Constrained,
}

impl NetworkMode {
    /// Returns the stable key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Internet => "internet",
            Self::Lan => "lan",
            Self::Constrained => "constrained",
        }
    }

    /// Parses a stable key.
    #[must_use]
    pub fn from_key(key: &str) -> Option<Self> {
        [Self::Internet, Self::Lan, Self::Constrained]
            .into_iter()
            .find(|mode| mode.key() == key)
    }

    /// Returns the preset chosen when only this mode is requested.
    #[must_use]
    pub const fn default_preset(self) -> PresetName {
        match self {
            Self::Internet => PresetName::FastTransfer,
            Self::Lan => PresetName::LanMesh,
            Self::Constrained => PresetName::Field,
        }
    }
}

/// What selecting a preset means.
#[non_exhaustive]
#[allow(
    clippy::struct_excessive_bools,
    reason = "mirrors independent configuration switches"
)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetSpec {
    /// The preset described.
    pub preset: PresetName,
    /// Stable localization key.
    pub label_key: &'static str,
    /// What the preset protects.
    pub protects: &'static str,
    /// What the preset leaves exposed.
    pub exposes: &'static str,
    /// Default operating envelope name.
    pub envelope: &'static str,
    /// Connectivity class.
    pub network_mode: NetworkMode,
    /// The only routing profile consistent with the preset.
    pub profile: RoutingProfileName,
    /// Relay default applied by expansion.
    pub allow_relay: bool,
    /// Garlic default applied by expansion.
    pub allow_garlic: bool,
    /// DHT discovery default applied by expansion.
    pub enable_dht: bool,
    /// Whether relay and garlic must stay on.
    pub requires_garlic: bool,
    /// Whether DHT discovery is permitted.
    pub dht_supported: bool,
    /// Whether the VPN workload is permitted.
    pub vpn_supported: bool,
    /// Whether push-to-talk is permitted.
    pub ptt_supported: bool,
    /// Whether one-way live video is permitted.
    pub video_supported: bool,
}

/// One way a document disagrees with its preset.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PresetViolation {
    /// Stable machine-readable code.
    pub code: &'static str,
    /// Dotted configuration key at fault.
    pub key: &'static str,
    /// Human-readable explanation.
    pub message: String,
}

impl PresetViolation {
    /// Builds a violation.
    const fn new(code: &'static str, key: &'static str, message: String) -> Self {
        Self { code, key, message }
    }
}

/// Returns the preset named by a stable key.
#[must_use]
pub fn preset_from_key(key: &str) -> Option<PresetName> {
    ALL_PRESETS.into_iter().find(|preset| preset.key() == key)
}

/// Maps an envelope routing profile back to its configuration name.
const fn profile_name(profile: RoutingProfile) -> RoutingProfileName {
    match profile {
        RoutingProfile::CompactSpanningMesh => RoutingProfileName::CompactSpanningMesh,
        RoutingProfile::GarlicMixnet => RoutingProfileName::GarlicMixnet,
        RoutingProfile::ConstrainedParcel => RoutingProfileName::ConstrainedParcel,
        _ => RoutingProfileName::DirectMultipath,
    }
}

/// Extracts the bare reason from an envelope rejection.
fn reason(error: &EnvelopeError) -> String {
    match error {
        EnvelopeError::PresetRejected(text) | EnvelopeError::HardCutoff(text) => {
            String::from(*text)
        }
        other => ToString::to_string(other),
    }
}

/// Checks one media mode against a preset's defaults.
fn media_check(preset: PresetName, mode: MediaMode) -> Result<(), EnvelopeError> {
    let mut request = PresetRequest::defaults_for(preset.to_intent_preset(), None);
    request.media_mode = mode;
    request.validate()
}

/// Checks a link rate against a preset's defaults.
fn rate_check(preset: PresetName, rate: Option<u64>) -> Result<(), EnvelopeError> {
    PresetRequest::defaults_for(preset.to_intent_preset(), rate).validate()
}

/// Describes a preset and the settings it expands to.
#[must_use]
pub fn preset_spec(preset: PresetName) -> PresetSpec {
    let intent = preset.to_intent_preset();
    let profile = profile_name(intent.default_routing_profile());
    let network_mode = match preset {
        PresetName::FastTransfer | PresetName::PrivateBrowse | PresetName::Anonymous => {
            NetworkMode::Internet
        }
        PresetName::LanMesh => NetworkMode::Lan,
        PresetName::Field | PresetName::DeepSpace => NetworkMode::Constrained,
    };
    let internet = network_mode == NetworkMode::Internet;
    let broadband = network_mode != NetworkMode::Constrained;
    let garlic = profile == RoutingProfileName::GarlicMixnet;
    PresetSpec {
        preset,
        label_key: intent.label_key(),
        protects: intent.protects(),
        exposes: intent.exposes(),
        envelope: intent.default_envelope().name(),
        network_mode,
        profile,
        allow_relay: internet,
        allow_garlic: garlic,
        enable_dht: internet,
        requires_garlic: garlic,
        dht_supported: broadband,
        vpn_supported: broadband,
        ptt_supported: media_check(preset, MediaMode::PushToTalk).is_ok(),
        video_supported: media_check(preset, MediaMode::OneWayVideo).is_ok(),
    }
}

/// Lists every disagreement between a document and its preset.
#[must_use]
pub fn preset_violations(document: &ConfigDocument) -> Vec<PresetViolation> {
    let preset = document.node.preset;
    let name = preset.key();
    let spec = preset_spec(preset);
    let expected = spec.profile.key();
    let mut out = Vec::new();
    let profile = document.routing.default_profile;
    if profile != spec.profile {
        out.push(PresetViolation::new(
            "profile_mismatch",
            "routing.default_profile",
            format!(
                "preset {name} requires routing profile {expected}, not {}",
                profile.key()
            ),
        ));
    }
    let allowed = &document.network.allowed_routing_profiles;
    if !allowed.contains(&profile) {
        out.push(PresetViolation::new(
            "profile_not_allowed",
            "network.allowed_routing_profiles",
            format!(
                "routing profile {} is missing from network.allowed_routing_profiles",
                profile.key()
            ),
        ));
    }
    if let Some(extra) = allowed.iter().find(|entry| **entry != spec.profile) {
        out.push(PresetViolation::new(
            "profile_incompatible",
            "network.allowed_routing_profiles",
            format!(
                "preset {name} does not permit routing profile {}",
                extra.key()
            ),
        ));
    }
    if spec.requires_garlic && !(document.routing.allow_garlic && document.routing.allow_relay) {
        out.push(PresetViolation::new(
            "garlic_required",
            "routing.allow_garlic",
            format!("preset {name} requires routing.allow_relay and routing.allow_garlic"),
        ));
    }
    if let Err(error) = rate_check(preset, document.node.link_rate_bps) {
        out.push(PresetViolation::new(
            "link_rate_unsupported",
            "node.link_rate_bps",
            reason(&error),
        ));
    }
    if document.network.enable_dht && !spec.dht_supported {
        out.push(PresetViolation::new(
            "dht_unsupported",
            "network.enable_dht",
            format!("DHT discovery is not available under preset {name}"),
        ));
    }
    if document.vpn.enabled && !spec.vpn_supported {
        out.push(PresetViolation::new(
            "vpn_unsupported",
            "vpn.enabled",
            format!("VPN is not available under preset {name}"),
        ));
    }
    for (enabled, mode, code, key) in [
        (
            document.media.ptt_enabled,
            MediaMode::PushToTalk,
            "ptt_unsupported",
            "media.ptt_enabled",
        ),
        (
            document.media.video_enabled,
            MediaMode::OneWayVideo,
            "video_unsupported",
            "media.video_enabled",
        ),
    ] {
        if enabled && let Err(error) = media_check(preset, mode) {
            out.push(PresetViolation::new(code, key, reason(&error)));
        }
    }
    out
}

/// Returns the violations that changing `current` into `next` introduces.
///
/// Violations already present under the same preset are tolerated, so an
/// older document can still take unrelated edits.
#[must_use]
pub fn introduced_violations(
    current: &ConfigDocument,
    next: &ConfigDocument,
) -> Vec<PresetViolation> {
    let mut found = preset_violations(next);
    if current.node.preset == next.node.preset && !found.is_empty() {
        let before = preset_violations(current);
        found.retain(|violation| !before.iter().any(|old| old.code == violation.code));
    }
    found
}

/// Rejects a change that introduces a preset inconsistency.
///
/// # Errors
///
/// Returns [`ConfigError::InvalidValue`] naming the first new violation.
pub fn check_preset_transition(
    current: &ConfigDocument,
    next: &ConfigDocument,
) -> Result<(), ConfigError> {
    introduced_violations(current, next)
        .into_iter()
        .next()
        .map_or(Ok(()), |violation| {
            Err(ConfigError::InvalidValue(format!(
                "{}: {}",
                violation.key, violation.message
            )))
        })
}

/// Selects `preset` and rewrites the settings it governs.
///
/// Unrelated settings are kept. Settings the preset cannot honor are turned
/// off or cleared, and each such adjustment is returned.
pub fn expand_preset(document: &mut ConfigDocument, preset: PresetName) -> Vec<PresetViolation> {
    let spec = preset_spec(preset);
    document.node.preset = preset;
    document.routing.default_profile = spec.profile;
    document.network.allowed_routing_profiles = vec![spec.profile];
    document.routing.allow_relay = spec.allow_relay;
    document.routing.allow_garlic = spec.allow_garlic;
    document.network.enable_dht = spec.enable_dht;
    repair_preset(document)
}

/// Brings the governed settings in line with the document's preset while
/// keeping compatible choices. Returns each adjustment made.
pub fn repair_preset(document: &mut ConfigDocument) -> Vec<PresetViolation> {
    let spec = preset_spec(document.node.preset);
    let adjusted = preset_violations(document);
    document.routing.default_profile = spec.profile;
    document.network.allowed_routing_profiles = vec![spec.profile];
    if spec.requires_garlic {
        document.routing.allow_relay = true;
        document.routing.allow_garlic = true;
    }
    if rate_check(spec.preset, document.node.link_rate_bps).is_err() {
        document.node.link_rate_bps = None;
    }
    document.network.enable_dht &= spec.dht_supported;
    document.vpn.enabled &= spec.vpn_supported;
    document.media.ptt_enabled &= spec.ptt_supported;
    document.media.video_enabled &= spec.video_supported;
    adjusted
}
