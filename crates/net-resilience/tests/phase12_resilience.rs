// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 12 resilience tests: link adaptation, FEC preference/hook, NACK-only
//! ARQ, erasure coding across failed contacts, make-before-break queueing, and
//! resilience mode selection/reporting with no keepalive in contact windows.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic resilience adaptation and erasure fixtures"
)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;

use net_air::fragment::{FragmentReassembler, fragment_payload};
use net_resilience::{
    CodingRate, FecPolicy, FecPreference, LinkAdapter, LinkObservation, LinkPolicy,
    MakeBeforeBreakQueue, NackMessage, NackOnlyArq, NackRange, NoopTxPowerHook, PathChangePhase,
    PathCharacteristics, ResilienceError, ResilienceFecHook, ResilienceMode, ResilienceModePolicy,
    RetransmissionPolicy, TxPowerPolicyHook, decode_erasure_symbols, encode_erasure_symbols,
    select_and_report, select_resilience_mode, simulate_contact_erasure,
};

struct BoostPower(i16);

impl TxPowerPolicyHook for BoostPower {
    fn adjust_power(&mut self, requested_dbm: i16, _observation: &LinkObservation) -> i16 {
        requested_dbm.saturating_add(self.0)
    }
}

#[test]
fn link_adaptation_uses_snr_ber_frame_size_and_power_hooks() {
    assert!(LinkObservation::new(-401, 0).is_err());
    assert!(LinkObservation::new(601, 0).is_err());
    assert!(LinkObservation::new(0, 1_000_001).is_err());
    let policy = LinkPolicy::default();
    policy.validate().unwrap();
    let adapter = LinkAdapter::new(policy).unwrap();
    assert_eq!(adapter.policy(), policy);
    let mut noop = NoopTxPowerHook;

    let good = LinkObservation::new(150, 10).unwrap();
    let profile = adapter.adapt(&good, &mut noop).unwrap();
    assert_eq!(profile.spreading_factor, 7);
    assert_eq!(profile.bandwidth_khz, 250);
    assert_eq!(profile.coding_rate, CodingRate::FourFifths);
    assert_eq!(profile.coding_rate.denominator(), 5);
    assert_eq!(profile.frame_size_bytes, 255);
    assert_eq!(profile.tx_power_dbm, 14);

    let moderate = LinkObservation::new(75, 500).unwrap();
    let profile = adapter.adapt(&moderate, &mut noop).unwrap();
    assert_eq!(profile.spreading_factor, 9);
    assert_eq!(profile.bandwidth_khz, 125);
    assert_eq!(profile.coding_rate, CodingRate::FourSixths);
    assert_eq!(profile.frame_size_bytes, 192);
    assert_eq!(profile.tx_power_dbm, 17);

    let poor = LinkObservation::new(10, 5_000).unwrap();
    let profile = adapter.adapt(&poor, &mut noop).unwrap();
    assert_eq!(profile.spreading_factor, 10);
    assert_eq!(profile.coding_rate, CodingRate::FourSevenths);
    assert_eq!(profile.frame_size_bytes, 128);
    assert_eq!(profile.tx_power_dbm, 20);

    let very_poor = LinkObservation::new(-50, 50_000).unwrap();
    let profile = adapter.adapt(&very_poor, &mut noop).unwrap();
    assert_eq!(profile.spreading_factor, 12);
    assert_eq!(profile.bandwidth_khz, 62);
    assert_eq!(profile.coding_rate, CodingRate::FourEighths);
    assert_eq!(profile.frame_size_bytes, 64);
    assert_eq!(profile.tx_power_dbm, 22);

    // Policy hook adjusts power and is clamped to policy bounds.
    let mut boost = BoostPower(10);
    let boosted = adapter.adapt(&good, &mut boost).unwrap();
    assert_eq!(boosted.tx_power_dbm, 22);
    let mut boost_high = BoostPower(-30);
    let lowered = adapter.adapt(&good, &mut boost_high).unwrap();
    assert_eq!(lowered.tx_power_dbm, 2);

    // Policy bounds clamp spreading factor/bandwidth/frame/power.
    let clamped_policy = LinkPolicy {
        min_spreading_factor: 7,
        max_spreading_factor: 9,
        max_bandwidth_khz: 125,
        max_frame_size_bytes: 100,
        max_tx_power_dbm: 16,
        min_tx_power_dbm: 5,
    };
    let clamped = LinkAdapter::new(clamped_policy).unwrap();
    let profile = clamped.adapt(&very_poor, &mut noop).unwrap();
    assert_eq!(profile.spreading_factor, 9);
    assert_eq!(profile.bandwidth_khz, 62);
    assert_eq!(profile.frame_size_bytes, 64);
    assert_eq!(profile.tx_power_dbm, 16);
    let mut invalid = clamped_policy;
    invalid.max_spreading_factor = 4;
    assert!(LinkAdapter::new(invalid).is_err());
    let mut invalid = clamped_policy;
    invalid.max_bandwidth_khz = 0;
    assert!(invalid.validate().is_err());
    let mut invalid = clamped_policy;
    invalid.min_tx_power_dbm = 30;
    assert!(invalid.validate().is_err());
}

