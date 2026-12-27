// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Intent presets with explicit protection/exposure statements and rejection rules.

use crate::envelope::Envelope;
use crate::error::EnvelopeError;

/// Routing profiles from the architecture.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutingProfile {
    /// Profile A: direct/QNT multipath.
    DirectMultipath,
    /// Profile B: compact spanning mesh.
    CompactSpanningMesh,
    /// Profile C: garlic/onion mixnet.
    GarlicMixnet,
    /// Profile D: constrained parcel.
    ConstrainedParcel,
}

/// Media mode requested under a preset.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaMode {
    /// No media workload.
    None,
    /// Push-to-talk half-duplex voice.
    PushToTalk,
    /// One-way live video.
    OneWayVideo,
    /// Asynchronous voice/video notes over parcels.
    AsyncNotes,
    /// Conversational full-duplex media.
    FullDuplex,
}

/// User-facing intent preset.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntentPreset {
    /// Fast transfer.
    FastTransfer,
    /// Private browse.
    PrivateBrowse,
    /// Anonymous.
    Anonymous,
    /// LAN mesh.
    LanMesh,
    /// Field (E0 parcel/reduced role).
    Field,
    /// Deep space (contact plans, async media).
    DeepSpace,
}

impl IntentPreset {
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

    /// Returns the localizable label key.
    #[must_use]
    pub const fn label_key(self) -> &'static str {
        match self {
            Self::FastTransfer => "preset.fastTransfer",
            Self::PrivateBrowse => "preset.privateBrowse",
            Self::Anonymous => "preset.anonymous",
            Self::LanMesh => "preset.lanMesh",
            Self::Field => "preset.field",
            Self::DeepSpace => "preset.deepSpace",
        }
    }

    /// Returns what this preset protects.
    #[must_use]
    pub const fn protects(self) -> &'static str {
        match self {
            Self::FastTransfer => {
                "End-to-end post-quantum encryption over direct multipath QUIC streams."
            }
            Self::PrivateBrowse => {
                "End-to-end post-quantum encryption with local site/DNS resolution and no public DNS leak."
            }
            Self::Anonymous => {
                "Peer endpoints are shielded by garlic tunnels; traffic analysis resistance is bounded and cover traffic is not claimed."
            }
            Self::LanMesh => {
                "End-to-end encryption over a local peer mesh without relying on a central relay."
            }
            Self::Field => {
                "Store-and-forward parcels on E0 with airtime/duty-cycle accounting and no on-air asymmetric cryptography."
            }
            Self::DeepSpace => {
                "Custody-based delay-tolerant delivery under contact plans with leases and offline revocation epochs."
            }
        }
    }

    /// Returns what this preset exposes.
    #[must_use]
    pub const fn exposes(self) -> &'static str {
        match self {
            Self::FastTransfer => {
                "Peer IP addresses and transfer volume/timing are visible to direct peers."
            }
            Self::PrivateBrowse => "Direct peers observe IP addresses and browsing timing.",
            Self::Anonymous => {
                "Global passive adversaries can still correlate timing/volume; guard and floodfill attacks are residual risks."
            }
            Self::LanMesh => "Transit peers observe volume and timing, not content.",
            Self::Field => {
                "Every neighbour within radio range observes transmission timing, size, and frequency; jamming is unmitigated."
            }
            Self::DeepSpace => {
                "Contact schedules, link latency, and relay custody metadata are observable; real-time interaction is unavailable."
            }
        }
    }

    /// Returns the default envelope for this preset.
    #[must_use]
    pub const fn default_envelope(self) -> Envelope {
        match self {
            Self::FastTransfer => Envelope::E3,
            Self::PrivateBrowse | Self::Anonymous | Self::LanMesh => Envelope::E2,
            Self::Field | Self::DeepSpace => Envelope::E0,
        }
    }

    /// Returns the default routing profile for this preset.
    #[must_use]
    pub const fn default_routing_profile(self) -> RoutingProfile {
        match self {
            Self::FastTransfer | Self::PrivateBrowse => RoutingProfile::DirectMultipath,
            Self::Anonymous => RoutingProfile::GarlicMixnet,
            Self::LanMesh => RoutingProfile::CompactSpanningMesh,
            Self::Field | Self::DeepSpace => RoutingProfile::ConstrainedParcel,
        }
    }

    /// Returns the default media mode for this preset.
    #[must_use]
    pub const fn default_media_mode(self) -> MediaMode {
        match self {
            Self::DeepSpace => MediaMode::AsyncNotes,
            _ => MediaMode::None,
        }
    }
}

/// Requested combination of preset, envelope, routing profile, media, and rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresetRequest {
    /// Selected intent preset.
    pub preset: IntentPreset,
    /// Requested envelope.
    pub envelope: Envelope,
    /// Requested routing profile.
    pub routing_profile: RoutingProfile,
    /// Requested media mode.
    pub media_mode: MediaMode,
    /// Measured link rate if known.
    pub link_rate_bps: Option<u64>,
}

