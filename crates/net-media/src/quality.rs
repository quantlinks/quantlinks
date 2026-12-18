//! MOS/quality harness hooks for PTT voice and one-way live video.

use alloc::vec::Vec;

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

impl QualityHarness for RecordingQualityHarness {
    fn on_voice_sample(&mut self, sample: VoiceQualitySample) {
        self.voice.push(sample);
    }

    fn on_video_sample(&mut self, sample: VideoQualitySample) {
        self.video.push(sample);
    }
}
