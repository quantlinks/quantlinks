// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-media`: sans-io media policy and framing for quantlinks.
//!
//! Implements PTT half-duplex state with channel-busy and explicit over
//! signalling, one-way live video policy/scheduling, async voice/video media
//! bundles with E0 fountain-profile symbols (non-RFC-6330)/transcripts/thumbnails/priority/expiry/custody,
//! session-ratchet-derived media keys with fixed-tag frames (no per-frame
//! signature), adaptive RTT+jitter playout buffer, MOS/quality harness hooks,
//! and envelope guards that reject live media at E0 while accepting
//! parcel-budgeted async notes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod bundle;
pub mod capture;
pub mod codec;
pub mod engine;
pub mod envelope;
pub mod error;
pub mod fragment;
pub mod frame;
pub mod playout;
pub mod ptt;
pub mod quality;
pub mod session;
pub mod video;

pub use bundle::{
    MAX_CODEC_ID_LEN, MAX_LANGUAGE_LEN, MAX_MEDIA_BUNDLE_BYTES, MAX_MEDIA_SYMBOLS,
    MAX_THUMBNAIL_BYTES, MAX_TRANSCRIPT_TEXT_LEN, MediaBundle, MediaBundleId, MediaNoteKind,
    MediaTranscript,
};
pub use capture::{
    AudioCapture, AudioPlayback, CapturedVideoFrame, MAX_CAPTURE_SAMPLES,
    MAX_CAPTURE_VIDEO_DIMENSION, VideoCapture, VirtualCamera, VirtualMicrophone, VirtualSpeaker,
};
pub use codec::{
    Av1Provider, CodecDescriptor, CodecKind, CodecProvider, CodecRegistry, MediaClass,
    OpusProvider, PttAudioConfig, VideoConfig, Vp9Provider, default_codec_registry,
};
pub use engine::{
    CodecEngine, MAX_PORTABLE_CODEC_INPUT_BYTES, PORTABLE_CODEC_CHECKSUM_LEN,
    PORTABLE_CODEC_HEADER_LEN, PORTABLE_CODEC_OVERHEAD, PortableCodec, PortableCodecKind,
};
pub use envelope::{AsyncParcelPlan, MediaBudget, ensure_media_envelope, plan_async_parcels};
pub use error::MediaError;
pub use fragment::{FragmentAssembler, MAX_FRAGMENT_PAYLOAD, fragment_payload};
pub use frame::{
    MAX_MEDIA_FRAME_BYTES, MAX_MEDIA_FRAME_PAYLOAD, MEDIA_FRAME_HEADER_LEN, MEDIA_FRAME_OVERHEAD,
    MEDIA_FRAME_VERSION, MEDIA_TAG_LEN, MediaCipher, MediaDirection, MediaFrame, MediaKey,
};
pub use playout::{PLAYOUT_REPLAY_WINDOW, PlayoutBuffer, PlayoutPacket, PlayoutStats};
pub use ptt::{MediaUiHint, PttAction, PttConfig, PttController, PttState};
pub use quality::{
    QualityHarness, RecordingQualityHarness, VideoQualitySample, VoiceQualityEstimate,
    VoiceQualitySample,
};
pub use session::MediaChannel;
pub use video::{LiveVideoStream, VideoFrameMeta};
