// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Capture/playback adapter boundary with deterministic virtual devices for
//! headless CI and platform-backed injection points.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "virtual microphone generates bounded deterministic waveform samples"
)]

use alloc::vec::Vec;

use crate::error::MediaError;

/// Maximum PCM samples per capture read.
pub const MAX_CAPTURE_SAMPLES: usize = 4_096;

/// Audio capture adapter (platform microphone or injected device).
pub trait AudioCapture {
    /// Reads up to `max_samples` signed 16-bit PCM samples.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::Playout`] for device-state failures.
    fn read_pcm(&mut self, max_samples: usize) -> Result<Vec<i16>, MediaError>;

    /// Starts capture if stopped.
    ///
    /// # Errors
    ///
    /// Returns a device-state error if capture cannot start.
    fn start(&mut self) -> Result<(), MediaError>;

    /// Stops capture and releases the active device handle.
    ///
    /// # Errors
    ///
    /// Returns a device-state error if capture cannot stop.
    fn stop(&mut self) -> Result<(), MediaError>;
}

/// Audio playback adapter (platform speaker or injected sink).
pub trait AudioPlayback {
    /// Writes signed 16-bit PCM samples to the playback path.
    ///
    /// # Errors
    ///
    /// Returns [`MediaError::Playout`] for device-state failures.
    fn write_pcm(&mut self, samples: &[i16]) -> Result<(), MediaError>;

    /// Starts playback if stopped.
    ///
    /// # Errors
    ///
    /// Returns a device-state error if playback cannot start.
    fn start(&mut self) -> Result<(), MediaError>;

    /// Stops playback and releases the active device handle.
    ///
    /// # Errors
    ///
    /// Returns a device-state error if playback cannot stop.
    fn stop(&mut self) -> Result<(), MediaError>;
}

/// Deterministic virtual microphone for simulation and tests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VirtualMicrophone {
    /// Number of remaining frames.
    frames_remaining: usize,
    /// Samples per full frame.
    samples_per_frame: usize,
    /// Amplitude of generated triangle wave.
    amplitude: i16,
    /// Whether capture is active.
    active: bool,
}

impl VirtualMicrophone {
    /// Creates a stopped virtual microphone producing `frames` frames.
    ///
    /// # Errors
    ///
    /// Returns configuration errors for zero/oversized inputs.
    pub const fn new(frames: usize, samples_per_frame: usize) -> Result<Self, MediaError> {
        if frames == 0 || samples_per_frame == 0 || samples_per_frame > MAX_CAPTURE_SAMPLES {
            return Err(MediaError::InvalidConfig(
                "virtual microphone frame configuration invalid",
            ));
        }
        Ok(Self {
            frames_remaining: frames,
            samples_per_frame,
            amplitude: 12_000,
            active: false,
        })
    }

    /// Returns remaining full frames.
    #[must_use]
    pub const fn frames_remaining(&self) -> usize {
        self.frames_remaining
    }

    /// Returns whether capture is active.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }
}

impl AudioCapture for VirtualMicrophone {
    fn read_pcm(&mut self, max_samples: usize) -> Result<Vec<i16>, MediaError> {
        if !self.active {
            return Err(MediaError::Playout("microphone is not started"));
        }
        if max_samples == 0 || max_samples > MAX_CAPTURE_SAMPLES {
            return Err(MediaError::InvalidConfig(
                "capture read length out of range",
            ));
        }
        if self.frames_remaining == 0 {
            return Err(MediaError::Playout("microphone buffer exhausted"));
        }
        let count = max_samples.min(self.samples_per_frame);
        let mut samples = Vec::with_capacity(count);
        for index in 0..count {
            let phase = i16::try_from(index % 8).unwrap_or(0);
            let offset = phase.saturating_sub(4);
            samples.push(offset.saturating_mul(self.amplitude / 4));
        }
        self.frames_remaining = self.frames_remaining.saturating_sub(1);
        Ok(samples)
    }

    fn start(&mut self) -> Result<(), MediaError> {
        self.active = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), MediaError> {
        self.active = false;
        Ok(())
    }
}

/// Deterministic virtual speaker capturing playback samples for assertions.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VirtualSpeaker {
    /// Whether playback is active.
    active: bool,
    /// Samples received while active.
    written: Vec<i16>,
    /// Count of writes rejected because device was stopped.
    rejected_writes: u32,
}

impl VirtualSpeaker {
    /// Creates a stopped virtual speaker.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            active: false,
            written: Vec::new(),
            rejected_writes: 0,
        }
    }

    /// Returns all written samples.
    #[must_use]
    pub fn samples(&self) -> &[i16] {
        &self.written
    }

    /// Returns whether playback is active.
    #[must_use]
    pub const fn is_active(&self) -> bool {
        self.active
    }

    /// Returns rejected-write count.
    #[must_use]
    pub const fn rejected_writes(&self) -> u32 {
        self.rejected_writes
    }
}

impl AudioPlayback for VirtualSpeaker {
    fn write_pcm(&mut self, samples: &[i16]) -> Result<(), MediaError> {
        if !self.active {
            self.rejected_writes = self.rejected_writes.saturating_add(1);
            return Err(MediaError::Playout("speaker is not started"));
        }
        if samples.len() > MAX_CAPTURE_SAMPLES {
            return Err(MediaError::FrameTooLarge);
        }
        self.written.extend_from_slice(samples);
        Ok(())
    }

    fn start(&mut self) -> Result<(), MediaError> {
        self.active = true;
        Ok(())
    }

    fn stop(&mut self) -> Result<(), MediaError> {
        self.active = false;
        Ok(())
    }
}
