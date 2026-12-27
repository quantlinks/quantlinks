// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Table-driven tests for envelopes, cutoffs, budgets, transcripts, and presets.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic envelope tables"
)]

use net_crypto::SuiteId;
use net_envelope::{
    CostScope, Envelope, EnvelopeError, HardCutoff, IntentPreset, MediaMode, NegotiatedTranscript,
    PathProfile, PresetRequest, RoutingProfile, SecurityState, TranscriptPolicy, WireCost,
    baseline_costs, check_budgets, enforce_cutoff, enforce_path_cutoff, parse_baseline,
    select_path_envelope,
};

#[test]
fn envelope_specs_and_path_selection_are_table_driven() {
    let specs = [Envelope::E0, Envelope::E1, Envelope::E2, Envelope::E3].map(Envelope::spec);
    assert_eq!(specs[0].min_bps, 5);
    assert_eq!(specs[0].max_bps, 10_000);
    assert_eq!(specs[1].max_bps, 1_000_000);
    assert_eq!(specs[2].max_bps, 100_000_000);
    assert_eq!(specs[3].max_mtu_bytes, 65_536);
    for spec in specs {
        assert_ne!(spec.transport, "");
        assert_ne!(spec.label, "");
        assert!(spec.min_bps > 0);
    }

    let cases = [
        (5_u64, 10_000_u64, 64_u32, Ok(Envelope::E0)),
        (9_999, 100, 255, Ok(Envelope::E0)),
        (10_000, 5_000, 255, Ok(Envelope::E1)),
        (999_999, 500, 1_200, Ok(Envelope::E1)),
        (1_000_000, 2_000, 1_200, Ok(Envelope::E2)),
        (99_999_999, 20, 1_200, Ok(Envelope::E2)),
        (100_000_000, 19, 1_200, Ok(Envelope::E3)),
        (
            10_000,
            5_001,
            1_200,
            Err(EnvelopeError::HardCutoff(
                "QUIC requires RTT <= 5 s; use a constrained/DTN path profile",
            )),
        ),
        (
            1_000_000_000,
            6_000,
            1_200,
            Err(EnvelopeError::HardCutoff(
                "QUIC requires RTT <= 5 s; use a constrained/DTN path profile",
            )),
        ),
    ];
    for (rate, rtt, mtu, expected) in cases {
        let profile = PathProfile::new(rate, rtt, mtu).unwrap();
        assert_eq!(
            select_path_envelope(&profile),
            expected,
            "rate={rate} rtt={rtt}"
        );
    }
    assert!(matches!(
        PathProfile::new(0, 10, 1200),
        Err(EnvelopeError::InvalidPath(_))
    ));
    assert!(matches!(
        PathProfile::new(1000, 10, 0),
        Err(EnvelopeError::InvalidPath(_))
    ));
    assert_eq!(
        select_path_envelope(&PathProfile {
            link_rate_bps: 0,
            rtt_ms: 0,
            mtu_bytes: 100
        }),
        Err(EnvelopeError::InvalidPath("link rate must be non-zero"))
    );
}

