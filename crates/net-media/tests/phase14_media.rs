// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 14 media tests: PTT half-duplex, channel busy/explicit over,
//! one-way live video, async media bundles, codec policy, media keys/frames,
//! playout jitter, quality hooks, and envelope/budget enforcement.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic media policy/framing fixtures"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_constrained::{E0_MAX_PAYLOAD, E0_PARCEL_OVERHEAD, ParcelPriority};
use net_envelope::{Envelope, MediaMode};
use net_media::{
    Av1Provider, CodecDescriptor, CodecKind, CodecProvider, CodecRegistry, LiveVideoStream,
    MAX_MEDIA_FRAME_BYTES, MAX_MEDIA_FRAME_PAYLOAD, MEDIA_FRAME_HEADER_LEN, MEDIA_FRAME_OVERHEAD,
    MEDIA_FRAME_VERSION, MEDIA_TAG_LEN, MediaBudget, MediaBundle, MediaBundleId, MediaCipher,
    MediaClass, MediaDirection, MediaError, MediaFrame, MediaKey, MediaNoteKind, MediaTranscript,
    MediaUiHint, OpusProvider, PLAYOUT_REPLAY_WINDOW, PlayoutBuffer, PlayoutStats, PttAction,
    PttAudioConfig, PttConfig, PttController, PttState, QualityHarness, RecordingQualityHarness,
    VideoConfig, VideoQualitySample, VoiceQualitySample, Vp9Provider, default_codec_registry,
    ensure_media_envelope, plan_async_parcels,
};

fn derived_bytes(label: &str) -> Vec<u8> {
    net_crypto::hash::sha384(label.as_bytes()).unwrap().to_vec()
}

fn session_key(label: &str) -> Vec<u8> {
    derived_bytes(label).get(..32).unwrap().to_vec()
}

fn payload_bytes(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect()
}

fn sample_bundle() -> MediaBundle {
    let transcript = MediaTranscript::new("en", "field voice note transcript").unwrap();
    MediaBundle::from_payload(
        MediaNoteKind::AudioNote,
        "opus",
        1_500,
        ParcelPriority::High,
        10_000,
        true,
        transcript,
        vec![0xAB; 16],
        &payload_bytes(400),
        128,
        4,
    )
    .unwrap()
}

#[derive(Debug)]
struct CustomVideoProvider;

impl CodecProvider for CustomVideoProvider {
    fn descriptor(&self) -> CodecDescriptor {
        CodecDescriptor {
            id: String::from("custom-video"),
            kind: CodecKind::Video,
            min_bitrate_bps: 100_000,
            max_bitrate_bps: 1_000_000,
            supports_inband_fec: false,
            supports_temporal_layers: false,
            supports_spatial_layers: true,
        }
    }
}

