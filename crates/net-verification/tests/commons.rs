// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 24 commons acceptance tests: offline identity, telemetry-disabled
//! operation, zero-relay/zero-gateway two-peer direct session, and virtual-time
//! suite migration.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_alloc,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic commons acceptance fixtures"
)]

use net_auth::TimeConfidence;
use net_crypto::suite::{Suite, SuiteId, SuitePolicy, SuiteRegistry};
use net_crypto::{identity_from_seed, sign, verify};
use net_envelope::{Envelope, TranscriptPolicy};
use net_obs::{
    ExportOutcome, ObservabilityConfig, ObservabilityPipeline, QlogStore, QlogStoreConfig,
    RecordingTransport,
};
use net_transport_proto::{
    AuthPolicy, PathId, Plane, SessionAuthMode, SessionConfig, SessionEngine, SessionPhase,
};

const EXPORTER: [u8; 48] = [0x44; 48];

fn time() -> TimeConfidence {
    TimeConfidence::new(500, 10).unwrap()
}

fn transcript_policy(envelope: Envelope) -> TranscriptPolicy {
    TranscriptPolicy {
        required_envelope: envelope,
        suite_floor: SuiteId::V1,
        allowed_suites: vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    }
}

#[test]
fn offline_identity_create_sign_and_verify_without_network() {
    let keypair = identity_from_seed(&[0x42_u8; 32]).unwrap();
    let message = b"offline identity acceptance message";
    let signature = sign(keypair.secret_key(), message).unwrap();
    verify(keypair.public_key(), message, &signature).unwrap();
    let mut tampered = message.to_vec();
    tampered[0] ^= 1;
    assert!(verify(keypair.public_key(), &tampered, &signature).is_err());
}

#[test]
fn telemetry_disabled_pipeline_full_functional_and_never_sends_external_data() {
    let qlog = QlogStore::new(QlogStoreConfig::new(4_096, 1).unwrap());
    let mut pipeline = ObservabilityPipeline::new(ObservabilityConfig::disabled(), qlog);
    assert!(!pipeline.telemetry_enabled());
    assert_eq!(pipeline.otlp_endpoint(), None);
    pipeline
        .metrics_mut()
        .observe_path("path-direct", 12, 1, 500_000_000);
    let _record = pipeline.log(
        1,
        net_obs::LogLevel::Info,
        "commons",
        "telemetry disabled smoke",
        std::collections::BTreeMap::new(),
    );
    assert_ne!(pipeline.metrics().len(), 0);
    assert_eq!(pipeline.logs().len(), 1);
    let mut transport = RecordingTransport::default();
    let outcome = pipeline.export_otlp(&mut transport).unwrap();
    assert_eq!(outcome, ExportOutcome::Disabled);
    assert_eq!(transport.sends.len(), 0);
    assert!(pipeline.diagnostics_line().contains("telemetry=disabled"));
}