#[test]
fn every_hard_cutoff_is_enforced_per_envelope() {
    let cutoffs = [
        HardCutoff::QuicTransport,
        HardCutoff::DhtDiscovery,
        HardCutoff::PerMessageCapabilityChain,
        HardCutoff::InteractiveMedia,
        HardCutoff::PluginRuntime,
        HardCutoff::TunWorkload,
    ];
    let expected = [
        // E0: all rejected.
        [false, false, false, false, false, false],
        // E1: QUIC allowed, interactive allowed; DHT, per-msg chain, plugin, TUN allowed at E1?
        [true, false, false, true, true, true],
        // E2: everything above allowed.
        [true, true, true, true, true, true],
        // E3: everything allowed.
        [true, true, true, true, true, true],
    ];
    let envelopes = [Envelope::E0, Envelope::E1, Envelope::E2, Envelope::E3];
    for (row, envelope) in envelopes.iter().enumerate() {
        for (col, cutoff) in cutoffs.iter().enumerate() {
            let result = enforce_cutoff(*envelope, *cutoff);
            assert_eq!(
                result.is_ok(),
                expected[row][col],
                "{envelope:?} {cutoff:?}"
            );
            if result.is_err() {
                assert!(matches!(result, Err(EnvelopeError::HardCutoff(_))));
            }
        }
    }
    // Path-level QUIC cutoff rejects slow links regardless of nominal envelope.
    let slow = PathProfile::new(5, 100, 64).unwrap();
    assert!(matches!(
        enforce_path_cutoff(&slow, HardCutoff::QuicTransport),
        Err(EnvelopeError::HardCutoff(_))
    ));
    let high_rtt = PathProfile::new(1_000_000, 6_000, 1200).unwrap();
    assert!(matches!(
        enforce_path_cutoff(&high_rtt, HardCutoff::QuicTransport),
        Err(EnvelopeError::HardCutoff(_))
    ));
    let fiber = PathProfile::new(10_000_000_000, 5, 1200).unwrap();
    assert!(enforce_path_cutoff(&fiber, HardCutoff::DhtDiscovery).is_ok());
}

