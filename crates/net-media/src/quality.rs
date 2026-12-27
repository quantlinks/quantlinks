// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! MOS/quality harness hooks for PTT voice and one-way live video.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "MOS/quality scoring uses bounded integer arithmetic and explicit clamping"
)]

use alloc::vec::Vec;

use crate::error::MediaError;

/// Voice quality sample exposed to an external MOS/quality harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceQualitySample {
    /// Opus bitrate in bits per second.
    pub bitrate_bps: u32,
    /// Packet loss in permille.
    pub packet_loss_permille: u16,
    /// Jitter in milliseconds.
    pub jitter_ms: u32,
    /// RTT in milliseconds.
    pub rtt_ms: u32,
    /// Whether packet-loss concealment was used.
    pub plc_used: bool,
}

/// Video quality sample exposed to an external MOS/quality harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoQualitySample {
    /// Video bitrate in bits per second.
    pub bitrate_bps: u32,
    /// Frames per second.
    pub fps: u8,
    /// Temporal layers.
    pub temporal_layers: u8,
    /// Spatial layers.
    pub spatial_layers: u8,
    /// Packet loss in permille.
    pub packet_loss_permille: u16,
    /// RTT in milliseconds.
    pub rtt_ms: u32,
}

/// Computed integer MOS-style voice quality estimate (100 = 1.0, 450 = 4.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VoiceQualityEstimate {
    /// Estimated MOS multiplied by 100, clamped to 100..=450.
    pub mos_x100: u16,
    /// Effective packet loss including codec concealment impact, permille.
    pub effective_loss_permille: u16,
    /// One-way network delay estimate in milliseconds.
    pub one_way_rtt_ms: u32,
    /// Whether loss concealment reduced the penalty.
    pub concealment_applied: bool,
}

impl VoiceQualitySample {
    /// Computes a deterministic integer MOS estimate from bitrate, loss,
    /// jitter, RTT, and concealment use without floating point arithmetic.
    #[must_use]
    pub fn estimate_mos(self) -> VoiceQualityEstimate {
        let loss = if self.packet_loss_permille > 1_000 {
            1_000
        } else {
            self.packet_loss_permille
        };
        let one_way = self.rtt_ms / 2;
        // Base starts at best MOS 4.50; penalties are integer permille-scaled.
        let mut score = 450_u32;
        // Loss penalty up to 2.8 MOS at 100% loss, scaled by 28 per 10 permille.
        let loss_penalty = u32::from(loss).saturating_mul(28) / 10;
        let effective_loss_penalty = if self.plc_used {
            loss_penalty.saturating_mul(3) / 4
        } else {
            loss_penalty
        };
        score = score.saturating_sub(effective_loss_penalty);
        // Jitter penalty: 1 MOS point per 20 ms.
        score = score.saturating_sub(self.jitter_ms / 20);
        // RTT penalty: 1 MOS point per 100 ms one-way.
        score = score.saturating_sub(one_way / 100);
        // Low bitrate penalty below 12 kbps.
        if self.bitrate_bps < 12_000 {
            score = score.saturating_sub((12_000 - self.bitrate_bps) / 400);
        }
        let clamped = if score < 100 { 100 } else { score.min(450) };
        VoiceQualityEstimate {
            mos_x100: u16::try_from(clamped).unwrap_or(450),
            effective_loss_permille: if self.plc_used {
                loss.saturating_mul(3) / 4
            } else {
                loss
            },
            one_way_rtt_ms: one_way,
            concealment_applied: self.plc_used && loss > 0,
        }
    }
}

impl VideoQualitySample {
    /// Computes an integer 0..=100 quality score from bitrate, fps, layers,
    /// loss, and RTT for monitoring hooks.
    #[must_use]
    pub fn estimate_quality_score(self) -> u8 {
        let loss = if self.packet_loss_permille > 1_000 {
            1_000
        } else {
            self.packet_loss_permille
        };
        let mut score = 100_u32;
        score = score.saturating_sub(u32::from(loss) / 20);
        score = score.saturating_sub(self.rtt_ms / 80);
        if self.bitrate_bps < 300_000 {
            score = score.saturating_sub((300_000 - self.bitrate_bps) / 5_000);
        }
        if self.fps < 2 {
            score = score.saturating_sub(15);
        }
        if self.temporal_layers == 0 || self.spatial_layers == 0 {
            score = score.saturating_sub(20);
        }
        let clamped = score.min(100);
        u8::try_from(clamped).unwrap_or(0)
    }
}

/// Quality harness hook trait.
pub trait QualityHarness {
    /// Records a voice quality sample.
    fn on_voice_sample(&mut self, sample: VoiceQualitySample);
    /// Records a video quality sample.
    fn on_video_sample(&mut self, sample: VideoQualitySample);
}

/// Deterministic recording quality harness for tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RecordingQualityHarness {
    /// Recorded voice samples.
    voice: Vec<VoiceQualitySample>,
    /// Recorded video samples.
    video: Vec<VideoQualitySample>,
}

impl RecordingQualityHarness {
    /// Creates an empty harness.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            voice: Vec::new(),
            video: Vec::new(),
        }
    }

    /// Returns recorded voice samples.
    #[must_use]
    pub fn voice_samples(&self) -> &[VoiceQualitySample] {
        &self.voice
    }

    /// Returns recorded video samples.
    #[must_use]
    pub fn video_samples(&self) -> &[VideoQualitySample] {
        &self.video
    }
}

impl RecordingQualityHarness {
    /// Returns MOS estimates for recorded voice samples.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::Playout`] when no voice samples were recorded.
    pub fn voice_estimates(&self) -> Result<Vec<VoiceQualityEstimate>, MediaError> {
        if self.voice.is_empty() {
            return Err(MediaError::Playout("no voice samples recorded"));
        }
        Ok(self
            .voice
            .iter()
            .map(|sample| sample.estimate_mos())
            .collect())
    }

    /// Returns mean MOS multiplied by 100 across recorded voice samples.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::Playout`] when no voice samples were recorded.
    pub fn average_mos_x100(&self) -> Result<u16, MediaError> {
        let estimates = self.voice_estimates()?;
        let mut sum = 0_u64;
        for estimate in &estimates {
            sum = sum.saturating_add(u64::from(estimate.mos_x100));
        }
        let count = u64::try_from(estimates.len())
            .map_err(|_| MediaError::Playout("voice sample count overflow"))?;
        u16::try_from(sum / count).map_err(|_| MediaError::Playout("MOS average overflow"))
    }
}

impl QualityHarness for RecordingQualityHarness {
    fn on_voice_sample(&mut self, sample: VoiceQualitySample) {
        self.voice.push(sample);
    }

    fn on_video_sample(&mut self, sample: VideoQualitySample) {
        self.video.push(sample);
    }
}
