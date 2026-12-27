// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 11 airtime/regulatory tests: `PolicyBundle` profiles, ledger budget and
//! duty-cycle refusals, rolling windows, snapshots/persistence, emergency stop,
//! CSMA/LBT backoff, fragmentation/FEC hooks, and virtual-time airtime gate.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic regulatory and airtime fixtures"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_air::{
    AirBudgetBaseline, AirController, AirDutyCycleHook, AirError, AirNodeId, AirtimeLedger,
    AirtimeModel, AuditEvent, EnergyMetrics, EnergyModel, FRAGMENT_HEADER_LEN, FecHook, Fragment,
    FragmentReassembler, InMemoryLedgerPersistence, InterfaceId, LbtConfig, LbtController,
    LbtDecision, LbtState, LedgerConfig, LedgerSnapshot, MIN_FIVE_BPS_100KIB_MS, MIN_LINK_RATE_BPS,
    PassthroughFec, RegulatoryProfile, TransmitRequest, check_airtime_gate, fragment_payload,
    simulate_airtime_gate,
};
use net_constrained::{DagNodeId, DutyCycleHook};
use net_policy::{PolicyBundle, SpectrumPolicy};

fn spectrum(
    bands: Vec<&str>,
    power: i16,
    duty: u16,
    dwell: u32,
    lbt: bool,
    width: u32,
) -> SpectrumPolicy {
    SpectrumPolicy {
        allowed_bands: Some(bands.into_iter().map(String::from).collect()),
        max_duty_cycle_permille: Some(duty),
        max_dwell_time_ms: Some(dwell),
        max_tx_power_dbm: Some(power),
        lbt_required: Some(lbt),
        max_channel_width_khz: Some(width),
    }
}

fn bundle(policy: SpectrumPolicy) -> PolicyBundle {
    PolicyBundle {
        version: 1,
        bundle_id: String::from("phase11-test"),
        constraint_class: Some(String::from("test")),
        spectrum: Some(policy),
        ..PolicyBundle::default()
    }
}

fn request(band: &str, bytes: usize, lbt: bool) -> TransmitRequest {
    TransmitRequest {
        node: AirNodeId::from_u64(7),
        interface: InterfaceId::new(1),
        channel: 3,
        band: String::from(band),
        channel_width_khz: 125,
        tx_power_dbm: 17,
        frame_bytes: bytes,
        lbt_clear: lbt,
    }
}