#[test]
fn fec_preference_and_resilience_hook_integrate_with_air_fragmentation() {
    assert!(ResilienceFecHook::new(FecPreference::Ldpc, 0).is_err());
    assert!(ResilienceFecHook::new(FecPreference::Ldpc, 33).is_err());
    let policy = FecPolicy::default();
    let low = LinkObservation::new(100, 10).unwrap();
    let decision = policy.select(&low, 100).unwrap();
    assert_eq!(decision.preference, FecPreference::Ldpc);
    assert_eq!(decision.parity_ratio_permille, 100);
    let medium = LinkObservation::new(100, 200).unwrap();
    let decision = policy.select(&medium, 100).unwrap();
    assert_eq!(decision.preference, FecPreference::Ldpc);
    assert_eq!(decision.parity_ratio_permille, 200);
    let high = LinkObservation::new(100, 1_000).unwrap();
    let decision = policy.select(&high, 100).unwrap();
    assert_eq!(decision.preference, FecPreference::RaptorQ);
    assert_eq!(decision.parity_ratio_permille, 300);
    let extreme = LinkObservation::new(100, 10_000).unwrap();
    let decision = policy.select(&extreme, 100).unwrap();
    assert_eq!(decision.preference, FecPreference::RaptorQ);
    assert_eq!(decision.parity_ratio_permille, 500);
    let large = policy.select(&low, 4_096).unwrap();
    assert_eq!(large.preference, FecPreference::RaptorQ);
    let mut bad_observation = low;
    bad_observation.ber_ppm = 1_000_001;
    assert!(policy.select(&bad_observation, 100).is_err());

    let mut hook = ResilienceFecHook::new(FecPreference::Ldpc, 2).unwrap();
    assert_eq!(hook.preference(), FecPreference::Ldpc);
    assert_eq!(hook.parity_bytes(), 2);
    let payload = b"fragment-with-parity";
    let fragments = fragment_payload(payload, 64, &mut hook).unwrap();
    assert_eq!(fragments.len(), 1);
    let mut reassembler = FragmentReassembler::new();
    assert_eq!(
        reassembler.add(&fragments[0], &mut hook).unwrap(),
        Some(payload.to_vec())
    );

    // Corrupted parity is rejected by the hook.
    let mut encoded = net_air::fragment::FecHook::encode(&mut hook, 0, payload).unwrap();
    let last = encoded.len() - 1;
    encoded[last] ^= 0xff;
    assert!(matches!(
        net_air::fragment::FecHook::decode(&mut hook, 0, &encoded),
        Err(net_air::AirError::InvalidEncoding(_))
    ));
    assert!(net_air::fragment::FecHook::decode(&mut hook, 0, &[1_u8]).is_err());
}

