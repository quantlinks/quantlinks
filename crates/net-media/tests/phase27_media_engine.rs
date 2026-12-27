// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 27 media engine tests: portable codec golden round-trips, tamper and
//! output bounds, capture/playback adapters, MOS/quality estimates, and E0
//! live-media refusal.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::integer_division_remainder_used,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic media codec/capture fixtures"
)]

extern crate alloc;

use alloc::vec::Vec;

use net_envelope::Envelope;
use net_media::{
    AudioCapture, AudioPlayback, CodecEngine, CodecKind, MediaBudget, MediaClass, MediaError,
    PortableCodec, PortableCodecKind, QualityHarness, RecordingQualityHarness, VideoQualitySample,
    VirtualMicrophone, VirtualSpeaker, VoiceQualitySample, ensure_media_envelope,
    plan_async_parcels,
};

#[test]
fn portable_codecs_roundtrip_golden_samples_and_reject_tamper() {
    let audio: Vec<u8> = (0..320_u16)
        .map(|index| u8::try_from((index.wrapping_mul(17) + 9) % 256).unwrap())
        .collect();
    let video: Vec<u8> = (0..1024_u16)
        .map(|index| u8::try_from((index.wrapping_mul(29) + 3) % 251).unwrap())
        .collect();
    for (kind, sample) in [
        (PortableCodecKind::Opus, audio.as_slice()),
        (PortableCodecKind::Av1, video.as_slice()),
        (PortableCodecKind::Vp9, video.as_slice()),
    ] {
        let mut codec = PortableCodec::new(kind);
        assert_eq!(codec.kind(), kind);
        assert_eq!(codec.descriptor().id, kind.id());
        assert_eq!(codec.descriptor().kind, kind.media_kind());
        assert_eq!(codec.overhead_bytes(), net_media::PORTABLE_CODEC_OVERHEAD);
        let encoded = codec.encode(sample, 4096).unwrap();
        assert_ne!(encoded, sample);
        assert_eq!(
            encoded.len(),
            sample.len() + net_media::PORTABLE_CODEC_OVERHEAD
        );
        let decoded = codec.decode(&encoded, sample.len()).unwrap();
        assert_eq!(decoded, sample);
        assert!(
            encoded
                .get(11..11 + sample.len())
                .is_some_and(|body| body != sample)
        );
        // Size limit is enforced before allocation.
        assert_eq!(codec.encode(sample, 16), Err(MediaError::FrameTooLarge));
        assert_eq!(
            codec.decode(&encoded, sample.len() - 1),
            Err(MediaError::FrameTooLarge)
        );
        // Tamper on body/checksum/tag is detected.
        let mut tampered = encoded.clone();
        let position = tampered.len() / 2;
        tampered[position] ^= 0x01;
        assert!(matches!(
            codec.decode(&tampered, sample.len()),
            Err(MediaError::TamperDetected | MediaError::InvalidEncoding(_))
        ));
        let mut wrong = encoded.clone();
        wrong[0] ^= 1;
        assert!(matches!(
            codec.decode(&wrong, sample.len()),
            Err(MediaError::TamperDetected | MediaError::InvalidEncoding(_))
        ));
        let concealed = codec.conceal_loss(sample, sample.len()).unwrap();
        assert_eq!(concealed, sample);
    }
    // Different logical codecs reject each other's frames.
    let mut opus = PortableCodec::from_id("opus").unwrap();
    let mut vp9 = PortableCodec::from_id("vp9").unwrap();
    let encoded = opus.encode(b"payload", 64).unwrap();
    assert!(vp9.decode(&encoded, 64).is_err());
    assert!(PortableCodec::from_id("mp3").is_err());
    assert_eq!(
        PortableCodec::from_id("av1").unwrap().descriptor().kind,
        CodecKind::Video
    );
    assert!(opus.encode(&[], 64).is_err());
}