#[test]
fn codec_policy_defaults_providers_and_no_full_duplex() {
    assert_eq!(MediaClass::from_media_mode(MediaMode::None), Ok(None));
    assert_eq!(
        MediaClass::from_media_mode(MediaMode::PushToTalk),
        Ok(Some(MediaClass::PushToTalk))
    );
    assert_eq!(
        MediaClass::from_media_mode(MediaMode::OneWayVideo),
        Ok(Some(MediaClass::OneWayLiveVideo))
    );
    assert_eq!(
        MediaClass::from_media_mode(MediaMode::AsyncNotes),
        Ok(Some(MediaClass::AsyncNote))
    );
    assert!(matches!(
        MediaClass::from_media_mode(MediaMode::FullDuplex),
        Err(MediaError::PolicyRejected(_))
    ));

    let registry = default_codec_registry().unwrap();
    let opus = registry.get("opus").unwrap();
    assert_eq!(opus.kind, CodecKind::Audio);
    assert_eq!(opus.min_bitrate_bps, 6_000);
    assert_eq!(opus.max_bitrate_bps, 24_000);
    assert!(opus.supports_inband_fec);
    for id in ["av1", "vp9"] {
        let video = registry.get(id).unwrap();
        assert_eq!(video.kind, CodecKind::Video);
        assert_eq!(video.min_bitrate_bps, 100_000);
        assert_eq!(video.max_bitrate_bps, 2_000_000);
        assert!(video.supports_temporal_layers);
        assert!(video.supports_spatial_layers);
    }
    assert_eq!(
        registry.select(CodecKind::Audio, Some("opus"), 24_001),
        Err(MediaError::CodecUnsupported)
    );
    assert_eq!(
        registry.select(CodecKind::Video, Some("opus"), 500_000),
        Err(MediaError::CodecUnsupported)
    );
    assert!(
        registry
            .select(CodecKind::Video, Some("av1"), 500_000)
            .is_ok()
    );
    assert!(
        registry
            .select(CodecKind::Video, Some("vp9"), 100_000)
            .is_ok()
    );

    let ptt_default = PttAudioConfig::default();
    ptt_default.validate(&registry).unwrap();
    assert!(PttAudioConfig::new(5_999, true, true).is_err());
    assert!(PttAudioConfig::new(24_001, true, true).is_err());
    assert!(PttAudioConfig::new(16_000, false, true).is_err());
    assert!(PttAudioConfig::new(16_000, true, false).is_err());
    PttAudioConfig::new(6_000, true, true)
        .unwrap()
        .validate(&registry)
        .unwrap();
    PttAudioConfig::new(24_000, true, true)
        .unwrap()
        .validate(&registry)
        .unwrap();

    assert!(VideoConfig::new("av1", 99_999, 1, 1, 1).is_err());
    assert!(VideoConfig::new("av1", 2_000_001, 1, 1, 1).is_err());
    assert!(VideoConfig::new("av1", 500_000, 0, 1, 1).is_err());
    assert!(VideoConfig::new("av1", 500_000, 6, 1, 1).is_err());
    assert!(VideoConfig::new("av1", 500_000, 2, 0, 1).is_err());
    assert!(VideoConfig::new("av1", 500_000, 2, 4, 1).is_err());
    assert!(VideoConfig::new("av1", 500_000, 2, 1, 4).is_err());
    let av1 = VideoConfig::new("av1", 500_000, 2, 3, 3).unwrap();
    av1.validate(&registry).unwrap();
    let vp9 = VideoConfig::new("vp9", 100_000, 5, 3, 2).unwrap();
    vp9.validate(&registry).unwrap();
    assert_eq!(
        VideoConfig::new("av1", 500_000, 2, 1, 1)
            .unwrap()
            .validate(&CodecRegistry::new()),
        Err(MediaError::CodecUnsupported)
    );

    let mut custom_registry = CodecRegistry::with_defaults().unwrap();
    assert!(custom_registry.register(&OpusProvider).is_err());
    custom_registry.register(&CustomVideoProvider).unwrap();
    assert!(custom_registry.get("custom-video").is_some());
    assert!(custom_registry.register(&Av1Provider).is_err());
    assert!(custom_registry.register(&Vp9Provider).is_err());
    let custom = custom_registry
        .select(CodecKind::Video, Some("custom-video"), 500_000)
        .unwrap();
    assert_eq!(custom.id, "custom-video");
    assert_eq!(
        VideoConfig::new("custom-video", 500_000, 2, 2, 1)
            .unwrap()
            .validate(&custom_registry),
        Err(MediaError::CodecUnsupported)
    );
    VideoConfig::new("custom-video", 500_000, 2, 1, 2)
        .unwrap()
        .validate(&custom_registry)
        .unwrap();
    assert!(custom_registry.register(&CustomVideoProvider).is_err());
}