#[test]
fn nack_only_arq_repairs_gaps_without_retransmit_first() {
    assert!(NackOnlyArq::new(1, 0).is_err());
    let mut arq = NackOnlyArq::new(1, 1).unwrap();
    assert_eq!(arq.expected_start(), 1);
    arq.observe(1);
    arq.observe(2);
    arq.observe(4);
    arq.observe(5);
    assert!(arq.is_received(4));
    assert!(!arq.is_received(3));
    let nack = arq.build_nack().unwrap();
    assert_eq!(nack.ranges, vec![NackRange { start: 3, len: 1 }]);
    let retransmit = arq.on_nack(&nack).unwrap();
    assert_eq!(retransmit, vec![3]);
    assert!(matches!(arq.on_nack(&nack), Err(ResilienceError::Arq(_))));
    arq.observe(3);
    assert!(arq.build_nack().is_none());
    assert!(arq.on_nack(&NackMessage { ranges: Vec::new() }).is_err());
    assert!(
        arq.on_nack(&NackMessage {
            ranges: vec![NackRange { start: 1, len: 0 }]
        })
        .is_err()
    );
    assert!(
        arq.on_nack(&NackMessage {
            ranges: vec![NackRange {
                start: 1,
                len: 2_000
            }]
        })
        .is_err()
    );
    // No missing sequences yet.
    let empty = NackOnlyArq::new(1, 1).unwrap();
    assert!(empty.build_nack().is_none());

    let mut bounded = NackOnlyArq::new(1, 1).unwrap();
    bounded.observe(u64::MAX);
    assert!(!bounded.is_received(u64::MAX));
    assert!(bounded.build_nack().is_none());
    bounded.observe(1);
    bounded.observe(3);
    let bounded_nack = bounded.build_nack().unwrap();
    assert_eq!(bounded_nack.ranges, vec![NackRange { start: 2, len: 1 }]);
}

#[test]
fn erasure_coded_transfer_completes_across_failed_contacts() {
    let payload: Vec<u8> = (0..600_u32)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect();
    let symbols = encode_erasure_symbols(&payload, 128, 10).unwrap();
    assert_eq!(symbols.len(), 10);
    let (recovered, report) = simulate_contact_erasure(&payload, 128, 10, &[1, 4, 6]).unwrap();
    assert_eq!(recovered, payload);
    assert_eq!(report.total_symbols, 10);
    assert_eq!(report.failed_contacts, 3);
    assert_eq!(report.surviving_symbols, 7);
    assert_eq!(report.recovered_bytes, payload.len());

    // A transfer with too few surviving contacts fails cleanly.
    assert!(matches!(
        simulate_contact_erasure(&payload, 128, 10, &[0, 1, 2, 3, 4, 5]),
        Err(ResilienceError::Erasure(_))
    ));
    assert!(encode_erasure_symbols(&payload, 128, 4).is_err());
    assert!(encode_erasure_symbols(&payload, 127, 8).is_err());
    let encoder = net_constrained::FountainEncoder::new(&payload, 128).unwrap();
    let hash = encoder.object_hash();
    assert!(decode_erasure_symbols(&symbols[..2], hash, payload.len(), 128).is_err());
    assert!(decode_erasure_symbols(&symbols, [0_u8; 48], payload.len(), 128).is_err());
}

#[test]
fn make_before_break_queues_frames_for_new_path_before_switch() {
    assert!(MakeBeforeBreakQueue::new(1, 0).is_err());
    let mut queue = MakeBeforeBreakQueue::new(1, 2).unwrap();
    assert_eq!(queue.old_path(), 1);
    assert_eq!(queue.new_path(), None);
    assert_eq!(queue.phase(), PathChangePhase::OldActive);
    assert_eq!(queue.queued_len(), 0);
    assert!(queue.queue_frame(vec![1]).is_err());
    assert!(queue.switch().is_err());
    assert!(queue.prepare_new_path(1).is_err());
    queue.prepare_new_path(2).unwrap();
    assert_eq!(queue.new_path(), Some(2));
    assert_eq!(queue.phase(), PathChangePhase::NewPrepared);
    assert!(queue.prepare_new_path(3).is_err());
    queue.queue_frame(vec![10]).unwrap();
    queue.queue_frame(vec![20]).unwrap();
    assert_eq!(queue.queued_len(), 2);
    assert!(matches!(
        queue.queue_frame(vec![30]),
        Err(ResilienceError::PathChange(_))
    ));
    let drained = queue.switch().unwrap();
    assert_eq!(drained, vec![vec![10], vec![20]]);
    assert_eq!(queue.phase(), PathChangePhase::Switched);
    assert_eq!(queue.queued_len(), 0);
    assert!(queue.queue_frame(vec![40]).is_err());
    assert!(queue.switch().is_err());
}