#[test]
fn policy_bundle_constrains_every_regulatory_field_without_code_changes() {
    let first = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-x", "band-y"],
        17,
        250,
        5_000,
        true,
        200,
    )))
    .unwrap();
    assert!(first.allows_band("band-x"));
    assert!(first.allows_band("band-y"));
    assert!(!first.allows_band("band-z"));
    assert_eq!(first.max_tx_power_dbm(), 17);
    assert_eq!(first.max_duty_cycle_permille(), 250);
    assert_eq!(first.max_dwell_time_ms(), 5_000);
    assert!(first.lbt_required());
    assert_eq!(first.max_channel_width_khz(), 200);
    assert_eq!(first.allowed_bands().len(), 2);

    // Changing policy data changes the profile with no code branches.
    let second = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-q"],
        5,
        1000,
        1_500,
        false,
        50,
    )))
    .unwrap();
    assert!(second.allows_band("band-q"));
    assert!(!second.allows_band("band-x"));
    assert_eq!(second.max_tx_power_dbm(), 5);
    assert_eq!(second.max_duty_cycle_permille(), 1000);
    assert_eq!(second.max_dwell_time_ms(), 1_500);
    assert!(!second.lbt_required());
    assert_eq!(second.max_channel_width_khz(), 50);

    // Reference policy bundle parses with all fields constrained.
    let reference = net_policy::reference_bundle("high-duty-cycle").unwrap();
    let reference_profile = RegulatoryProfile::from_policy(&reference).unwrap();
    assert_eq!(reference_profile.max_duty_cycle_permille(), 100);
    assert!(reference_profile.lbt_required());

    // Missing spectrum or fields fail closed.
    let no_spectrum = PolicyBundle {
        version: 1,
        bundle_id: String::from("no-spectrum"),
        ..PolicyBundle::default()
    };
    assert!(matches!(
        RegulatoryProfile::from_policy(&no_spectrum),
        Err(AirError::PolicyRejected(_))
    ));
    let mut missing_power = bundle(spectrum(vec!["band-x"], 17, 250, 5_000, true, 200));
    missing_power.spectrum.as_mut().unwrap().max_tx_power_dbm = None;
    assert!(matches!(
        RegulatoryProfile::from_policy(&missing_power),
        Err(AirError::PolicyRejected(_))
    ));
    let mut empty_bands = bundle(spectrum(vec!["band-x"], 17, 250, 5_000, true, 200));
    empty_bands.spectrum.as_mut().unwrap().allowed_bands = Some(Vec::new());
    assert!(matches!(
        RegulatoryProfile::from_policy(&empty_bands),
        Err(AirError::PolicyRejected(_))
    ));

    // Request validation produces typed regulatory errors.
    let profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-x"],
        17,
        250,
        5_000,
        true,
        125,
    )))
    .unwrap();
    profile
        .validate_request(&request("band-x", 10, true))
        .unwrap();
    assert_eq!(
        profile.validate_request(&request("band-z", 10, true)),
        Err(AirError::BandNotAllowed)
    );
    let mut wide = request("band-x", 10, true);
    wide.channel_width_khz = 126;
    assert_eq!(
        profile.validate_request(&wide),
        Err(AirError::ChannelWidthExceeded)
    );
    wide.channel_width_khz = 0;
    assert_eq!(
        profile.validate_request(&wide),
        Err(AirError::ChannelWidthExceeded)
    );
    let mut strong = request("band-x", 10, true);
    strong.tx_power_dbm = 18;
    assert_eq!(
        profile.validate_request(&strong),
        Err(AirError::TxPowerExceeded)
    );
    assert_eq!(
        profile.validate_request(&request("band-x", 10, false)),
        Err(AirError::LbtRequired)
    );
    let no_lbt = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-x"],
        17,
        250,
        5_000,
        false,
        125,
    )))
    .unwrap();
    no_lbt
        .validate_request(&request("band-x", 10, false))
        .unwrap();
}