#[test]
fn virtual_capture_playback_and_ptt_flow() {
    let mut mic = VirtualMicrophone::new(2, 16).unwrap();
    assert!(!mic.is_active());
    assert!(mic.read_pcm(8).is_err());
    mic.start().unwrap();
    assert!(mic.is_active());
    let first = mic.read_pcm(8).unwrap();
    assert_eq!(first.len(), 8);
    let mut codec = PortableCodec::from_id("opus").unwrap();
    let encoded = codec
        .encode(
            &first
                .iter()
                .flat_map(|s| s.to_le_bytes())
                .collect::<Vec<u8>>(),
            64,
        )
        .unwrap();
    let decoded = codec.decode(&encoded, 64).unwrap();
    assert_eq!(decoded.len(), 16);
    let second = mic.read_pcm(16).unwrap();
    assert_eq!(second.len(), 16);
    assert_eq!(mic.frames_remaining(), 0);
    assert!(mic.read_pcm(8).is_err());
    mic.stop().unwrap();
    assert!(!mic.is_active());

    let mut speaker = VirtualSpeaker::new();
    assert!(speaker.write_pcm(&first).is_err());
    assert_eq!(speaker.rejected_writes(), 1);
    speaker.start().unwrap();
    assert!(speaker.is_active());
    speaker.write_pcm(&first).unwrap();
    speaker.write_pcm(&second).unwrap();
    assert_eq!(speaker.samples().len(), 24);
    speaker.stop().unwrap();
    assert!(speaker.write_pcm(&first).is_err());
    assert!(mic.read_pcm(0).is_err());
}

#[test]
fn mos_estimates_and_quality_hooks_are_deterministic_and_monotonic() {
    let clean = VoiceQualitySample {
        bitrate_bps: 16_000,
        packet_loss_permille: 0,
        jitter_ms: 0,
        rtt_ms: 0,
        plc_used: true,
    }
    .estimate_mos();
    let lossy = VoiceQualitySample {
        packet_loss_permille: 100,
        jitter_ms: 80,
        rtt_ms: 2_560,
        ..VoiceQualitySample {
            bitrate_bps: 8_000,
            packet_loss_permille: 100,
            jitter_ms: 80,
            rtt_ms: 2_560,
            plc_used: false,
        }
    }
    .estimate_mos();
    assert!(clean.mos_x100 <= 450 && clean.mos_x100 >= 400);
    assert!(lossy.mos_x100 < clean.mos_x100);
    assert!(lossy.mos_x100 >= 100);
    assert_eq!(lossy.one_way_rtt_ms, 1_280);
    let concealed = VoiceQualitySample {
        packet_loss_permille: 100,
        plc_used: true,
        ..clean_sample()
    }
    .estimate_mos();
    let unconcealed = VoiceQualitySample {
        packet_loss_permille: 100,
        plc_used: false,
        ..clean_sample()
    }
    .estimate_mos();
    assert!(concealed.mos_x100 > unconcealed.mos_x100);
    assert!(concealed.concealment_applied);
    assert_eq!(concealed.effective_loss_permille, 75);

    let low_video = VideoQualitySample {
        bitrate_bps: 100_000,
        fps: 1,
        temporal_layers: 1,
        spatial_layers: 1,
        packet_loss_permille: 100,
        rtt_ms: 2_000,
    }
    .estimate_quality_score();
    let high_video = VideoQualitySample {
        bitrate_bps: 1_000_000,
        fps: 5,
        temporal_layers: 3,
        spatial_layers: 3,
        packet_loss_permille: 0,
        rtt_ms: 0,
    }
    .estimate_quality_score();
    assert!(low_video < high_video);
    assert_eq!(high_video, 100);

    let mut harness = RecordingQualityHarness::new();
    assert!(harness.average_mos_x100().is_err());
    harness.on_voice_sample(clean_sample());
    harness.on_voice_sample(VoiceQualitySample {
        packet_loss_permille: 50,
        jitter_ms: 40,
        ..clean_sample()
    });
    let average = harness.average_mos_x100().unwrap();
    assert!((350..450).contains(&average));
    assert_eq!(harness.voice_samples().len(), 2);
}

const fn clean_sample() -> VoiceQualitySample {
    VoiceQualitySample {
        bitrate_bps: 16_000,
        packet_loss_permille: 0,
        jitter_ms: 0,
        rtt_ms: 0,
        plc_used: true,
    }
}

#[test]
fn e0_live_media_refused_while_async_notes_plan_parcels() {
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
    ensure_media_envelope(Envelope::E2, MediaClass::OneWayLiveVideo).unwrap();
    let budget = MediaBudget::new(8, 16_384).unwrap();
    let plan = plan_async_parcels(&[0x5A; 100], Envelope::E0, budget).unwrap();
    assert_eq!(plan.parcel_count, 1);
    assert_eq!(plan.chunks.len(), 1);
    assert!(plan.total_wire_bytes > 100);
}