#[test]
fn resilience_modes_policy_reporting_and_no_keepalive_property() {
    let deep_path = PathCharacteristics {
        rtt_ms: 2_560,
        ber_ppm: 1_000,
        snr_db_x10: 50,
        scheduled_contacts: true,
        intermittent: true,
    };
    assert_eq!(
        select_resilience_mode(&deep_path),
        ResilienceMode::DeepSpace
    );
    let contact_path = PathCharacteristics {
        rtt_ms: 600,
        ber_ppm: 1_000,
        snr_db_x10: 50,
        scheduled_contacts: true,
        intermittent: false,
    };
    assert_eq!(
        select_resilience_mode(&contact_path),
        ResilienceMode::ContactAware
    );
    let best_path = PathCharacteristics {
        rtt_ms: 20,
        ber_ppm: 10,
        snr_db_x10: 150,
        scheduled_contacts: false,
        intermittent: false,
    };
    assert_eq!(
        select_resilience_mode(&best_path),
        ResilienceMode::BestEffort
    );

    let best_policy = ResilienceModePolicy::best_effort();
    assert!(best_policy.keepalive_interval_ms.is_some());
    assert!(best_policy.rtt_bound_timeout_ms.is_some());
    assert_eq!(best_policy.duplicate_control_frames, 1);
    assert_eq!(best_policy.max_reordering_window, 128);
    assert_eq!(
        best_policy.retransmission_policy,
        RetransmissionPolicy::RetransmitFirst
    );
    let contact_policy = ResilienceModePolicy::contact_aware();
    assert!(contact_policy.keepalive_interval_ms.is_none());
    assert!(contact_policy.rtt_bound_timeout_ms.is_none());
    assert!(contact_policy.nack_only_arq);
    assert_eq!(contact_policy.duplicate_control_frames, 2);
    assert_eq!(contact_policy.max_reordering_window, 65_536);
    assert_eq!(
        contact_policy.retransmission_policy,
        RetransmissionPolicy::NackOnly
    );
    let deep_policy = ResilienceModePolicy::deep_space();
    assert!(deep_policy.keepalive_interval_ms.is_none());
    assert!(deep_policy.rtt_bound_timeout_ms.is_none());
    assert_eq!(deep_policy.fec_preference, FecPreference::RaptorQ);
    assert_eq!(deep_policy.max_reordering_window, 1_048_576);
    assert_eq!(deep_policy.duplicate_control_frames, 2);
    assert_eq!(
        deep_policy.retransmission_policy,
        RetransmissionPolicy::NackOnly
    );
    assert_eq!(
        ResilienceModePolicy::for_mode(ResilienceMode::DeepSpace),
        deep_policy
    );

    let observation = LinkObservation::new(75, 500).unwrap();
    let mut noop = NoopTxPowerHook;
    let report = select_and_report(&deep_path, &observation, 5_000, &mut noop).unwrap();
    assert_eq!(report.mode, ResilienceMode::DeepSpace);
    assert_eq!(report.policy, deep_policy);
    assert_eq!(report.fec.preference, FecPreference::RaptorQ);
    assert_eq!(report.link_profile.spreading_factor, 9);
    let report = select_and_report(&contact_path, &observation, 100, &mut noop).unwrap();
    assert_eq!(report.mode, ResilienceMode::ContactAware);
    assert_eq!(report.policy, contact_policy);
    let report = select_and_report(&best_path, &observation, 100, &mut noop).unwrap();
    assert_eq!(report.mode, ResilienceMode::BestEffort);

    // Property loop: contact-aware/deep-space modes never carry keepalive or
    // RTT-bound timers inside contact windows, and never select retransmit-first.
    let mut state = 0x5eed_1234_5678_9abc_u64;
    for _ in 0..500 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let path = PathCharacteristics {
            rtt_ms: state % 10_000,
            ber_ppm: u32::try_from((state >> 16) % 20_000).unwrap(),
            snr_db_x10: i16::try_from((state >> 32) % 800).unwrap_or(0) - 200,
            scheduled_contacts: state & 1 == 0,
            intermittent: state & 2 == 0,
        };
        let mode = select_resilience_mode(&path);
        let policy = ResilienceModePolicy::for_mode(mode);
        if mode == ResilienceMode::ContactAware || mode == ResilienceMode::DeepSpace {
            assert!(policy.keepalive_interval_ms.is_none());
            assert!(policy.rtt_bound_timeout_ms.is_none());
            assert_eq!(policy.retransmission_policy, RetransmissionPolicy::NackOnly);
            assert!(policy.duplicate_control_frames >= 2);
        }
    }
}