#[test]
fn ledger_predicts_cost_and_refuses_over_budget_or_over_duty_plans() {
    assert!(AirtimeModel::new(0).is_err());
    assert!(EnergyModel::new(0, 1).is_err());
    assert!(EnergyModel::new(1, 0).is_err());
    let model = AirtimeModel::new(10_000).unwrap();
    assert_eq!(model.airtime_ms(1).unwrap(), 1);
    assert_eq!(model.airtime_ms(100).unwrap(), 80);
    assert_eq!(model.airtime_ms(0).unwrap(), 0);
    let five_bps = AirtimeModel::new(MIN_LINK_RATE_BPS).unwrap();
    assert_eq!(five_bps.airtime_ms(1).unwrap(), 1_600);
    assert_eq!(five_bps.airtime_ms(255).unwrap(), 408_000);
    assert_eq!(five_bps.airtime_ms_u64(100 * 1024).unwrap(), 163_840_000);
    assert!(five_bps.airtime_ms_u64(100 * 1024).unwrap() >= MIN_FIVE_BPS_100KIB_MS);

    let profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-a"],
        20,
        100,
        5_000,
        true,
        125,
    )))
    .unwrap();
    let energy = EnergyModel::new(100, 50).unwrap();
    let config = LedgerConfig::new(10_000, Some(300), 255).unwrap();
    assert!(LedgerConfig::new(0, None, 255).is_err());
    assert!(LedgerConfig::new(10, Some(0), 255).is_err());
    assert!(LedgerConfig::new(10, None, 0).is_err());
    let mut ledger = AirtimeLedger::new(profile, model, energy, config);
    assert_eq!(ledger.sequence(), 0);
    assert_eq!(ledger.metrics(), EnergyMetrics::default());

    let plan = ledger.predict(&request("band-a", 100, true), 0).unwrap();
    assert_eq!(plan.airtime_ms, 80);
    assert_eq!(plan.energy_uj, 8_000);
    assert_eq!(plan.duty_cycle_after_permille, 8);
    let receipt = ledger.record(&plan, 0).unwrap();
    assert_eq!(receipt.sequence, 1);
    assert_eq!(ledger.sequence(), 1);
    assert_eq!(ledger.metrics().transmitted_bytes, 100);
    assert_eq!(ledger.metrics().transmitted_airtime_ms, 80);
    assert_eq!(ledger.metrics().tx_energy_uj, 8_000);
    assert_eq!(ledger.duty_cycle_permille(&plan.key, 0), 8);
    assert_eq!(ledger.used_bytes(&plan.key, 0), 100);

    ledger.transmit(&request("band-a", 100, true), 1).unwrap();
    ledger.transmit(&request("band-a", 100, true), 2).unwrap();
    // 400 bytes would exceed the 300-byte window budget.
    assert_eq!(
        ledger.predict(&request("band-a", 100, true), 3),
        Err(AirError::TxBudgetExceeded)
    );
    // Frame larger than MTU and zero-length frames are rejected.
    assert_eq!(
        ledger.predict(&request("band-a", 256, true), 3),
        Err(AirError::FrameTooLarge)
    );
    assert_eq!(
        ledger.predict(&request("band-a", 0, true), 3),
        Err(AirError::FrameTooLarge)
    );
    // Regulatory refusal happens before ledger mutation.
    assert_eq!(
        ledger.predict(&request("band-z", 100, true), 3),
        Err(AirError::BandNotAllowed)
    );
    assert_eq!(
        ledger.predict(&request("band-a", 100, false), 3),
        Err(AirError::LbtRequired)
    );
    assert_eq!(ledger.sequence(), 3);

    // Duty-cycle refusal: window 10s, 10 permille => 100ms allowance.
    let tight_profile =
        RegulatoryProfile::from_policy(&bundle(spectrum(vec!["band-a"], 20, 10, 5_000, true, 125)))
            .unwrap();
    let mut duty_ledger = AirtimeLedger::new(
        tight_profile,
        model,
        energy,
        LedgerConfig::new(10_000, None, 255).unwrap(),
    );
    duty_ledger
        .transmit(&request("band-a", 100, true), 0)
        .unwrap();
    assert_eq!(
        duty_ledger.predict(&request("band-a", 100, true), 1),
        Err(AirError::DutyCycleExceeded)
    );

    // Dwell-time refusal: 255 bytes at 1000 bps = 2040ms > 1000ms dwell.
    let dwell_profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-a"],
        20,
        1000,
        1_000,
        false,
        125,
    )))
    .unwrap();
    let slow_model = AirtimeModel::new(1_000).unwrap();
    let slow_ledger = AirtimeLedger::new(
        dwell_profile,
        slow_model,
        energy,
        LedgerConfig::new(10_000, None, 255).unwrap(),
    );
    assert_eq!(
        slow_ledger.predict(&request("band-a", 255, false), 0),
        Err(AirError::DwellTimeExceeded)
    );
    // Delivery metrics / energy per delivered byte.
    let mut metrics_ledger = AirtimeLedger::new(
        RegulatoryProfile::from_policy(&bundle(spectrum(
            vec!["band-a"],
            20,
            1000,
            5_000,
            false,
            125,
        )))
        .unwrap(),
        model,
        energy,
        LedgerConfig::default(),
    );
    metrics_ledger
        .transmit(&request("band-a", 100, false), 0)
        .unwrap();
    metrics_ledger.record_delivery(50, 100).unwrap();
    assert_eq!(metrics_ledger.metrics().delivered_bytes, 50);
    assert_eq!(metrics_ledger.metrics().rx_energy_uj, 5_000);
    assert_eq!(metrics_ledger.metrics().total_energy_uj(), 13_000);
    assert_eq!(
        metrics_ledger.metrics().energy_per_delivered_byte_uj(),
        Some(260)
    );
    assert_eq!(
        metrics_ledger.metrics().airtime_per_delivered_byte_ms(),
        Some(1)
    );
    assert!(metrics_ledger.record_delivery(0, 10).is_err());
    assert_eq!(
        EnergyMetrics::default().energy_per_delivered_byte_uj(),
        None
    );
}