#[test]
fn ptt_half_duplex_channel_busy_explicit_over_and_blackout() {
    assert!(PttConfig::new(0).is_err());
    let mut ptt = PttController::new(PttConfig::new(2_560).unwrap());
    assert_eq!(ptt.state(), PttState::Idle);
    assert_eq!(ptt.ui_hint(), MediaUiHint::AsyncNoteOnly);
    assert_eq!(ptt.press_talk(0), Err(MediaError::NoContact));
    assert_eq!(ptt.on_remote_press(0), PttAction::ContactUnavailable);

    assert_eq!(
        ptt.update_contact(true, false),
        PttAction::StartTransmitting
    );
    assert_eq!(ptt.ui_hint(), MediaUiHint::LivePtt);
    assert_eq!(ptt.press_talk(100), Ok(PttAction::StartTransmitting));
    assert_eq!(ptt.state(), PttState::Transmitting);
    assert_eq!(
        ptt.press_talk(200),
        Err(MediaError::PttInvalid(
            "talk press while already transmitting"
        ))
    );
    // High-latency contact: auto-over only after the configured talk window.
    assert_eq!(ptt.tick(2_659), Ok(None));
    assert_eq!(ptt.tick(2_660), Ok(Some(PttAction::SendOver)));
    assert_eq!(ptt.state(), PttState::Idle);
    assert_eq!(ptt.over_count(), 1);

    assert_eq!(ptt.press_talk(3_000), Ok(PttAction::StartTransmitting));
    assert_eq!(ptt.release_talk(), Ok(PttAction::SendOver));
    assert_eq!(ptt.over_count(), 2);
    assert!(matches!(ptt.release_talk(), Err(MediaError::PttInvalid(_))));

    assert_eq!(ptt.on_remote_press(4_000), PttAction::ReceiveStart);
    assert_eq!(ptt.state(), PttState::Receiving);
    assert_eq!(ptt.press_talk(4_100), Err(MediaError::HalfDuplexViolation));
    assert_eq!(ptt.on_remote_over(), Ok(PttAction::ReceiveEnded));
    assert!(matches!(
        ptt.on_remote_over(),
        Err(MediaError::PttInvalid(_))
    ));

    assert_eq!(ptt.press_talk(5_000), Ok(PttAction::StartTransmitting));
    assert_eq!(ptt.on_remote_press(5_100), PttAction::IndicateBusy);
    assert_eq!(ptt.release_talk(), Ok(PttAction::SendOver));
    assert_eq!(ptt.over_count(), 3);

    ptt.set_channel_busy(true);
    assert!(ptt.channel_busy());
    assert_eq!(ptt.state(), PttState::ChannelBusy);
    assert_eq!(ptt.press_talk(6_000), Err(MediaError::ChannelBusy));
    assert_eq!(ptt.on_remote_press(6_100), PttAction::IndicateBusy);
    ptt.set_channel_busy(false);
    assert!(!ptt.channel_busy());
    assert_eq!(ptt.state(), PttState::Idle);

    assert_eq!(
        ptt.update_contact(false, false),
        PttAction::ContactUnavailable
    );
    assert_eq!(ptt.ui_hint(), MediaUiHint::AsyncNoteOnly);
    assert_eq!(ptt.press_talk(7_000), Err(MediaError::NoContact));
    assert_eq!(ptt.on_remote_press(7_100), PttAction::ContactUnavailable);

    assert_eq!(
        ptt.update_contact(true, true),
        PttAction::ContactUnavailable
    );
    assert_eq!(ptt.ui_hint(), MediaUiHint::AsyncNoteOnly);
    assert_eq!(ptt.press_talk(8_000), Err(MediaError::NoContact));
    assert_eq!(ptt.on_remote_press(8_100), PttAction::ContactUnavailable);
}

#[test]
fn one_way_live_video_scheduler_layers_and_budget() {
    let registry = default_codec_registry().unwrap();
    let config = VideoConfig::new("av1", 500_000, 2, 3, 2).unwrap();
    let mut stream = LiveVideoStream::new(config, &registry).unwrap();
    assert_eq!(stream.interval_ms(), 500);
    assert_eq!(stream.frame_budget_bytes(), 31_250);
    assert_eq!(stream.config().fps, 2);

    let frames = stream.frames_until(0, 2_000);
    assert_eq!(frames.len(), 5);
    for (index, frame) in frames.iter().enumerate() {
        assert_eq!(frame.index, u32::try_from(index).unwrap());
        assert_eq!(
            frame.timestamp_ms,
            u64::try_from(index).unwrap().saturating_mul(500)
        );
        assert_eq!(frame.temporal_layer, u8::try_from(index % 3).unwrap());
        assert_eq!(frame.spatial_layer, u8::try_from(index % 2).unwrap());
        assert_eq!(frame.budget_bytes, 31_250);
    }
    assert!(stream.frames_until(0, 2_000).is_empty());
    let later = stream.frames_until(0, 2_500);
    assert_eq!(later.len(), 1);
    assert_eq!(later[0].index, 5);
    assert_eq!(later[0].timestamp_ms, 2_500);
    assert!(stream.frames_until(1_000, 999).is_empty());

    let bad = VideoConfig::new("av1", 500_000, 2, 1, 1).unwrap();
    assert!(LiveVideoStream::new(bad, &CodecRegistry::new()).is_err());
}

