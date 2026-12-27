// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 12 DTN tests: signed contact plans/provenance/reconciliation,
//! DSN/LunaNet import, TAI/UTC/mission time, bundles/custody/earliest routing,
//! deep-space profile, partition authority, and virtual-time blackout simulation.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::cloned_ref_to_slice_refs,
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
    reason = "integration tests assert deterministic DTN contact/bundle fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::vec;
use alloc::vec::Vec;

use net_auth::{DidKey, Lease, RevocationBundle};
use net_crypto::SignatureKeyPair;
use net_crypto::identity_from_seed;
use net_dtn::{
    Bundle, BundleId, BundlePriority, CONTACT_PLAN_VERSION, Contact, ContactPlan, CustodyLedger,
    DeepSpaceProfile, DeliveryStatus, DtnError, LargeReplayWindow, MOON_BER_PPM,
    MOON_BLACKOUT_DAYS, MOON_RTT_MS, MissionClock, ObservedContact, PartitionAuthority,
    PlanProvenance, ReconciliationConfig, SimulationConfig, TaiTime, UtcTime,
    import_dsn_lunanet_contacts, import_dsn_lunanet_plan, reconcile_contact_plan, route_earliest,
    simulate_contact_plan,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn provenance() -> PlanProvenance {
    PlanProvenance::new("dsn-schedule", "mission-control", TaiTime::new(100)).unwrap()
}

fn contact(peer: &DidKey, start: u64, end: u64, delay_ms: u64, cost: u64) -> Contact {
    Contact::new(
        peer.clone(),
        TaiTime::new(start),
        TaiTime::new(end),
        1_000_000,
        5_000_000,
        delay_ms,
        50,
        cost,
        990,
        1_000,
    )
    .unwrap()
}

#[test]
fn contact_plan_signature_version_provenance_and_reconciliation() {
    assert!(PlanProvenance::new("", "authority", TaiTime::new(1)).is_err());
    assert!(PlanProvenance::new("source", "", TaiTime::new(1)).is_err());
    let peer_key = key(10);
    let peer = did(&peer_key);
    assert!(
        Contact::new(
            peer.clone(),
            TaiTime::new(10),
            TaiTime::new(10),
            1,
            1,
            0,
            0,
            0,
            0,
            0
        )
        .is_err()
    );
    assert!(
        Contact::new(
            peer.clone(),
            TaiTime::new(10),
            TaiTime::new(20),
            0,
            1,
            0,
            0,
            0,
            0,
            0
        )
        .is_err()
    );
    assert!(
        Contact::new(
            peer.clone(),
            TaiTime::new(10),
            TaiTime::new(20),
            1,
            1,
            0,
            0,
            0,
            1001,
            0
        )
        .is_err()
    );

    let issuer_key = key(1);
    let contacts = vec![
        contact(&peer, 1_000, 2_000, 2_560, 10),
        contact(&peer, 3_000, 4_000, 2_560, 20),
    ];
    let plan = ContactPlan::sign(&issuer_key, "plan-1", provenance(), contacts.clone()).unwrap();
    plan.verify().unwrap();
    assert_eq!(plan.version(), CONTACT_PLAN_VERSION);
    assert_eq!(plan.plan_id(), "plan-1");
    assert_eq!(plan.provenance().source, "dsn-schedule");
    assert_eq!(plan.provenance().authority, "mission-control");
    assert_eq!(plan.provenance().imported_at, TaiTime::new(100));
    assert_eq!(plan.issuer(), &did(&issuer_key));
    assert_eq!(plan.contacts().len(), 2);
    assert_eq!(plan.contacts_for(&peer).len(), 2);
    assert_eq!(
        plan.active_contact(&peer, TaiTime::new(1_500))
            .unwrap()
            .start,
        TaiTime::new(1_000)
    );
    assert!(plan.active_contact(&peer, TaiTime::new(1_000)).is_none());
    assert!(plan.active_contact(&peer, TaiTime::new(2_500)).is_none());
    assert!(ContactPlan::sign(&issuer_key, "", provenance(), contacts.clone()).is_err());
    assert!(ContactPlan::sign(&issuer_key, "empty", provenance(), Vec::new()).is_err());

    let encoded = plan.encode().unwrap();
    let decoded = ContactPlan::decode(&encoded).unwrap();
    assert_eq!(decoded.plan_id(), plan.plan_id());
    assert_eq!(decoded.contacts(), plan.contacts());
    assert_eq!(decoded.provenance(), plan.provenance());
    let mut tampered = encoded.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    assert!(ContactPlan::decode(&tampered).is_err());
    assert!(matches!(
        ContactPlan::decode(&encoded[..encoded.len() - 1]),
        Err(DtnError::InvalidEncoding(_) | DtnError::SignatureInvalid)
    ));
    let mut trailing = encoded.clone();
    trailing.push(0);
    assert!(ContactPlan::decode(&trailing).is_err());
    // Unsupported version field is rejected.
    let version_offset = b"quantlinks.dtn.contact-plan.v1".len();
    let mut bad_version = encoded.clone();
    bad_version[version_offset..version_offset + 4].copy_from_slice(&2_u32.to_be_bytes());
    assert!(matches!(
        ContactPlan::decode(&bad_version),
        Err(DtnError::PolicyRejected(_))
    ));

    // Reconciliation against observed contacts.
    let observed = vec![ObservedContact {
        peer: peer.clone(),
        start: TaiTime::new(1_000),
        end: TaiTime::new(2_000),
        rate_up_bps: 1_000_000,
        rate_down_bps: 5_000_000,
        delay_ms: 2_600,
        jitter_ms: 50,
        reliability_permille: 990,
    }];
    let report = reconcile_contact_plan(&plan, &observed, ReconciliationConfig::default()).unwrap();
    assert_eq!(report.matched, 1);
    assert_eq!(report.missed_contacts, vec![1]);
    assert!(report.unexpected_observed.is_empty());
    assert_eq!(report.deviations.len(), 1);
    assert!(report.deviations[0].within_tolerance);
    assert!(!report.clean);

    let full_observed = vec![
        observed[0].clone(),
        ObservedContact {
            peer: peer.clone(),
            start: TaiTime::new(3_000),
            end: TaiTime::new(4_000),
            rate_up_bps: 1_000_000,
            rate_down_bps: 5_000_000,
            delay_ms: 2_560,
            jitter_ms: 50,
            reliability_permille: 990,
        },
    ];
    let clean =
        reconcile_contact_plan(&plan, &full_observed, ReconciliationConfig::default()).unwrap();
    assert!(clean.clean);
    assert_eq!(clean.matched, 2);
    assert!(clean.missed_contacts.is_empty());
    assert!(clean.unexpected_observed.is_empty());

    let mut deviated = full_observed.clone();
    deviated[0].delay_ms = 10_000;
    let dirty = reconcile_contact_plan(&plan, &deviated, ReconciliationConfig::default()).unwrap();
    assert!(!dirty.clean);
    assert!(!dirty.deviations[0].within_tolerance);
    let unexpected = vec![ObservedContact {
        peer: did(&key(11)),
        ..observed[0].clone()
    }];
    let mismatch =
        reconcile_contact_plan(&plan, &unexpected, ReconciliationConfig::default()).unwrap();
    assert_eq!(mismatch.matched, 0);
    assert_eq!(mismatch.unexpected_observed, vec![0]);
    assert_eq!(mismatch.missed_contacts, vec![0, 1]);
}

#[test]
fn dsn_lunanet_import_and_time_scales() {
    let peer_key = key(12);
    let peer_did = did(&peer_key).to_did_string();
    let json = alloc::format!(
        r#"[{{"peer":"{peer_did}","start_tai_secs":1000,"end_tai_secs":2000,"rate_up_bps":256000,"rate_down_bps":1000000,"delay_ms":1280,"jitter_ms":50,"cost":5,"reliability_permille":990,"guard_ms":1000}}]"#
    );
    let contacts = import_dsn_lunanet_contacts(&json).unwrap();
    assert_eq!(contacts.len(), 1);
    assert_eq!(contacts[0].peer, did(&peer_key));
    assert_eq!(contacts[0].start, TaiTime::new(1000));
    assert_eq!(contacts[0].rate_up_bps, 256_000);
    assert_eq!(contacts[0].guard_ms, 1_000);
    let issuer = key(13);
    let plan = import_dsn_lunanet_plan(&issuer, "dsn-plan", provenance(), &json).unwrap();
    plan.verify().unwrap();
    assert!(import_dsn_lunanet_contacts("[]").is_err());
    assert!(import_dsn_lunanet_contacts("not json").is_err());
    assert!(import_dsn_lunanet_contacts(
        r#"[{"peer":"not-a-did","start_tai_secs":1,"end_tai_secs":2,"rate_up_bps":1,"rate_down_bps":1,"delay_ms":0,"jitter_ms":0,"cost":0,"reliability_permille":1000}]"#
    )
    .is_err());

    let tai = TaiTime::new(1_000);
    assert_eq!(alloc::format!("{tai}"), "TAI 1000s");
    let utc = tai.to_utc(37).unwrap();
    assert_eq!(utc, UtcTime::new(963));
    assert_eq!(alloc::format!("{utc}"), "UTC 963s");
    assert_eq!(utc.to_tai(37).unwrap(), tai);
    assert!(TaiTime::new(10).to_utc(37).is_err());
    assert!(TaiTime::new(u64::MAX).checked_add(1).is_err());
    let clock = MissionClock::new(TaiTime::new(500));
    assert_eq!(clock.to_tai(250).unwrap(), TaiTime::new(750));
    assert_eq!(clock.from_tai(TaiTime::new(750)).unwrap(), 250);
    assert!(clock.from_tai(TaiTime::new(499)).is_err());
}

#[test]
fn bundle_metadata_custody_transfer_and_earliest_delivery() {
    let source_key = key(20);
    let destination_key = key(21);
    let relay_key = key(22);
    let source = did(&source_key);
    let destination = did(&destination_key);
    let relay = did(&relay_key);
    let payload = vec![0xAB_u8; 100];
    let id = BundleId::derive("phase12", &payload).unwrap();
    let bundle = Bundle::new(
        id,
        source.clone(),
        destination.clone(),
        TaiTime::new(100),
        TaiTime::new(10_000),
        BundlePriority::High,
        true,
        7,
        payload.clone(),
    )
    .unwrap();
    let encoded = bundle.encode().unwrap();
    assert_eq!(Bundle::decode(&encoded).unwrap(), bundle);
    assert!(Bundle::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(Bundle::decode(&trailing).is_err());
    assert!(
        Bundle::new(
            id,
            source.clone(),
            destination.clone(),
            TaiTime::new(100),
            TaiTime::new(100),
            BundlePriority::Normal,
            true,
            1,
            Vec::new(),
        )
        .is_err()
    );
    assert!(
        Bundle::new(
            id,
            source.clone(),
            destination.clone(),
            TaiTime::new(1),
            TaiTime::new(2),
            BundlePriority::Normal,
            true,
            1,
            vec![0_u8; net_dtn::MAX_BUNDLE_PAYLOAD + 1],
        )
        .is_err()
    );
    assert!(bundle.is_expired_at(TaiTime::new(10_000)));
    assert!(!bundle.is_expired_at(TaiTime::new(9_999)));
    assert_eq!(
        BundlePriority::from_u8(BundlePriority::Emergency.to_u8()).unwrap(),
        BundlePriority::Emergency
    );
    assert!(BundlePriority::from_u8(9).is_err());

    // Custody transfer and explicit not-trust marker.
    let mut ledger = CustodyLedger::new();
    assert!(ledger.history(&id).is_empty());
    let first = ledger
        .accept_custody(&bundle, &source, &relay, TaiTime::new(200))
        .unwrap();
    assert!(first.relay_custody_not_trust);
    assert_eq!(first.from, source);
    assert_eq!(first.to, relay);
    let second = ledger
        .accept_custody(&bundle, &relay, &destination, TaiTime::new(300))
        .unwrap();
    assert!(second.relay_custody_not_trust);
    assert_eq!(ledger.history(&id).len(), 2);
    assert!(matches!(
        ledger.accept_custody(&bundle, &relay, &relay, TaiTime::new(400)),
        Err(DtnError::CustodyRejected(_))
    ));
    assert!(matches!(
        ledger.accept_custody(&bundle, &source, &relay, TaiTime::new(10_000)),
        Err(DtnError::BundleExpired)
    ));
    let no_custody = Bundle::new(
        BundleId::from_bytes([9; 16]),
        source.clone(),
        destination.clone(),
        TaiTime::new(1),
        TaiTime::new(100),
        BundlePriority::Normal,
        false,
        2,
        Vec::new(),
    )
    .unwrap();
    assert!(matches!(
        ledger.accept_custody(&no_custody, &source, &relay, TaiTime::new(2)),
        Err(DtnError::CustodyRejected(_))
    ));

    // Earliest-delivery routing toward the bundle destination only.
    let issuer_key = key(23);
    let unrelated = did(&key(24));
    let plan = ContactPlan::sign(
        &issuer_key,
        "route-plan",
        provenance(),
        vec![
            Contact::new(
                destination.clone(),
                TaiTime::new(100),
                TaiTime::new(200),
                1_000,
                1_000,
                10,
                0,
                20,
                1_000,
                0,
            )
            .unwrap(),
            Contact::new(
                unrelated.clone(),
                TaiTime::new(90),
                TaiTime::new(200),
                1_000,
                1_000,
                5_000,
                0,
                10,
                1_000,
                0,
            )
            .unwrap(),
            Contact::new(
                destination.clone(),
                TaiTime::new(110),
                TaiTime::new(200),
                1_000,
                1_000,
                5_000,
                0,
                10,
                1_000,
                0,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    let decision = route_earliest(&plan, &bundle, TaiTime::new(0)).unwrap();
    assert_eq!(decision.next_hop, destination);
    assert_eq!(decision.contact_index, 0);
    assert_eq!(decision.transmit_start, TaiTime::new(100));
    assert_eq!(decision.arrival, TaiTime::new(102));
    assert_eq!(decision.cost, 20);
    let unrelated_only = ContactPlan::sign(
        &issuer_key,
        "unrelated-plan",
        provenance(),
        vec![
            Contact::new(
                unrelated,
                TaiTime::new(90),
                TaiTime::new(200),
                1_000,
                1_000,
                5_000,
                0,
                10,
                1_000,
                0,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    assert!(matches!(
        route_earliest(&unrelated_only, &bundle, TaiTime::new(0)),
        Err(DtnError::NoRoute)
    ));
    assert!(matches!(
        route_earliest(&plan, &bundle, TaiTime::new(10_000)),
        Err(DtnError::BundleExpired)
    ));
    let expired_bundle = Bundle::new(
        BundleId::from_bytes([8; 16]),
        source,
        destination,
        TaiTime::new(0),
        TaiTime::new(95),
        BundlePriority::Normal,
        false,
        3,
        vec![0_u8; 100],
    )
    .unwrap();
    assert!(matches!(
        route_earliest(&plan, &expired_bundle, TaiTime::new(0)),
        Err(DtnError::NoRoute)
    ));
}

#[test]
fn deep_space_profile_replay_window_and_partition_authority() {
    let profile = DeepSpaceProfile::moon_reference();
    profile.validate().unwrap();
    assert_eq!(profile.rtt_ms, MOON_RTT_MS);
    assert_eq!(profile.ber_ppm, MOON_BER_PPM);
    assert_eq!(profile.blackout_days, MOON_BLACKOUT_DAYS);
    assert_eq!(profile.blackout_secs(), 14 * 24 * 3_600);
    let peer = did(&key(30));
    let good = Contact::new(
        peer.clone(),
        TaiTime::new(1),
        TaiTime::new(2),
        500_000,
        5_000_000,
        0,
        0,
        0,
        1000,
        0,
    )
    .unwrap();
    assert!(profile.contact_fits(&good));
    let bad = Contact::new(
        peer.clone(),
        TaiTime::new(1),
        TaiTime::new(2),
        10,
        10,
        0,
        0,
        0,
        1000,
        0,
    )
    .unwrap();
    assert!(!profile.contact_fits(&bad));
    let mut invalid = profile;
    invalid.down_min_bps = 0;
    assert!(invalid.validate().is_err());

    assert!(LargeReplayWindow::new(0).is_err());
    let mut window = LargeReplayWindow::new(1_024).unwrap();
    assert!(window.is_empty());
    assert_eq!(window.highest(), None);
    window.observe(1).unwrap();
    window.observe(500).unwrap();
    window.observe(1_000).unwrap();
    assert_eq!(window.highest(), Some(1_000));
    assert_eq!(window.len(), 3);
    assert!(matches!(
        window.observe(500),
        Err(DtnError::ReplayRejected(_))
    ));
    window.observe(2_000).unwrap();
    assert!(matches!(
        window.observe(1),
        Err(DtnError::ReplayRejected(_))
    ));
    assert!(window.observe(2_000).is_err());
    assert!(window.len() <= 1_025);

    let issuer_key = key(31);
    let issuer = did(&issuer_key);
    let untrusted_key = key(32);
    let mut authority = PartitionAuthority::new(issuer.clone(), 1_024, 60).unwrap();
    assert_eq!(authority.revocation_epoch(), 0);
    let lease = Lease::new(Some(100), 200).unwrap();
    authority
        .check_lease(&lease, TaiTime::new(150), 10)
        .unwrap();
    assert!(matches!(
        authority.check_lease(&lease, TaiTime::new(50), 10),
        Err(DtnError::LeaseRejected(_))
    ));
    assert!(matches!(
        authority.check_lease(&lease, TaiTime::new(210), 10),
        Err(DtnError::LeaseRejected(_))
    ));
    authority.check_lease(&lease, TaiTime::new(195), 5).unwrap();
    // Skew above configured maximum is bounded to 60s.
    assert!(matches!(
        authority.check_lease(&lease, TaiTime::new(250), 1_000),
        Err(DtnError::LeaseRejected(_))
    ));

    let token_id = net_auth::revocation::token_id_from_bytes(b"phase12-token").unwrap();
    let revocation = RevocationBundle::issue(&issuer_key, 1, 150, vec![token_id]).unwrap();
    authority
        .apply_revocation_bundle(&revocation, TaiTime::new(160), 5)
        .unwrap();
    assert_eq!(authority.revocation_epoch(), 1);
    assert!(authority.is_revoked(&token_id));
    assert!(matches!(
        authority.apply_revocation_bundle(&revocation, TaiTime::new(161), 5),
        Err(DtnError::RevocationRejected(_))
    ));
    let untrusted_bundle = RevocationBundle::issue(&untrusted_key, 2, 160, vec![]).unwrap();
    assert!(matches!(
        authority.apply_revocation_bundle(&untrusted_bundle, TaiTime::new(161), 5),
        Err(DtnError::RevocationRejected(_))
    ));
    authority.observe_sequence(10).unwrap();
    assert!(authority.observe_sequence(10).is_err());
}

#[test]
fn deep_space_simulator_14_day_blackout_clock_skew_and_non_expiry() {
    let issuer_key = key(40);
    let destination_key = key(41);
    let source_key = key(42);
    let destination = did(&destination_key);
    let source = did(&source_key);
    let issuer = did(&issuer_key);
    let blackout_start = 1_000_u64;
    let blackout_end = blackout_start + 14 * 24 * 3_600;
    let start = 0_u64;
    let end = blackout_end + 5_000;
    let pre_contact = contact(&destination, 100, 200, 1_280, 1);
    let blackout_contact = contact(
        &destination,
        blackout_start + 100,
        blackout_start + 1_100,
        1_280,
        2,
    );
    let post_contact = contact(
        &destination,
        blackout_end + 100,
        blackout_end + 2_000,
        1_280,
        3,
    );
    let plan = ContactPlan::sign(
        &issuer_key,
        "moon-plan",
        provenance(),
        vec![pre_contact, blackout_contact, post_contact],
    )
    .unwrap();
    let delivered_payload = vec![0x5A_u8; 200];
    let delivered_bundle = Bundle::new(
        BundleId::derive("deliver-after-blackout", &delivered_payload).unwrap(),
        source.clone(),
        destination.clone(),
        TaiTime::new(500),
        TaiTime::new(blackout_end + 3_000),
        BundlePriority::High,
        true,
        1,
        delivered_payload,
    )
    .unwrap();
    let expired_payload = vec![0x11_u8; 10];
    let expired_bundle = Bundle::new(
        BundleId::derive("expire-during-blackout", &expired_payload).unwrap(),
        source.clone(),
        destination.clone(),
        TaiTime::new(500),
        TaiTime::new(blackout_start + 86_400),
        BundlePriority::Normal,
        false,
        2,
        expired_payload,
    )
    .unwrap();
    let config = SimulationConfig::new(
        TaiTime::new(start),
        TaiTime::new(end),
        TaiTime::new(blackout_start),
        TaiTime::new(blackout_end),
        0,
        30,
        0x1234,
    )
    .unwrap();
    let mut authority = PartitionAuthority::new(issuer, 1_024, 60).unwrap();
    let mut leases = BTreeMap::new();
    leases.insert(
        delivered_bundle.id,
        Lease::new(Some(0), blackout_end + 4_000).unwrap(),
    );
    let report = simulate_contact_plan(
        &plan,
        &[delivered_bundle.clone(), expired_bundle.clone()],
        &config,
        &mut authority,
        &leases,
    )
    .unwrap();
    assert_eq!(report.deliveries.len(), 2);
    let delivered = &report.deliveries[0];
    assert_eq!(delivered.status, DeliveryStatus::Delivered);
    let delivered_at = delivered.delivered_at.unwrap();
    assert!(delivered_at.secs() >= blackout_end + 100);
    assert!(delivered_at.secs() <= blackout_end + 2_000);
    assert_eq!(delivered.attempts, 1);
    let expired = &report.deliveries[1];
    assert_eq!(expired.status, DeliveryStatus::Expired);
    assert_eq!(expired.delivered_at, None);
    assert!(report.contacts_skipped_blackout >= 1);
    assert_eq!(report.contacts_used, 1);
    assert_eq!(report.authority_checks, 1);
    assert_eq!(report.frames_corrupted, 0);
    assert!(report.elapsed_tai.secs() >= blackout_end);
    assert_eq!(report.blackout_start, TaiTime::new(blackout_start));
    assert_eq!(report.blackout_end, TaiTime::new(blackout_end));
    assert_eq!(report.clock_skew_secs, 30);

    // Lease rejection at delivery time is reported.
    let mut bad_leases = BTreeMap::new();
    bad_leases.insert(delivered_bundle.id, Lease::new(Some(0), 1_000).unwrap());
    let mut authority2 = PartitionAuthority::new(did(&issuer_key), 1_024, 60).unwrap();
    let report = simulate_contact_plan(
        &plan,
        &[delivered_bundle.clone()],
        &config,
        &mut authority2,
        &bad_leases,
    )
    .unwrap();
    assert_eq!(report.deliveries[0].status, DeliveryStatus::LeaseRejected);
    assert_eq!(report.deliveries[0].delivered_at, None);

    // BER corruption prevents delivery while preserving non-expiry semantics.
    let corrupt_config = SimulationConfig::new(
        TaiTime::new(start),
        TaiTime::new(blackout_end + 2_500),
        TaiTime::new(blackout_start),
        TaiTime::new(blackout_end),
        1_000_000,
        30,
        0x5678,
    )
    .unwrap();
    let mut authority3 = PartitionAuthority::new(did(&issuer_key), 1_024, 60).unwrap();
    let report = simulate_contact_plan(
        &plan,
        &[delivered_bundle],
        &corrupt_config,
        &mut authority3,
        &BTreeMap::new(),
    )
    .unwrap();
    assert_eq!(report.deliveries[0].status, DeliveryStatus::NoRoute);
    assert!(report.frames_corrupted >= 1);
    assert!(
        SimulationConfig::new(
            TaiTime::new(10),
            TaiTime::new(5),
            TaiTime::new(1),
            TaiTime::new(2),
            0,
            0,
            1
        )
        .is_err()
    );
    assert!(
        SimulationConfig::new(
            TaiTime::new(0),
            TaiTime::new(10),
            TaiTime::new(20),
            TaiTime::new(30),
            0,
            0,
            1
        )
        .is_err()
    );
}