#[test]
fn rolling_window_expiry_snapshots_and_persistence_hooks() {
    let profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-a"],
        20,
        500,
        5_000,
        false,
        125,
    )))
    .unwrap();
    let config = LedgerConfig::new(1_000, Some(1_000), 255).unwrap();
    let mut ledger = AirtimeLedger::new(
        profile,
        AirtimeModel::new(10_000).unwrap(),
        EnergyModel::new(100, 50).unwrap(),
        config,
    );
    let req = request("band-a", 100, false);
    let key = req.key();
    ledger.transmit(&req, 0).unwrap();
    assert_eq!(ledger.used_airtime_ms(&key, 0), 80);
    assert_eq!(ledger.used_airtime_ms(&key, 999), 80);
    assert_eq!(ledger.used_airtime_ms(&key, 1_000), 0);
    assert_eq!(ledger.used_bytes(&key, 1_000), 0);
    assert_eq!(ledger.duty_cycle_permille(&key, 0), 80);

    ledger.transmit(&req, 1_000).unwrap();
    let snapshot = ledger.snapshot();
    let encoded = snapshot.encode().unwrap();
    let decoded = LedgerSnapshot::decode(&encoded).unwrap();
    assert_eq!(decoded, snapshot);
    assert!(LedgerSnapshot::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut bad_magic = encoded.clone();
    bad_magic[0] ^= 0xff;
    assert!(LedgerSnapshot::decode(&bad_magic).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(LedgerSnapshot::decode(&trailing).is_err());

    let mut hook = InMemoryLedgerPersistence::new();
    assert!(!ledger.restore(&mut hook).unwrap());
    ledger.persist(&mut hook).unwrap();
    assert!(hook.stored_bytes().is_some());
    let mut restored = AirtimeLedger::new(
        ledger.profile().clone(),
        ledger.airtime_model(),
        ledger.energy_model(),
        ledger.config(),
    );
    assert!(restored.restore(&mut hook).unwrap());
    assert_eq!(restored.snapshot(), snapshot);
    assert_eq!(restored.sequence(), 2);
    assert_eq!(restored.metrics().transmitted_bytes, 200);
    assert_eq!(restored.used_airtime_ms(&key, 1_500), 80);
    assert_eq!(restored.duty_cycle_permille(&key, 1_500), 80);

    // Restoring a snapshot with too many records fails.
    let mut huge = LedgerSnapshot::default();
    huge.records = vec![
        net_air::LedgerRecord {
            key,
            at_ms: 0,
            airtime_ms: 1,
            bytes: 1,
            energy_uj: 1,
        };
        net_air::MAX_SNAPSHOT_RECORDS + 1
    ];
    assert!(matches!(
        restored.restore_snapshot(huge),
        Err(AirError::InvalidEncoding(_))
    ));
}

#[test]
fn emergency_stop_clears_queue_but_preserves_ledger_audit() {
    let profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-a"],
        20,
        1000,
        5_000,
        false,
        125,
    )))
    .unwrap();
    let ledger = AirtimeLedger::new(
        profile,
        AirtimeModel::new(10_000).unwrap(),
        EnergyModel::new(100, 50).unwrap(),
        LedgerConfig::default(),
    );
    let mut controller = AirController::new(ledger, 2).unwrap();
    assert!(
        AirController::new(
            AirtimeLedger::new(
                RegulatoryProfile::from_policy(&bundle(spectrum(
                    vec!["band-a"],
                    20,
                    1000,
                    5_000,
                    false,
                    125
                )))
                .unwrap(),
                AirtimeModel::new(10_000).unwrap(),
                EnergyModel::new(100, 50).unwrap(),
                LedgerConfig::default(),
            ),
            0
        )
        .is_err()
    );
    controller
        .enqueue(request("band-a", 100, false), 0)
        .unwrap();
    controller
        .enqueue(request("band-a", 100, false), 1)
        .unwrap();
    assert_eq!(controller.queue_len(), 2);
    assert_eq!(
        controller.enqueue(request("band-a", 100, false), 2),
        Err(AirError::QueueFull)
    );
    let receipt = controller.transmit_next(10).unwrap().unwrap();
    assert_eq!(receipt.sequence, 1);
    let before_stop = controller.ledger_snapshot();
    let dropped = controller.emergency_stop(20);
    assert_eq!(dropped, 1);
    assert_eq!(controller.queue_len(), 0);
    assert_eq!(controller.ledger_snapshot(), before_stop);
    assert!(controller.transmit_next(30).unwrap().is_none());
    let events = controller.audit_events();
    assert!(matches!(events[0], AuditEvent::Enqueued { at_ms: 0, .. }));
    assert!(matches!(events[1], AuditEvent::Enqueued { at_ms: 1, .. }));
    assert!(matches!(
        events[2],
        AuditEvent::Transmitted {
            at_ms: 10,
            sequence: 1
        }
    ));
    assert!(matches!(
        events[3],
        AuditEvent::EmergencyStop {
            at_ms: 20,
            dropped: 1
        }
    ));

    // Refusal is audited without mutating the ledger.
    let mut bad = request("band-a", 100, false);
    bad.tx_power_dbm = 30;
    controller.enqueue(bad, 40).unwrap();
    assert_eq!(controller.transmit_next(41), Err(AirError::TxPowerExceeded));
    assert_eq!(controller.ledger_snapshot(), before_stop);
    assert!(matches!(
        controller.audit_events().last(),
        Some(AuditEvent::Refused {
            at_ms: 41,
            error: AirError::TxPowerExceeded
        })
    ));
}