#[test]
fn playout_adapts_to_rtt_and_jitter_under_virtual_time() {
    let mut buffer = PlayoutBuffer::new(2_000, 560);
    assert_eq!(buffer.target_delay_ms(), 2_560);
    assert_eq!(buffer.pending_len(), 0);
    assert_eq!(buffer.stats(), PlayoutStats::default());
    assert_eq!(
        buffer.push(1, 100, Vec::new()),
        Err(MediaError::Playout("empty media packet"))
    );
    assert_eq!(buffer.push(1, 100, vec![1, 2]), Ok(true));
    assert_eq!(buffer.push(1, 150, vec![3, 4]), Ok(false));
    assert_eq!(buffer.push(2, 100, vec![5, 6]), Ok(true));
    assert_eq!(buffer.push(3, 120, vec![7, 8]), Ok(true));
    assert_eq!(buffer.stats().accepted, 3);
    assert_eq!(buffer.stats().duplicates, 1);
    assert_eq!(buffer.pending_len(), 3);
    assert!(buffer.pop_due(2_659).is_empty());

    let due = buffer.pop_due(2_660);
    assert_eq!(due.len(), 2);
    assert_eq!(due[0].sequence, 1);
    assert_eq!(due[1].sequence, 2);
    assert_eq!(buffer.pending_len(), 1);
    assert_eq!(buffer.stats().played, 2);

    buffer.adapt(200, 50);
    assert_eq!(buffer.target_delay_ms(), 250);
    let rescheduled = buffer.pop_due(2_660);
    assert_eq!(rescheduled.len(), 1);
    assert_eq!(rescheduled[0].sequence, 3);
    assert_eq!(rescheduled[0].playout_at_ms, 370);
    assert_eq!(buffer.pending_len(), 0);
    assert_eq!(buffer.stats().played, 3);
    assert_eq!(buffer.stats().late, 0);

    let mut extreme = PlayoutBuffer::new(u64::MAX, u64::MAX);
    assert_eq!(extreme.target_delay_ms(), u64::MAX);
    assert_eq!(extreme.push(7, u64::MAX, vec![9]), Ok(true));
    let due = extreme.pop_due(u64::MAX);
    assert_eq!(due.len(), 1);
    assert_eq!(due[0].playout_at_ms, u64::MAX);

    let mut windowed = PlayoutBuffer::new(10, 0);
    for sequence in 0..=PLAYOUT_REPLAY_WINDOW {
        assert_eq!(windowed.push(sequence, 0, vec![1]), Ok(true));
    }
    assert_eq!(windowed.push(0, 0, vec![1]), Ok(false));
    assert_eq!(windowed.push(PLAYOUT_REPLAY_WINDOW, 0, vec![1]), Ok(false));
}