impl PresetRequest {
    /// Creates a request with default envelope/profile/media for the preset.
    #[must_use]
    pub const fn defaults_for(preset: IntentPreset, link_rate_bps: Option<u64>) -> Self {
        Self {
            preset,
            envelope: preset.default_envelope(),
            routing_profile: preset.default_routing_profile(),
            media_mode: preset.default_media_mode(),
            link_rate_bps,
        }
    }

    /// Validates that the combination is honour-able and not silently degraded.
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::PresetRejected`] or [`EnvelopeError::HardCutoff`]
    /// for impossible combinations.
    #[allow(
        clippy::too_many_lines,
        reason = "preset validation table mirrors the architecture rejection matrix"
    )]
    pub fn validate(&self) -> Result<(), EnvelopeError> {
        if let Some(rate) = self.link_rate_bps {
            if rate < 10_000 && self.routing_profile != RoutingProfile::ConstrainedParcel {
                return Err(EnvelopeError::PresetRejected(
                    "handshake on a link below the QUIC cutoff is not allowed",
                ));
            }
            if rate < 10_000 && self.envelope != Envelope::E0 {
                return Err(EnvelopeError::PresetRejected(
                    "links below 10 kbps require the E0 constrained envelope",
                ));
            }
            if self.routing_profile == RoutingProfile::GarlicMixnet && rate >= 1_000_000_000 {
                return Err(EnvelopeError::PresetRejected(
                    "anonymous routing at multi-gigabit rates is not supported",
                ));
            }
        }
        if self.routing_profile == RoutingProfile::GarlicMixnet && self.envelope == Envelope::E3 {
            return Err(EnvelopeError::PresetRejected(
                "anonymous routing at fiber/multi-gigabit rates is not supported",
            ));
        }
        if self.media_mode == MediaMode::FullDuplex && matches!(self.envelope, Envelope::E0) {
            return Err(EnvelopeError::PresetRejected(
                "full-duplex media is not available at E0",
            ));
        }
        if self.preset == IntentPreset::DeepSpace && self.media_mode == MediaMode::FullDuplex {
            return Err(EnvelopeError::HardCutoff(
                "full-duplex media is not offered in deep-space mode",
            ));
        }
        match self.preset {
            IntentPreset::FastTransfer => {
                if self.routing_profile != RoutingProfile::DirectMultipath
                    || !matches!(self.envelope, Envelope::E2 | Envelope::E3)
                {
                    return Err(EnvelopeError::PresetRejected(
                        "fast transfer requires direct multipath at E2/E3",
                    ));
                }
                if self.media_mode == MediaMode::FullDuplex {
                    return Err(EnvelopeError::PresetRejected(
                        "fast transfer does not imply full-duplex media",
                    ));
                }
            }
            IntentPreset::PrivateBrowse => {
                if self.routing_profile != RoutingProfile::DirectMultipath
                    || !matches!(self.envelope, Envelope::E2 | Envelope::E3)
                {
                    return Err(EnvelopeError::PresetRejected(
                        "private browse requires direct multipath at E2/E3",
                    ));
                }
            }
            IntentPreset::Anonymous => {
                if self.routing_profile != RoutingProfile::GarlicMixnet
                    || !matches!(self.envelope, Envelope::E1 | Envelope::E2)
                {
                    return Err(EnvelopeError::PresetRejected(
                        "anonymous requires garlic routing at E1/E2",
                    ));
                }
                if matches!(
                    self.media_mode,
                    MediaMode::OneWayVideo | MediaMode::FullDuplex
                ) {
                    return Err(EnvelopeError::PresetRejected(
                        "live media is not offered under anonymous routing",
                    ));
                }
            }
            IntentPreset::LanMesh => {
                if self.routing_profile != RoutingProfile::CompactSpanningMesh
                    || !matches!(self.envelope, Envelope::E2 | Envelope::E3)
                {
                    return Err(EnvelopeError::PresetRejected(
                        "LAN mesh requires compact spanning mesh at E2/E3",
                    ));
                }
            }
            IntentPreset::Field => {
                if self.routing_profile != RoutingProfile::ConstrainedParcel
                    || self.envelope != Envelope::E0
                {
                    return Err(EnvelopeError::PresetRejected(
                        "field preset requires the E0 constrained parcel profile",
                    ));
                }
                if !matches!(self.media_mode, MediaMode::None | MediaMode::AsyncNotes) {
                    return Err(EnvelopeError::PresetRejected(
                        "field preset supports async notes only",
                    ));
                }
            }
            IntentPreset::DeepSpace => {
                if self.routing_profile != RoutingProfile::ConstrainedParcel
                    || !matches!(self.envelope, Envelope::E0 | Envelope::E1)
                {
                    return Err(EnvelopeError::PresetRejected(
                        "deep-space preset requires parcel routing at E0/E1",
                    ));
                }
                if !matches!(
                    self.media_mode,
                    MediaMode::None | MediaMode::AsyncNotes | MediaMode::PushToTalk
                ) {
                    return Err(EnvelopeError::PresetRejected(
                        "deep-space preset supports async notes and PTT only",
                    ));
                }
            }
        }
        Ok(())
    }
}