#[test]
fn csma_lbt_backoff_and_retry_state() {
    assert!(LbtConfig::new(0, 10, 1).is_err());
    assert!(LbtConfig::new(10, 5, 1).is_err());
    let config = LbtConfig::new(10, 100, 2).unwrap();
    let mut lbt = LbtController::new(config);
    assert_eq!(lbt.state(), LbtState::Idle);
    assert_eq!(lbt.retries(), 0);
    assert_eq!(lbt.evaluate(0, false, 0), LbtDecision::Transmit);
    assert_eq!(lbt.state(), LbtState::Ready);
    lbt.confirm_transmit();
    assert_eq!(lbt.state(), LbtState::Idle);

    // Busy channel schedules deterministic backoff and defers until deadline.
    let decision = lbt.evaluate(100, true, 0);
    let LbtDecision::Defer { until_ms } = decision else {
        panic!("expected defer");
    };
    assert!(until_ms > 100 && until_ms <= 200);
    assert_eq!(lbt.retries(), 1);
    assert!(matches!(lbt.state(), LbtState::Backoff { retry: 1, .. }));
    assert_eq!(
        lbt.evaluate(until_ms - 1, false, 0),
        LbtDecision::Defer { until_ms }
    );
    assert_eq!(lbt.evaluate(until_ms, false, 0), LbtDecision::Transmit);
    lbt.confirm_transmit();

    // Repeated busy observations exhaust max_retries.
    let mut exhausted = LbtController::new(config);
    let first = exhausted.evaluate(0, true, 1);
    assert!(matches!(first, LbtDecision::Defer { .. }));
    let second = exhausted.evaluate(1, true, 1);
    assert!(matches!(second, LbtDecision::Defer { .. }));
    let third = exhausted.evaluate(2, true, 1);
    assert_eq!(third, LbtDecision::Failed { retries: 2 });
    assert_eq!(exhausted.state(), LbtState::Failed);
    assert_eq!(
        exhausted.evaluate(1_000, false, 0),
        LbtDecision::Failed { retries: 2 }
    );
    exhausted.reset();
    assert_eq!(exhausted.state(), LbtState::Idle);
    assert_eq!(exhausted.retries(), 0);
    let failure = exhausted.on_transmit_failure(50, 7);
    assert!(matches!(failure, LbtDecision::Defer { until_ms } if until_ms > 50));
}