#[test]
fn media_keys_frames_size_budget_and_tamper_detection() {
    let ratchet = session_key("phase14-media-ratchet");
    assert!(
        MediaKey::derive(
            ratchet.get(..31).unwrap(),
            MediaClass::PushToTalk,
            MediaDirection::Uplink
        )
        .is_err()
    );
    let uplink_key =
        MediaKey::derive(&ratchet, MediaClass::PushToTalk, MediaDirection::Uplink).unwrap();
    let downlink_key =
        MediaKey::derive(&ratchet, MediaClass::PushToTalk, MediaDirection::Downlink).unwrap();
    let video_key = MediaKey::derive(
        &ratchet,
        MediaClass::OneWayLiveVideo,
        MediaDirection::Uplink,
    )
    .unwrap();
    let uplink = MediaCipher::new(uplink_key, MediaDirection::Uplink);
    let downlink = MediaCipher::new(downlink_key, MediaDirection::Downlink);
    let video = MediaCipher::new(video_key, MediaDirection::Uplink);
    let payload = b"opus ptt frame payload";
    let aad = b"session-1";
    let frame = uplink.seal(7, 1_234, aad, payload).unwrap();
    assert_eq!(frame.sequence, 7);
    assert_eq!(frame.timestamp_ms, 1_234);
    assert_eq!(frame.ciphertext.len(), payload.len());
    assert_eq!(frame.tag.len(), MEDIA_TAG_LEN);
    assert_eq!(MEDIA_TAG_LEN, 16);
    assert_eq!(MEDIA_FRAME_VERSION, 1);
    assert_eq!(MEDIA_FRAME_HEADER_LEN, 9);
    assert_eq!(MEDIA_FRAME_OVERHEAD, MEDIA_FRAME_HEADER_LEN + MEDIA_TAG_LEN);
    assert_eq!(MEDIA_FRAME_OVERHEAD, 25);

    let encoded = frame.encode().unwrap();
    assert_eq!(
        encoded.len(),
        MEDIA_FRAME_HEADER_LEN + payload.len() + MEDIA_TAG_LEN
    );
    let decoded = MediaFrame::decode(&encoded).unwrap();
    assert_eq!(decoded, frame);
    assert_eq!(uplink.open(&decoded, aad).unwrap(), payload);
    assert_eq!(
        uplink.open(&decoded, b"wrong-aad").unwrap_err(),
        MediaError::TamperDetected
    );
    assert_eq!(
        downlink.open(&decoded, aad).unwrap_err(),
        MediaError::TamperDetected
    );
    assert_eq!(
        video.open(&decoded, aad).unwrap_err(),
        MediaError::TamperDetected
    );
    let downlink_frame = downlink.seal(7, 1_234, aad, payload).unwrap();
    assert_eq!(downlink.open(&downlink_frame, aad).unwrap(), payload);
    assert_ne!(downlink_frame, frame);
    let video_frame = video.seal(7, 1_234, aad, payload).unwrap();
    assert_ne!(video_frame, frame);
    let other_sequence = uplink.seal(8, 1_234, aad, payload).unwrap();
    assert_ne!(other_sequence, frame);

    let mut tampered = decoded.clone();
    tampered.tag[0] ^= 0x01;
    assert_eq!(
        uplink.open(&tampered, aad).unwrap_err(),
        MediaError::TamperDetected
    );
    let mut tampered_ciphertext = decoded;
    tampered_ciphertext.ciphertext[0] ^= 0x01;
    assert_eq!(
        uplink.open(&tampered_ciphertext, aad).unwrap_err(),
        MediaError::TamperDetected
    );

    assert!(matches!(
        MediaFrame::decode(&encoded[..MEDIA_FRAME_OVERHEAD - 1]),
        Err(MediaError::InvalidEncoding(_))
    ));
    let mut wrong_version = encoded.clone();
    wrong_version[0] = 2;
    assert!(matches!(
        MediaFrame::decode(&wrong_version),
        Err(MediaError::InvalidEncoding(_))
    ));
    let oversized = vec![0_u8; MAX_MEDIA_FRAME_BYTES + 1];
    assert!(matches!(
        MediaFrame::decode(&oversized),
        Err(MediaError::InvalidEncoding(_))
    ));

    let max_payload = vec![0x55; MAX_MEDIA_FRAME_PAYLOAD];
    let max_frame = uplink.seal(9, 1, aad, &max_payload).unwrap();
    let max_encoded = max_frame.encode().unwrap();
    assert_eq!(max_encoded.len(), MAX_MEDIA_FRAME_BYTES);
    assert_eq!(MediaFrame::decode(&max_encoded).unwrap(), max_frame);
    let too_large = vec![0_u8; MAX_MEDIA_FRAME_PAYLOAD + 1];
    assert_eq!(
        uplink.seal(10, 1, aad, &too_large).unwrap_err(),
        MediaError::FrameTooLarge
    );
    let mut oversized_frame = max_frame;
    oversized_frame.ciphertext.push(0);
    assert_eq!(
        oversized_frame.encode().unwrap_err(),
        MediaError::FrameTooLarge
    );
}

#[test]
fn media_frame_large_aad_fallback_roundtrip() {
    let ratchet = session_key("phase14-media-large-aad");
    let key = MediaKey::derive(&ratchet, MediaClass::PushToTalk, MediaDirection::Uplink).unwrap();
    let cipher = MediaCipher::new(key, MediaDirection::Uplink);
    let payload = payload_bytes(300);
    let aad = payload_bytes(600);
    let frame = cipher.seal(42, 99, &aad, &payload).unwrap();
    let encoded = frame.encode().unwrap();
    let decoded = MediaFrame::decode(&encoded).unwrap();
    assert_eq!(decoded, frame);
    assert_eq!(cipher.open(&decoded, &aad).unwrap(), payload);
    assert_eq!(
        cipher.open(&decoded, b"wrong-aad").unwrap_err(),
        MediaError::TamperDetected
    );
}