#[test]
fn wire_budget_baseline_matches_and_fails_on_regression() {
    let baseline_json = include_str!("../budgets/baseline.json");
    let baseline = parse_baseline(baseline_json).unwrap();
    let current = baseline_costs();
    assert_eq!(baseline, current);
    check_budgets(&current, &baseline).unwrap();
    assert!(
        baseline
            .iter()
            .any(|c| c.envelope() == Envelope::E0 && c.scope() == CostScope::PerMessage)
    );
    assert!(
        baseline
            .iter()
            .any(|c| c.envelope() == Envelope::E3 && c.scope() == CostScope::PerFlow)
    );

    let mut regressed_e0 = baseline.clone();
    if let Some(entry) = regressed_e0
        .iter_mut()
        .find(|entry| entry.feature() == "parcel_header")
    {
        *entry = WireCost::new("parcel_header", Envelope::E0, CostScope::PerMessage, 25);
    }
    assert_eq!(
        check_budgets(&regressed_e0, &baseline),
        Err(EnvelopeError::BudgetExceeded {
            feature: "parcel_header".into(),
            envelope: "e0".into(),
            baseline_bytes: 24,
            current_bytes: 25
        })
    );
    let mut regressed_e3 = baseline.clone();
    if let Some(entry) = regressed_e3
        .iter_mut()
        .find(|entry| entry.feature() == "flow_stream_window_bytes")
    {
        *entry = WireCost::new(
            "flow_stream_window_bytes",
            Envelope::E3,
            CostScope::PerFlow,
            16_777_217,
        );
    }
    assert!(matches!(
        check_budgets(&regressed_e3, &baseline),
        Err(EnvelopeError::BudgetExceeded { .. })
    ));
    // New features not in the baseline do not fail unless they replace a baseline key.
    let new_feature = vec![WireCost::new(
        "new_feature",
        Envelope::E0,
        CostScope::PerMessage,
        999,
    )];
    assert!(check_budgets(&new_feature, &baseline).is_ok());

    assert!(matches!(
        parse_baseline("not json"),
        Err(EnvelopeError::Serialization(_))
    ));
    assert!(matches!(
        parse_baseline("[]"),
        Err(EnvelopeError::InvalidBudgetBaseline(_))
    ));
    assert!(matches!(
        parse_baseline(r#"[{"feature":"x","envelope":"e1","scope":"per_message","bytes":1}]"#),
        Err(EnvelopeError::InvalidBudgetBaseline(_))
    ));
}

#[test]
fn transcript_pins_envelope_suite_and_downgrade_state() {
    let policy = TranscriptPolicy {
        required_envelope: Envelope::E2,
        suite_floor: SuiteId::V1,
        allowed_suites: vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    };
    let transcript =
        NegotiatedTranscript::negotiate(Envelope::E2, SuiteId::V1, &policy, false).unwrap();
    assert_eq!(transcript.envelope(), Envelope::E2);
    assert_eq!(transcript.suite(), SuiteId::V1);
    assert_eq!(transcript.suite_floor(), SuiteId::V1);
    assert!(!transcript.is_classical_transport());
    assert_eq!(
        transcript.security_state(),
        SecurityState::FullyPostQuantum {
            envelope: Envelope::E2,
            suite: SuiteId::V1
        }
    );
    transcript.verify_against(&policy).unwrap();

    let encoded = transcript.encode();
    let decoded = NegotiatedTranscript::decode(&encoded).unwrap();
    assert_eq!(decoded, transcript);
    assert!(NegotiatedTranscript::decode(b"bad").is_err());
    assert!(NegotiatedTranscript::decode(&encoded[..encoded.len() - 2]).is_err());

    // Downgrade rejections.
    assert!(matches!(
        NegotiatedTranscript::negotiate(Envelope::E1, SuiteId::V1, &policy, false),
        Err(EnvelopeError::Downgrade(_))
    ));
    assert!(matches!(
        NegotiatedTranscript::negotiate(Envelope::E2, SuiteId::from_u16(0), &policy, false),
        Err(EnvelopeError::Downgrade(_))
    ));
    assert!(matches!(
        NegotiatedTranscript::negotiate(Envelope::E2, SuiteId::V1, &policy, true),
        Err(EnvelopeError::Downgrade(_))
    ));

    let classical_policy = TranscriptPolicy {
        allow_classical_transport_pq: true,
        ..policy.clone()
    };
    let classical =
        NegotiatedTranscript::negotiate(Envelope::E2, SuiteId::V1, &classical_policy, true)
            .unwrap();
    assert_eq!(
        classical.security_state(),
        SecurityState::ClassicalTransportPqEndToEnd {
            envelope: Envelope::E2,
            suite: SuiteId::V1
        }
    );
    classical.verify_against(&classical_policy).unwrap();
    assert!(matches!(
        classical.verify_against(&policy),
        Err(EnvelopeError::Downgrade(_))
    ));

    let stricter_policy = TranscriptPolicy {
        required_envelope: Envelope::E3,
        suite_floor: SuiteId::from_u16(2),
        allowed_suites: vec![SuiteId::from_u16(2)],
        allow_classical_transport_pq: false,
    };
    assert!(matches!(
        transcript.verify_against(&stricter_policy),
        Err(EnvelopeError::Downgrade(_))
    ));
}

#[test]
fn intent_presets_have_statements_and_reject_impossible_combinations() {
    let presets = [
        IntentPreset::FastTransfer,
        IntentPreset::PrivateBrowse,
        IntentPreset::Anonymous,
        IntentPreset::LanMesh,
        IntentPreset::Field,
        IntentPreset::DeepSpace,
    ];
    for preset in presets {
        assert_ne!(preset.key(), "");
        assert_ne!(preset.label_key(), "");
        assert_ne!(preset.protects(), "");
        assert_ne!(preset.exposes(), "");
        let request = PresetRequest::defaults_for(preset, None);
        request
            .validate()
            .unwrap_or_else(|e| panic!("default rejected for {preset:?}: {e}"));
    }

    let ft = |envelope, profile, media, rate| PresetRequest {
        preset: IntentPreset::FastTransfer,
        envelope,
        routing_profile: profile,
        media_mode: media,
        link_rate_bps: rate,
    };
    let mut cases: Vec<(PresetRequest, bool)> = vec![
        (
            ft(
                Envelope::E3,
                RoutingProfile::DirectMultipath,
                MediaMode::None,
                Some(1_000_000_000),
            ),
            true,
        ),
        (
            ft(
                Envelope::E2,
                RoutingProfile::DirectMultipath,
                MediaMode::None,
                None,
            ),
            true,
        ),
        (
            ft(
                Envelope::E0,
                RoutingProfile::DirectMultipath,
                MediaMode::None,
                None,
            ),
            false,
        ),
        (
            ft(
                Envelope::E3,
                RoutingProfile::ConstrainedParcel,
                MediaMode::None,
                None,
            ),
            false,
        ),
        (
            ft(
                Envelope::E3,
                RoutingProfile::DirectMultipath,
                MediaMode::FullDuplex,
                None,
            ),
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Anonymous,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::GarlicMixnet,
                media_mode: MediaMode::None,
                link_rate_bps: Some(1_000_000_000),
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Anonymous,
                envelope: Envelope::E3,
                routing_profile: RoutingProfile::GarlicMixnet,
                media_mode: MediaMode::None,
                link_rate_bps: None,
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Anonymous,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::GarlicMixnet,
                media_mode: MediaMode::OneWayVideo,
                link_rate_bps: None,
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Anonymous,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::GarlicMixnet,
                media_mode: MediaMode::PushToTalk,
                link_rate_bps: None,
            },
            true,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Field,
                envelope: Envelope::E0,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::AsyncNotes,
                link_rate_bps: Some(5),
            },
            true,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Field,
                envelope: Envelope::E0,
                routing_profile: RoutingProfile::DirectMultipath,
                media_mode: MediaMode::AsyncNotes,
                link_rate_bps: Some(5),
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Field,
                envelope: Envelope::E1,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::None,
                link_rate_bps: Some(20_000),
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::Field,
                envelope: Envelope::E0,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::PushToTalk,
                link_rate_bps: Some(5),
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::DeepSpace,
                envelope: Envelope::E1,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::AsyncNotes,
                link_rate_bps: Some(500_000),
            },
            true,
        ),
        (
            PresetRequest {
                preset: IntentPreset::DeepSpace,
                envelope: Envelope::E1,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::FullDuplex,
                link_rate_bps: None,
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::DeepSpace,
                envelope: Envelope::E0,
                routing_profile: RoutingProfile::ConstrainedParcel,
                media_mode: MediaMode::AsyncNotes,
                link_rate_bps: Some(5),
            },
            true,
        ),
        (
            PresetRequest {
                preset: IntentPreset::LanMesh,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::CompactSpanningMesh,
                media_mode: MediaMode::None,
                link_rate_bps: None,
            },
            true,
        ),
        (
            PresetRequest {
                preset: IntentPreset::LanMesh,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::DirectMultipath,
                media_mode: MediaMode::None,
                link_rate_bps: None,
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::PrivateBrowse,
                envelope: Envelope::E1,
                routing_profile: RoutingProfile::DirectMultipath,
                media_mode: MediaMode::None,
                link_rate_bps: None,
            },
            false,
        ),
        (
            PresetRequest {
                preset: IntentPreset::FastTransfer,
                envelope: Envelope::E2,
                routing_profile: RoutingProfile::DirectMultipath,
                media_mode: MediaMode::FullDuplex,
                link_rate_bps: Some(5),
            },
            false,
        ),
    ];
    // Reject full-duplex media at E0 even for non-deep-space presets.
    cases.push((
        PresetRequest {
            preset: IntentPreset::LanMesh,
            envelope: Envelope::E2,
            routing_profile: RoutingProfile::CompactSpanningMesh,
            media_mode: MediaMode::FullDuplex,
            link_rate_bps: Some(5),
        },
        false,
    ));
    for (request, expect_ok) in cases {
        let result = request.validate();
        assert_eq!(result.is_ok(), expect_ok, "{request:?} -> {result:?}");
        if !expect_ok {
            assert!(matches!(
                result,
                Err(EnvelopeError::PresetRejected(_) | EnvelopeError::HardCutoff(_))
            ));
        }
    }
}