struct XorFec {
    encoded: usize,
    decoded: usize,
}

impl FecHook for XorFec {
    fn encode(&mut self, fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        self.encoded += 1;
        let mask = u8::try_from(fragment_index % 251).unwrap();
        Ok(payload.iter().map(|byte| *byte ^ mask).collect())
    }

    fn decode(&mut self, fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        self.decoded += 1;
        let mask = u8::try_from(fragment_index % 251).unwrap();
        Ok(payload.iter().map(|byte| *byte ^ mask).collect())
    }
}

#[test]
fn fragmentation_to_mtu_with_fec_hooks_and_reassembly() {
    assert!(fragment_payload(&[1, 2, 3], FRAGMENT_HEADER_LEN, &mut PassthroughFec).is_err());
    assert!(fragment_payload(&[1, 2, 3], 0, &mut PassthroughFec).is_err());
    let payload: Vec<u8> = (0..100_u32)
        .map(|index| u8::try_from(index % 251).unwrap())
        .collect();
    let mut fec = XorFec {
        encoded: 0,
        decoded: 0,
    };
    let fragments = fragment_payload(&payload, 32, &mut fec).unwrap();
    assert_eq!(fragments.len(), 5);
    assert_eq!(fec.encoded, 5);
    for wire in &fragments {
        assert!(wire.len() <= 32);
        let parsed = Fragment::decode(wire).unwrap();
        assert_eq!(parsed.total, 5);
    }
    assert!(Fragment::decode(&fragments[0][..FRAGMENT_HEADER_LEN - 1]).is_err());
    let mut bad_index = fragments[0].clone();
    bad_index[0..4].copy_from_slice(&99_u32.to_be_bytes());
    assert!(Fragment::decode(&bad_index).is_err());

    let mut reassembler = FragmentReassembler::new();
    let mut out = None;
    for wire in fragments.iter().rev() {
        let result = reassembler.add(wire, &mut fec).unwrap();
        if result.is_some() {
            out = result;
        }
    }
    assert_eq!(fec.decoded, 5);
    assert_eq!(out.unwrap(), payload);
    assert!(matches!(
        reassembler.add(&fragments[0], &mut fec),
        Err(AirError::FragmentInvalid(_))
    ));

    // Out-of-order partial reassembly returns None until complete.
    let mut partial = FragmentReassembler::new();
    assert!(partial.add(&fragments[0], &mut fec).unwrap().is_none());
    assert!(partial.add(&fragments[1], &mut fec).unwrap().is_none());
    // Inconsistent total rejected.
    let mut other_total = Fragment::decode(&fragments[2]).unwrap();
    other_total.total = 9;
    assert!(matches!(
        partial.add(&other_total.encode().unwrap(), &mut fec),
        Err(AirError::FragmentInvalid(_))
    ));
    // Duplicate fragment rejected.
    assert!(matches!(
        partial.add(&fragments[0], &mut fec),
        Err(AirError::FragmentInvalid(_))
    ));

    // Empty payload is one empty fragment and reassembles empty.
    let empty_fragments = fragment_payload(&[], 32, &mut PassthroughFec).unwrap();
    assert_eq!(empty_fragments.len(), 1);
    let mut empty_reassembler = FragmentReassembler::new();
    assert_eq!(
        empty_reassembler
            .add(&empty_fragments[0], &mut PassthroughFec)
            .unwrap(),
        Some(Vec::new())
    );
    // FEC expansion beyond MTU is refused.
    struct ExpandingFec;
    impl FecHook for ExpandingFec {
        fn encode(&mut self, _index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
            let mut out = payload.to_vec();
            out.push(0);
            Ok(out)
        }
        fn decode(&mut self, _index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
            Ok(payload.to_vec())
        }
    }
    assert!(matches!(
        fragment_payload(&[1; 30], 32, &mut ExpandingFec),
        Err(AirError::FragmentInvalid(_))
    ));
}