#[test]
fn media_bundle_roundtrip_tamper_and_limits() {
    let bundle = sample_bundle();
    bundle.validate().unwrap();
    assert_eq!(bundle.kind, MediaNoteKind::AudioNote);
    assert_eq!(bundle.priority, ParcelPriority::High);
    assert!(bundle.custody);
    assert_eq!(bundle.expiry_ms, 10_000);
    assert_eq!(bundle.transcript.language, "en");
    assert_eq!(bundle.symbols.len(), 4);
    assert_eq!(bundle.decode_payload().unwrap(), payload_bytes(400));
    let encoded = bundle.encode().unwrap();
    let decoded = MediaBundle::decode(&encoded).unwrap();
    assert_eq!(decoded, bundle);
    assert_eq!(decoded.decode_payload().unwrap(), payload_bytes(400));
    assert_eq!(
        MediaBundleId::derive("opus", &payload_bytes(400)).unwrap(),
        bundle.id
    );
    assert_ne!(
        MediaBundleId::derive("opus", &payload_bytes(401)).unwrap(),
        bundle.id
    );
    assert_eq!(bundle.id.as_bytes().len(), 16);

    let mut tampered_integrity = encoded.clone();
    let last = tampered_integrity.len() - 1;
    tampered_integrity[last] ^= 0x01;
    assert_eq!(
        MediaBundle::decode(&tampered_integrity),
        Err(MediaError::TamperDetected)
    );
    let mut tampered_symbol = encoded.clone();
    let symbol_offset = encoded
        .windows(4)
        .position(|window| window == [0, 0, 0, 1])
        .unwrap();
    tampered_symbol[symbol_offset + 4] ^= 0x01;
    assert_eq!(
        MediaBundle::decode(&tampered_symbol),
        Err(MediaError::TamperDetected)
    );
    let mut tampered_domain = encoded.clone();
    tampered_domain[0] ^= 0x01;
    assert!(matches!(
        MediaBundle::decode(&tampered_domain),
        Err(MediaError::InvalidEncoding(_))
    ));
    let mut trailing = encoded.clone();
    trailing.push(0);
    assert!(matches!(
        MediaBundle::decode(&trailing),
        Err(MediaError::InvalidEncoding(_))
    ));
    assert!(matches!(
        MediaBundle::decode(&encoded[..encoded.len() - 1]),
        Err(MediaError::InvalidEncoding(_))
    ));

    let mut tampered_payload = decoded;
    tampered_payload.symbols[0].payload[0] ^= 0x01;
    assert_eq!(
        tampered_payload.decode_payload(),
        Err(MediaError::TamperDetected)
    );

    let transcript = MediaTranscript::new("en", "note").unwrap();
    let transcript_encoded = transcript.encode().unwrap();
    assert_eq!(
        MediaTranscript::decode(&transcript_encoded).unwrap(),
        transcript
    );
    let mut bad_transcript = transcript_encoded.clone();
    bad_transcript.push(0);
    assert!(matches!(
        MediaTranscript::decode(&bad_transcript),
        Err(MediaError::InvalidEncoding(_))
    ));
    assert!(MediaTranscript::new("", "note").is_err());
    assert!(MediaTranscript::new("en", "x".repeat(4_097)).is_err());
    assert!(MediaTranscript::new("x".repeat(33), "note").is_err());
    assert!(MediaTranscript::decode(&[0, 0, 0, 1, 0xff, 0, 0, 0, 0]).is_err());

    let transcript_ok = MediaTranscript::new("en", "ok").unwrap();
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok.clone(),
            Vec::new(),
            &payload_bytes(200),
            128,
            2
        )
        .is_err()
    );
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "av1",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok.clone(),
            vec![0; 16 * 1024 + 1],
            &payload_bytes(200),
            128,
            2
        )
        .is_err()
    );
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "av1",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok.clone(),
            Vec::new(),
            &[],
            128,
            2
        )
        .is_err()
    );
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "av1",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok.clone(),
            Vec::new(),
            &payload_bytes(200),
            64,
            2
        )
        .is_err()
    );
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "av1",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok.clone(),
            Vec::new(),
            &payload_bytes(200),
            128,
            0
        )
        .is_err()
    );
    assert!(
        MediaBundle::from_payload(
            MediaNoteKind::VideoNote,
            "av1",
            1,
            ParcelPriority::Normal,
            0,
            false,
            transcript_ok,
            Vec::new(),
            &payload_bytes(200),
            128,
            1
        )
        .is_err()
    );
}

