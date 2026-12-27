// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Codec provider policy: Opus/AV1/VP9 defaults, provider trait for other
//! codecs, PTT audio and one-way live video configs, and media classes.

use alloc::collections::BTreeMap;
use alloc::string::String;

use net_envelope::MediaMode;

use crate::error::MediaError;

/// Media class supported by the system (no conversational full-duplex class).
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaClass {
    /// Push-to-talk half-duplex voice.
    PushToTalk,
    /// One-way live video during a contact.
    OneWayLiveVideo,
    /// Asynchronous voice/video notes over parcels.
    AsyncNote,
}

impl MediaClass {
    /// Maps an envelope media mode to a media class; rejects full duplex.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::PolicyRejected`] for full-duplex requests.
    pub const fn from_media_mode(mode: MediaMode) -> Result<Option<Self>, MediaError> {
        match mode {
            MediaMode::None => Ok(None),
            MediaMode::PushToTalk => Ok(Some(Self::PushToTalk)),
            MediaMode::OneWayVideo => Ok(Some(Self::OneWayLiveVideo)),
            MediaMode::AsyncNotes => Ok(Some(Self::AsyncNote)),
            MediaMode::FullDuplex => Err(MediaError::PolicyRejected(
                "no conversational full-duplex media class exists",
            )),
            _ => Err(MediaError::PolicyRejected("unknown media mode")),
        }
    }

    /// Returns whether this class is live (requires a contact/E1+).
    #[must_use]
    pub const fn is_live(self) -> bool {
        matches!(self, Self::PushToTalk | Self::OneWayLiveVideo)
    }
}

/// Codec media kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecKind {
    /// Audio codec.
    Audio,
    /// Video codec.
    Video,
}

/// Codec descriptor registered by a provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecDescriptor {
    /// Stable codec identifier (for example `opus`, `av1`, `vp9`).
    pub id: String,
    /// Audio/video kind.
    pub kind: CodecKind,
    /// Minimum bitrate in bits per second.
    pub min_bitrate_bps: u32,
    /// Maximum bitrate in bits per second.
    pub max_bitrate_bps: u32,
    /// Whether in-band FEC is supported.
    pub supports_inband_fec: bool,
    /// Whether temporal layers are supported.
    pub supports_temporal_layers: bool,
    /// Whether spatial layers are supported.
    pub supports_spatial_layers: bool,
}

/// Codec provider plugin trait (defaults: Opus, AV1, VP9).
pub trait CodecProvider {
    /// Returns the provider's codec descriptor.
    fn descriptor(&self) -> CodecDescriptor;
}

/// Built-in Opus provider (6–24 kbps, in-band FEC).
#[derive(Debug, Clone, Copy, Default)]
pub struct OpusProvider;

impl CodecProvider for OpusProvider {
    fn descriptor(&self) -> CodecDescriptor {
        CodecDescriptor {
            id: String::from("opus"),
            kind: CodecKind::Audio,
            min_bitrate_bps: 6_000,
            max_bitrate_bps: 24_000,
            supports_inband_fec: true,
            supports_temporal_layers: false,
            supports_spatial_layers: false,
        }
    }
}

/// Built-in AV1 provider (100 kbps–2 Mbps, temporal+spatial layers).
#[derive(Debug, Clone, Copy, Default)]
pub struct Av1Provider;

impl CodecProvider for Av1Provider {
    fn descriptor(&self) -> CodecDescriptor {
        CodecDescriptor {
            id: String::from("av1"),
            kind: CodecKind::Video,
            min_bitrate_bps: 100_000,
            max_bitrate_bps: 2_000_000,
            supports_inband_fec: false,
            supports_temporal_layers: true,
            supports_spatial_layers: true,
        }
    }
}

/// Built-in VP9 provider (100 kbps–2 Mbps, temporal+spatial layers).
#[derive(Debug, Clone, Copy, Default)]
pub struct Vp9Provider;

impl CodecProvider for Vp9Provider {
    fn descriptor(&self) -> CodecDescriptor {
        CodecDescriptor {
            id: String::from("vp9"),
            kind: CodecKind::Video,
            min_bitrate_bps: 100_000,
            max_bitrate_bps: 2_000_000,
            supports_inband_fec: false,
            supports_temporal_layers: true,
            supports_spatial_layers: true,
        }
    }
}

/// Codec registry populated from providers; no country-specific branches.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CodecRegistry {
    /// Registered codecs keyed by identifier.
    codecs: BTreeMap<String, CodecDescriptor>,
}

