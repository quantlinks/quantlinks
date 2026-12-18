//! `net-media`: sans-io media policy and framing for quantlinks.
//!
//! Implements PTT half-duplex state with channel-busy and explicit over
//! signalling, one-way live video policy/scheduling, async voice/video media
//! bundles with RaptorQ symbols/transcripts/thumbnails/priority/expiry/custody,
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
pub mod codec;
pub mod envelope;
pub mod error;
pub mod frame;
pub mod playout;
pub mod ptt;
pub mod quality;
pub mod video;

pub use bundle::{
    MAX_CODEC_ID_LEN, MAX_LANGUAGE_LEN, MAX_MEDIA_BUNDLE_BYTES, MAX_MEDIA_SYMBOLS,
    MAX_THUMBNAIL_BYTES, MAX_TRANSCRIPT_TEXT_LEN, MediaBundle, MediaBundleId, MediaNoteKind,
    MediaTranscript,
};
pub use codec::{
    Av1Provider, CodecDescriptor, CodecKind, CodecProvider, CodecRegistry, MediaClass,
    OpusProvider, PttAudioConfig, VideoConfig, Vp9Provider, default_codec_registry,
};
pub use envelope::{AsyncParcelPlan, MediaBudget, ensure_media_envelope, plan_async_parcels};
pub use error::MediaError;
pub use frame::{
    MAX_MEDIA_FRAME_BYTES, MAX_MEDIA_FRAME_PAYLOAD, MEDIA_FRAME_HEADER_LEN, MEDIA_FRAME_OVERHEAD,
    MEDIA_FRAME_VERSION, MEDIA_TAG_LEN, MediaCipher, MediaDirection, MediaFrame, MediaKey,
};
pub use playout::{PlayoutBuffer, PlayoutPacket, PlayoutStats};
pub use ptt::{MediaUiHint, PttAction, PttConfig, PttController, PttState};
pub use quality::{
    QualityHarness, RecordingQualityHarness, VideoQualitySample, VoiceQualitySample,
};
pub use video::{LiveVideoStream, VideoFrameMeta};