#[test]
fn virtual_time_airtime_gate_duty_hook_and_baseline_regressions() {
    let baseline_json = include_str!("../budgets/baseline.json");
    let baseline = AirBudgetBaseline::from_json(baseline_json).unwrap();
    baseline.check_compiled().unwrap();
    assert_eq!(baseline.max_e0_frame_bytes, 255);
    assert_eq!(baseline.max_e0_overhead_bytes, 24);
    assert_eq!(baseline.max_e0_schc_header_bytes, 6);
    assert_eq!(baseline.max_e0_raptorq_symbol_id_bytes, 4);
    assert_eq!(baseline.min_link_rate_bps, 5);
    let mut regressed = baseline;
    regressed.max_e0_overhead_bytes = 23;
    assert!(matches!(
        regressed.check_compiled(),
        Err(AirError::SimulatorAssertion(_))
    ));
    assert!(matches!(
        AirBudgetBaseline::from_json("not json"),
        Err(AirError::InvalidConfig(_))
    ));

    let report = check_airtime_gate().unwrap();
    assert!(report.transmissions > 0);
    assert!(report.transmitted_bytes > 0);
    assert!(report.transmitted_bytes <= baseline.max_e0_message_budget_bytes);
    assert!(report.airtime_ms > 0);
    assert!(report.duty_cycle_compliant);
    assert!(report.byte_budget_compliant);
    assert!(report.max_duty_cycle_permille_observed <= report.duty_cycle_limit_permille);
    assert_eq!(report.duty_cycle_limit_permille, 100);
    assert_eq!(report.five_bps_feasibility_ms_100kib, 163_840_000);
    assert!(report.five_bps_feasibility_ms_100kib >= MIN_FIVE_BPS_100KIB_MS);

    // Policy data changes drive the gate; missing spectrum/power fails closed.
    let high_duty = bundle(spectrum(vec!["band-a"], 20, 100, 4_000, true, 125));
    simulate_airtime_gate(&high_duty, &baseline).unwrap();
    let too_loose = bundle(spectrum(vec!["band-a"], 20, 500, 4_000, true, 125));
    assert!(matches!(
        simulate_airtime_gate(&too_loose, &baseline),
        Err(AirError::SimulatorAssertion(_))
    ));
    let no_power = PolicyBundle {
        version: 1,
        bundle_id: String::from("no-power"),
        spectrum: Some(SpectrumPolicy {
            allowed_bands: Some(vec![String::from("band-a")]),
            max_duty_cycle_permille: Some(100),
            max_dwell_time_ms: Some(4_000),
            max_tx_power_dbm: None,
            lbt_required: Some(true),
            max_channel_width_khz: Some(125),
        }),
        ..PolicyBundle::default()
    };
    assert!(matches!(
        simulate_airtime_gate(&no_power, &baseline),
        Err(AirError::PolicyRejected(_))
    ));

    // Constrained-plane DutyCycleHook adapter uses the ledger.
    let hook_profile = RegulatoryProfile::from_policy(&bundle(spectrum(
        vec!["band-a"],
        20,
        1000,
        5_000,
        false,
        125,
    )))
    .unwrap();
    let hook_ledger = AirtimeLedger::new(
        hook_profile,
        AirtimeModel::new(10_000).unwrap(),
        EnergyModel::new(100, 50).unwrap(),
        LedgerConfig::new(10_000, Some(150), 255).unwrap(),
    );
    let mut hook = AirDutyCycleHook::new(hook_ledger, "band-a", InterfaceId::new(1), 0, 125, 20);
    let node = DagNodeId::from_u32(4);
    assert!(hook.allow_transmission(node, 100, 0));
    assert!(!hook.allow_transmission(node, 100, 1));
    assert_eq!(hook.ledger().sequence(), 1);
    assert_eq!(hook.ledger().metrics().transmitted_bytes, 100);
}