impl CodecRegistry {
    /// Creates an empty codec registry.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            codecs: BTreeMap::new(),
        }
    }

    /// Creates a registry with default Opus/AV1/VP9 providers.
    ///
    /// # Errors
    ///
    /// Returns config errors if defaults cannot be registered.
    pub fn with_defaults() -> Result<Self, MediaError> {
        let mut registry = Self::new();
        registry.register(&OpusProvider)?;
        registry.register(&Av1Provider)?;
        registry.register(&Vp9Provider)?;
        Ok(registry)
    }

    /// Registers a codec provider.
    ///
    /// # Errors
    ///
    /// Returns config errors for empty/duplicate IDs or inverted bitrate bounds.
    pub fn register(&mut self, provider: &dyn CodecProvider) -> Result<(), MediaError> {
        let descriptor = provider.descriptor();
        if descriptor.id.is_empty() || descriptor.min_bitrate_bps == 0 {
            return Err(MediaError::InvalidConfig(
                "codec descriptor id and bitrate bounds must be non-zero",
            ));
        }
        if descriptor.min_bitrate_bps > descriptor.max_bitrate_bps {
            return Err(MediaError::InvalidConfig(
                "codec descriptor bitrate bounds inverted",
            ));
        }
        if self.codecs.contains_key(&descriptor.id) {
            return Err(MediaError::InvalidConfig("duplicate codec provider id"));
        }
        let _previous = self.codecs.insert(descriptor.id.clone(), descriptor);
        Ok(())
    }

    /// Returns a descriptor by id.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<&CodecDescriptor> {
        self.codecs.get(id)
    }

    /// Selects a codec for a media kind/bitrate, preferring the requested id.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::CodecUnsupported`] when no registered codec fits.
    pub fn select(
        &self,
        kind: CodecKind,
        requested_id: Option<&str>,
        bitrate_bps: u32,
    ) -> Result<&CodecDescriptor, MediaError> {
        if let Some(id) = requested_id
            && let Some(descriptor) = self.codecs.get(id)
        {
            if descriptor.kind == kind
                && bitrate_bps >= descriptor.min_bitrate_bps
                && bitrate_bps <= descriptor.max_bitrate_bps
            {
                return Ok(descriptor);
            }
            return Err(MediaError::CodecUnsupported);
        }
        self.codecs
            .values()
            .find(|descriptor| {
                descriptor.kind == kind
                    && bitrate_bps >= descriptor.min_bitrate_bps
                    && bitrate_bps <= descriptor.max_bitrate_bps
            })
            .ok_or(MediaError::CodecUnsupported)
    }
}

/// Push-to-talk Opus audio config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PttAudioConfig {
    /// Bitrate in bits per second (6000..=24000).
    pub bitrate_bps: u32,
    /// Enable Opus in-band FEC.
    pub inband_fec: bool,
    /// Enable packet-loss concealment.
    pub plc: bool,
}

impl Default for PttAudioConfig {
    fn default() -> Self {
        Self {
            bitrate_bps: 16_000,
            inband_fec: true,
            plc: true,
        }
    }
}

impl PttAudioConfig {
    /// Creates a validated PTT audio config.
    ///
    /// # Errors
    ///
    /// Returns config errors outside Opus 6–24 kbps bounds or missing FEC/PLC.
    pub const fn new(bitrate_bps: u32, inband_fec: bool, plc: bool) -> Result<Self, MediaError> {
        if bitrate_bps < 6_000 || bitrate_bps > 24_000 {
            return Err(MediaError::InvalidConfig(
                "Opus PTT bitrate must be 6-24 kbps",
            ));
        }
        if !inband_fec || !plc {
            return Err(MediaError::InvalidConfig(
                "PTT requires in-band FEC and packet-loss concealment",
            ));
        }
        Ok(Self {
            bitrate_bps,
            inband_fec,
            plc,
        })
    }

    /// Validates config against a registry.
    ///
    /// # Errors
    ///
    /// Returns codec/config errors if Opus is unavailable or bitrate unsupported.
    pub fn validate(&self, registry: &CodecRegistry) -> Result<(), MediaError> {
        Self::new(self.bitrate_bps, self.inband_fec, self.plc)?;
        let descriptor = registry.select(CodecKind::Audio, Some("opus"), self.bitrate_bps)?;
        if !descriptor.supports_inband_fec {
            return Err(MediaError::CodecUnsupported);
        }
        Ok(())
    }
}

/// One-way live video config.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoConfig {
    /// Codec id (AV1/VP9 defaults).
    pub codec: String,
    /// Bitrate in bits per second (100 kbps–2 Mbps).
    pub bitrate_bps: u32,
    /// Frames per second (1–5).
    pub fps: u8,
    /// Temporal layers (1–3).
    pub temporal_layers: u8,
    /// Spatial layers (1–3).
    pub spatial_layers: u8,
}

impl VideoConfig {
    /// Creates a validated one-way video config.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid codec/bitrate/fps/layers.
    pub fn new(
        codec: &str,
        bitrate_bps: u32,
        fps: u8,
        temporal_layers: u8,
        spatial_layers: u8,
    ) -> Result<Self, MediaError> {
        if codec.is_empty() {
            return Err(MediaError::InvalidConfig("video codec must be non-empty"));
        }
        if !(100_000..=2_000_000).contains(&bitrate_bps) {
            return Err(MediaError::InvalidConfig(
                "video bitrate must be 100 kbps-2 Mbps",
            ));
        }
        if !(1..=5).contains(&fps) {
            return Err(MediaError::InvalidConfig("video fps must be 1-5"));
        }
        if !(1..=3).contains(&temporal_layers) || !(1..=3).contains(&spatial_layers) {
            return Err(MediaError::InvalidConfig("video layers must be 1-3"));
        }
        Ok(Self {
            codec: String::from(codec),
            bitrate_bps,
            fps,
            temporal_layers,
            spatial_layers,
        })
    }

    /// Validates config against a registry.
    ///
    /// # Errors
    ///
    /// Returns codec/config errors if codec/layers are unsupported.
    pub fn validate(&self, registry: &CodecRegistry) -> Result<(), MediaError> {
        let descriptor = registry.select(CodecKind::Video, Some(&self.codec), self.bitrate_bps)?;
        if (self.temporal_layers > 1 && !descriptor.supports_temporal_layers)
            || (self.spatial_layers > 1 && !descriptor.supports_spatial_layers)
        {
            return Err(MediaError::CodecUnsupported);
        }
        Ok(())
    }
}

/// Returns the default codec registry.
///
/// # Errors
///
/// Returns config errors if default providers cannot be registered.
pub fn default_codec_registry() -> Result<CodecRegistry, MediaError> {
    CodecRegistry::with_defaults()
}
