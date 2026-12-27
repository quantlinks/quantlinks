// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! One-way live video stream scheduler (1–5 fps, temporal+spatial layers).

use alloc::vec::Vec;

use crate::codec::{CodecRegistry, VideoConfig};
use crate::error::MediaError;

/// Metadata for one scheduled live video frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VideoFrameMeta {
    /// Frame index.
    pub index: u32,
    /// Scheduled timestamp in virtual milliseconds.
    pub timestamp_ms: u64,
    /// Temporal layer index.
    pub temporal_layer: u8,
    /// Spatial layer index.
    pub spatial_layer: u8,
    /// Frame byte budget.
    pub budget_bytes: u32,
}

/// One-way live video stream scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LiveVideoStream {
    /// Validated config.
    config: VideoConfig,
    /// Frame interval in milliseconds.
    interval_ms: u64,
    /// Next frame index.
    next_index: u32,
    /// Per-frame byte budget.
    frame_budget_bytes: u32,
}

impl LiveVideoStream {
    /// Creates a one-way live video stream.
    ///
    /// # Errors
    ///
    /// Returns codec/config errors for unsupported configs.
    pub fn new(config: VideoConfig, registry: &CodecRegistry) -> Result<Self, MediaError> {
        config.validate(registry)?;
        let interval_ms = 1_000_u64
            .checked_div(u64::from(config.fps))
            .ok_or(MediaError::InvalidConfig("video fps invalid"))?;
        let frame_budget_bytes = config
            .bitrate_bps
            .checked_div(u32::from(config.fps).saturating_mul(8))
            .ok_or(MediaError::InvalidConfig("video frame budget overflow"))?;
        Ok(Self {
            config,
            interval_ms,
            next_index: 0,
            frame_budget_bytes,
        })
    }

    /// Returns the config.
    #[must_use]
    pub const fn config(&self) -> &VideoConfig {
        &self.config
    }

    /// Returns frame interval in milliseconds.
    #[must_use]
    pub const fn interval_ms(&self) -> u64 {
        self.interval_ms
    }

    /// Returns per-frame byte budget.
    #[must_use]
    pub const fn frame_budget_bytes(&self) -> u32 {
        self.frame_budget_bytes
    }

    /// Returns frames due in `[start_ms, now_ms]` and advances scheduling.
    #[must_use]
    pub fn frames_until(&mut self, start_ms: u64, now_ms: u64) -> Vec<VideoFrameMeta> {
        let mut frames = Vec::new();
        if now_ms < start_ms || self.interval_ms == 0 {
            return frames;
        }
        loop {
            let timestamp_ms = start_ms
                .saturating_add(u64::from(self.next_index).saturating_mul(self.interval_ms));
            if timestamp_ms > now_ms {
                break;
            }
            let temporal_layer = u8::try_from(
                self.next_index
                    .checked_rem(u32::from(self.config.temporal_layers.max(1)))
                    .unwrap_or(0),
            )
            .unwrap_or(0);
            let spatial_layer = u8::try_from(
                self.next_index
                    .checked_rem(u32::from(self.config.spatial_layers.max(1)))
                    .unwrap_or(0),
            )
            .unwrap_or(0);
            frames.push(VideoFrameMeta {
                index: self.next_index,
                timestamp_ms,
                temporal_layer,
                spatial_layer,
                budget_bytes: self.frame_budget_bytes,
            });
            self.next_index = self.next_index.saturating_add(1);
        }
        frames
    }
}