#[test]
fn envelope_guards_reject_e0_live_media_and_budget_async_parcels() {
    assert_eq!(
        ensure_media_envelope(Envelope::E0, MediaClass::PushToTalk),
        Err(MediaError::LiveMediaAtE0)
    );
    assert_eq!(
        ensure_media_envelope(Envelope::E0, MediaClass::OneWayLiveVideo),
        Err(MediaError::LiveMediaAtE0)
    );
    ensure_media_envelope(Envelope::E0, MediaClass::AsyncNote).unwrap();
    ensure_media_envelope(Envelope::E1, MediaClass::PushToTalk).unwrap();
    ensure_media_envelope(Envelope::E1, MediaClass::OneWayLiveVideo).unwrap();
    assert!(MediaBudget::new(0, 1).is_err());
    assert!(MediaBudget::new(1, 0).is_err());
    assert!(plan_async_parcels(&[], Envelope::E0, MediaBudget::default()).is_err());

    let bundle = sample_bundle();
    let encoded = bundle.encode().unwrap();
    let budget = MediaBudget::new(16, 2 * 1024 * 1024).unwrap();
    let plan = bundle.plan_parcels(Envelope::E0, budget).unwrap();
    assert_eq!(plan.envelope, Envelope::E0);
    assert_eq!(plan.max_payload_per_parcel, E0_MAX_PAYLOAD);
    assert!(plan.parcel_count > 1);
    assert_eq!(plan.payload_bytes, u64::try_from(encoded.len()).unwrap());
    assert_eq!(
        plan.overhead_bytes,
        u64::try_from(plan.parcel_count.saturating_mul(E0_PARCEL_OVERHEAD)).unwrap()
    );
    assert_eq!(
        plan.total_wire_bytes,
        plan.payload_bytes.saturating_add(plan.overhead_bytes)
    );
    assert_eq!(plan.chunks.len(), plan.parcel_count);
    let mut reassembled = Vec::new();
    for chunk in &plan.chunks {
        assert!(!chunk.is_empty());
        assert!(chunk.len() <= E0_MAX_PAYLOAD);
        reassembled.extend_from_slice(chunk);
    }
    assert_eq!(reassembled, encoded);

    let too_few_parcels = MediaBudget::new(plan.parcel_count - 1, u64::MAX).unwrap();
    assert_eq!(
        bundle.plan_parcels(Envelope::E0, too_few_parcels),
        Err(MediaError::FrameTooLarge)
    );
    let too_small_bytes = MediaBudget::new(plan.parcel_count, plan.total_wire_bytes - 1).unwrap();
    assert_eq!(
        bundle.plan_parcels(Envelope::E0, too_small_bytes),
        Err(MediaError::FrameTooLarge)
    );
    let exact_budget = MediaBudget::new(plan.parcel_count, plan.total_wire_bytes).unwrap();
    assert_eq!(
        bundle
            .plan_parcels(Envelope::E0, exact_budget)
            .unwrap()
            .total_wire_bytes,
        plan.total_wire_bytes
    );
    let e1_plan = bundle.plan_parcels(Envelope::E1, budget).unwrap();
    assert_eq!(e1_plan.envelope, Envelope::E1);
    assert_eq!(e1_plan.parcel_count, 1);
    assert_eq!(e1_plan.payload_bytes, plan.payload_bytes);
    assert_eq!(
        e1_plan.total_wire_bytes,
        e1_plan
            .payload_bytes
            .saturating_add(u64::try_from(E0_PARCEL_OVERHEAD).unwrap())
    );
    assert!(e1_plan.total_wire_bytes < plan.total_wire_bytes);
}

#[test]
fn quality_harness_records_voice_and_video_samples() {
    let mut harness = RecordingQualityHarness::new();
    assert!(harness.voice_samples().is_empty());
    assert!(harness.video_samples().is_empty());
    let voice = VoiceQualitySample {
        bitrate_bps: 16_000,
        packet_loss_permille: 20,
        jitter_ms: 35,
        rtt_ms: 2_560,
        plc_used: true,
    };
    let video = VideoQualitySample {
        bitrate_bps: 500_000,
        fps: 2,
        temporal_layers: 3,
        spatial_layers: 2,
        packet_loss_permille: 10,
        rtt_ms: 2_560,
    };
    harness.on_voice_sample(voice);
    harness.on_video_sample(video);
    assert_eq!(harness.voice_samples(), &[voice]);
    assert_eq!(harness.video_samples(), &[video]);
}