#[test]
fn zero_relay_zero_gateway_two_peer_direct_session_establishes() {
    let peer_a = identity_from_seed(&[0x21_u8; 32]).unwrap();
    let peer_b = identity_from_seed(&[0x22_u8; 32]).unwrap();
    let mut config_a = SessionConfig::new(
        Envelope::E2,
        transcript_policy(Envelope::E2),
        AuthPolicy::default(),
    )
    .unwrap();
    config_a.allowed_planes = vec![Plane::Control, Plane::Blobs];
    let mut config_b = config_a.clone();
    config_b.allowed_planes = vec![Plane::Control, Plane::Blobs];
    let mut engine_a = SessionEngine::new(config_a).unwrap();
    let mut engine_b = SessionEngine::new(config_b).unwrap();

    for engine in [&mut engine_a, &mut engine_b] {
        engine.add_path(PathId::new(1)).unwrap();
        engine
            .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
            .unwrap();
        engine.record_client_flight_bytes(5_000);
        engine.authorize_server_flight(7_219).unwrap();
    }
    engine_a
        .complete_handshake(
            &time(),
            peer_b.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    engine_b
        .complete_handshake(
            &time(),
            peer_a.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    assert_eq!(engine_a.phase(), SessionPhase::Established);
    assert_eq!(engine_b.phase(), SessionPhase::Established);
    assert_eq!(engine_a.peer(), Some(peer_b.public_key()));
    assert_eq!(engine_b.peer(), Some(peer_a.public_key()));
    assert_eq!(engine_a.active_path(), Some(PathId::new(1)));
    assert_eq!(
        engine_a.select_plane(Plane::Control).unwrap(),
        b"quantlinks/control/1"
    );
    assert_eq!(
        engine_b.select_plane(Plane::Blobs).unwrap(),
        b"quantlinks/blobs/1"
    );
}

#[test]
fn virtual_time_suite_migration_keeps_floor_and_deprecation_window() {
    let successor_id = SuiteId::from_u16(2);
    let successor = Suite::simulated_successor(successor_id, "simulated-successor-v2").unwrap();
    assert!(Suite::simulated_successor(SuiteId::V1, "duplicate").is_err());
    assert!(Suite::simulated_successor(SuiteId::from_u16(0), "zero").is_err());
    let mut registry = SuiteRegistry::new();
    registry.register(successor).unwrap();

    let policy = SuitePolicy::new(SuiteId::V1, vec![SuiteId::V1, successor_id]);
    assert_eq!(
        registry
            .select_at(&[SuiteId::V1, successor_id], &policy, 0)
            .unwrap()
            .id(),
        successor_id
    );

    // Deprecate Suite v1 with the default 24-month overlap window; the
    // successor is selected inside and after the window.
    registry.deprecate(SuiteId::V1, 100).unwrap();
    assert_eq!(
        registry
            .select_at(&[SuiteId::V1, successor_id], &policy, 124)
            .unwrap()
            .id(),
        successor_id
    );
    assert!(registry.select_at(&[SuiteId::V1], &policy, 124).is_ok());
    assert!(registry.select_at(&[SuiteId::V1], &policy, 125).is_err());

    // No downgrade below a raised floor even if the peer only offers v1.
    let floor_v2 = SuitePolicy::new(successor_id, vec![]);
    assert!(registry.select_at(&[SuiteId::V1], &floor_v2, 0).is_err());
    assert_eq!(
        registry
            .select_at(&[SuiteId::V1, successor_id], &floor_v2, 200)
            .unwrap()
            .id(),
        successor_id
    );

    // Emergency disable and deprecation windows fail closed for successor.
    registry.deprecate(successor_id, 300).unwrap();
    assert!(registry.select_at(&[successor_id], &floor_v2, 324).is_ok());
    assert!(registry.select_at(&[successor_id], &floor_v2, 325).is_err());
    registry.activate(successor_id).unwrap();
    registry.disable(successor_id).unwrap();
    assert!(registry.select_at(&[successor_id], &floor_v2, 0).is_err());
    assert_eq!(
        registry.state(SuiteId::V1),
        Some(net_crypto::SuiteState::Deprecated)
    );
}

#[test]
fn all_node_roles_boot_offline_from_clean_fixtures() {
    use net_policy::{PolicyBundle, SignedPolicyBundle, SpectrumPolicy};
    use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

    for role in [
        NodeRole::Desktop,
        NodeRole::HeadlessRelay,
        NodeRole::Appliance,
        NodeRole::Ci,
    ] {
        let daemon = Daemon::start(
            DaemonConfig::new(
                role,
                Box::new(MockHostNetwork::new()),
                Box::new(MemoryJournal::new()),
            )
            .with_signing_seed([0x33_u8; 32]),
        )
        .unwrap();
        assert_eq!(daemon.role(), role);
    }

    // FieldRelay runs E0 only and requires a signed spectrum policy bundle;
    // without it startup fails closed, and with it the role boots offline.
    assert!(
        Daemon::start(
            DaemonConfig::new(
                NodeRole::FieldRelay,
                Box::new(MockHostNetwork::new()),
                Box::new(MemoryJournal::new()),
            )
            .with_signing_seed([0x34_u8; 32]),
        )
        .is_err()
    );
    let mut bundle = PolicyBundle::default();
    bundle.bundle_id = String::from("field-spectrum");
    bundle.constraint_class = Some(String::from("high-duty-cycle"));
    bundle.suite_floor = Some(1);
    bundle.spectrum = Some(SpectrumPolicy {
        allowed_bands: Some(vec![String::from("lorawan-us915")]),
        max_duty_cycle_permille: Some(100),
        max_dwell_time_ms: Some(400),
        max_tx_power_dbm: Some(20),
        lbt_required: Some(true),
        max_channel_width_khz: Some(125),
    });
    let key = identity_from_seed(&[0x35_u8; 32]).unwrap();
    let signed = SignedPolicyBundle::sign(bundle, &key).unwrap();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::FieldRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_policy_bundles(vec![signed])
        .with_signing_seed([0x36_u8; 32]),
    )
    .unwrap();
    assert_eq!(daemon.role(), NodeRole::FieldRelay);
}
