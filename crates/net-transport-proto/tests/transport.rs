// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic sans-io transport tests, qlog snapshots, and 0-RTT guards.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic sans-io fixtures"
)]

use net_auth::{
    Capability, Delegation, DidKey, InvocationBinding, Lease, RevocationState, TimeConfidence,
};
use net_crypto::identity::identity_from_seed;
use net_crypto::{SignatureKeyPair, SuiteId};
use net_envelope::{Envelope, TranscriptPolicy};
use net_transport_proto::{
    AuthPolicy, CongestionAlgorithm, ControlFrame, PathId, Plane, SessionAuthMode, SessionConfig,
    SessionEngine, SessionPhase, TransportError, TransportTuning, ZeroRttOperation,
    negotiate_versions,
};

const EXPORTER: [u8; 48] = [0x44; 48];

fn identity(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn time() -> TimeConfidence {
    TimeConfidence::new(500, 10).unwrap()
}

fn test_nonce(label: &str) -> [u8; 16] {
    let digest = net_crypto::hash::sha384(label.as_bytes()).unwrap();
    digest.get(..16).unwrap().try_into().unwrap()
}

fn transcript_policy(envelope: Envelope) -> TranscriptPolicy {
    TranscriptPolicy {
        required_envelope: envelope,
        suite_floor: SuiteId::V1,
        allowed_suites: vec![SuiteId::V1],
        allow_classical_transport_pq: false,
    }
}

fn make_engine(envelope: Envelope) -> SessionEngine {
    let mut config =
        SessionConfig::new(envelope, transcript_policy(envelope), AuthPolicy::default()).unwrap();
    config.allowed_planes = vec![Plane::Control, Plane::Blobs];
    SessionEngine::new(config).unwrap()
}

fn established_engine() -> SessionEngine {
    let session = identity(2);
    let mut engine = make_engine(Envelope::E2);
    engine.add_path(PathId::new(1)).unwrap();
    engine
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    engine.record_client_flight_bytes(5_000);
    engine.authorize_server_flight(7_219).unwrap();
    engine
        .complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    engine
}

fn make_invocation(
    session: &SignatureKeyPair,
    exporter: [u8; 48],
    _now: &TimeConfidence,
) -> (InvocationBinding, Vec<Delegation>) {
    let owner = identity(1);
    let lease = Lease::new(Some(100), 2_000).unwrap();
    let root = Delegation::issue(
        &owner,
        did(session),
        did(&owner),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        lease,
        None,
    )
    .unwrap();
    let leaf = root
        .attenuate(
            &identity(2),
            did(session),
            vec![Capability::MsgSend {
                room: "lobby".into(),
            }],
            Lease::new(Some(100), 1_500).unwrap(),
        )
        .unwrap();
    let invocation = InvocationBinding::sign(
        &leaf,
        session,
        Capability::MsgSend {
            room: "lobby".into(),
        },
        exporter,
        Lease::new(Some(100), 1_000).unwrap(),
    )
    .unwrap();
    (invocation, vec![root, leaf])
}

fn revocations() -> RevocationState {
    RevocationState::new()
}

#[test]
fn alpn_separates_six_planes_and_policy_filters_them() {
    let mut seen = std::collections::BTreeSet::new();
    for plane in Plane::ALL {
        let alpn = plane.alpn();
        assert!(seen.insert(alpn));
        assert_eq!(Plane::from_alpn(alpn).unwrap(), plane);
    }
    assert_eq!(seen.len(), 6);
    assert!(matches!(
        Plane::from_alpn(b"h3"),
        Err(TransportError::InvalidEncoding(_))
    ));
    let mut engine = make_engine(Envelope::E2);
    assert_eq!(
        engine.select_plane(Plane::Control).unwrap(),
        b"quantlinks/control/1"
    );
    assert_eq!(
        engine.select_plane(Plane::Blobs).unwrap(),
        b"quantlinks/blobs/1"
    );
    assert_eq!(
        engine.select_plane(Plane::Chat),
        Err(TransportError::PlaneNotAllowed)
    );
    assert_eq!(
        engine.select_plane(Plane::Web),
        Err(TransportError::PlaneNotAllowed)
    );
}

#[test]
fn handshake_negotiates_version_authenticates_and_enforces_anti_amplification() {
    let session = identity(2);
    let mut engine = make_engine(Envelope::E2);
    engine.add_path(PathId::new(1)).unwrap();
    let plan = engine
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    assert_eq!(plan.version, 1);
    assert_eq!(plan.pq_auth_material_bytes, 7_219);
    assert_eq!(engine.phase(), SessionPhase::Handshaking);

    // With only 1000 client bytes, a 7219-byte server flight exceeds 3x budget.
    assert_eq!(
        engine.authorize_server_flight(7_219),
        Err(TransportError::AntiAmplificationBlocked)
    );
    engine.record_client_flight_bytes(5_000);
    engine.authorize_server_flight(7_219).unwrap();
    assert_eq!(
        engine.authorize_server_flight(7_782),
        Err(TransportError::AntiAmplificationBlocked)
    );

    engine
        .complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    assert_eq!(engine.phase(), SessionPhase::Established);
    assert_eq!(engine.version(), Some(1));
    assert_eq!(engine.peer(), Some(session.public_key()));
    assert_eq!(engine.active_path(), Some(PathId::new(1)));
    assert_eq!(engine.transcript().unwrap().suite(), SuiteId::V1);

    // Replaying complete_handshake or starting another handshake is invalid.
    assert!(matches!(
        engine.complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false
        ),
        Err(TransportError::InvalidState(_))
    ));
    assert!(matches!(
        engine.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey),
        Err(TransportError::InvalidState(_))
    ));
}

#[test]
fn handshake_rejects_version_floor_envelope_auth_and_time_failures() {
    assert_eq!(
        negotiate_versions(1, 1, 2, 3),
        Err(TransportError::VersionMismatch)
    );
    assert_eq!(
        negotiate_versions(2, 3, 1, 1),
        Err(TransportError::VersionMismatch)
    );
    assert_eq!(negotiate_versions(1, 3, 1, 2).unwrap(), 2);
    assert!(matches!(
        negotiate_versions(2, 1, 1, 1),
        Err(TransportError::InvalidPolicy(_))
    ));

    let mut e1 = make_engine(Envelope::E1);
    e1.add_path(PathId::new(1)).unwrap();
    assert_eq!(
        e1.begin_handshake(&time(), 2, 3, SessionAuthMode::RawPublicKey),
        Err(TransportError::VersionMismatch)
    );
    assert_eq!(
        e1.begin_handshake(
            &TimeConfidence::new(500, 100).unwrap(),
            1,
            1,
            SessionAuthMode::RawPublicKey
        ),
        Err(TransportError::TimeConfidenceInsufficient)
    );
    assert_eq!(e1.phase(), SessionPhase::Closed);

    // Suite floor / allowed suite rejection.
    let session = identity(2);
    let mut e2 = make_engine(Envelope::E2);
    e2.add_path(PathId::new(1)).unwrap();
    e2.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    assert_eq!(
        e2.complete_handshake(
            &TimeConfidence::new(500, 100).unwrap(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false
        ),
        Err(TransportError::TimeConfidenceInsufficient)
    );
    assert_eq!(
        e2.complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::from_u16(0),
            EXPORTER,
            false
        ),
        Err(TransportError::SuiteFloorRejected)
    );
    assert_eq!(
        e2.complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            true
        ),
        Err(TransportError::SuiteFloorRejected)
    );

    // E0 rejects handshake invocation.
    let mut e0 = make_engine(Envelope::E0);
    assert_eq!(
        e0.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey),
        Err(TransportError::NoHandshakeAtE0)
    );

    // Envelope below policy requirement.
    let config = SessionConfig::new(
        Envelope::E1,
        transcript_policy(Envelope::E2),
        AuthPolicy::default(),
    )
    .unwrap();
    let mut below = SessionEngine::new(config).unwrap();
    assert_eq!(
        below.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey),
        Err(TransportError::EnvelopeNotAllowed(
            "envelope below transcript policy requirement"
        ))
    );

    // Auth mode restriction and constrained auth hooks.
    let mut auth_policy = AuthPolicy::new(vec![SessionAuthMode::RawPublicKey]).unwrap();
    auth_policy.constrained_profile = true;
    auth_policy.prefer_resumption = true;
    auth_policy.max_chain_bytes = Some(512);
    auth_policy.certificate_compression = true;
    let config =
        SessionConfig::new(Envelope::E1, transcript_policy(Envelope::E1), auth_policy).unwrap();
    assert!(config.tuning.constrained);
    let mut e1b = SessionEngine::new(config).unwrap();
    e1b.add_path(PathId::new(1)).unwrap();
    assert_eq!(
        e1b.begin_handshake(&time(), 1, 1, SessionAuthMode::SelfSignedX509),
        Err(TransportError::AuthModeNotAllowed)
    );
    let plan = e1b
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    assert!(plan.prefer_resumption);
    assert!(plan.certificate_compression);
}

#[test]
fn constrained_capability_chain_cap_is_enforced() {
    let session = identity(2);
    let mut auth_policy = AuthPolicy::new(vec![SessionAuthMode::RawPublicKey]).unwrap();
    auth_policy.constrained_profile = true;
    auth_policy.max_chain_bytes = Some(8);
    let config =
        SessionConfig::new(Envelope::E2, transcript_policy(Envelope::E2), auth_policy).unwrap();
    let mut engine = SessionEngine::new(config).unwrap();
    engine.add_path(PathId::new(1)).unwrap();
    engine
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    engine.record_client_flight_bytes(5_000);
    engine.authorize_server_flight(7_219).unwrap();
    engine
        .complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    let (invocation, chain) = make_invocation(&session, EXPORTER, &time());
    assert_eq!(
        engine.bind_capability(
            &time(),
            invocation,
            &chain,
            &revocations(),
            PathId::new(1),
            &EXPORTER
        ),
        Err(TransportError::ChainCapExceeded)
    );
    engine.enforce_max_chain_bytes(8).unwrap();
    assert_eq!(
        engine.enforce_max_chain_bytes(9),
        Err(TransportError::ChainCapExceeded)
    );
}

#[test]
fn resumption_and_migration_re_evaluate_capabilities() {
    let session = identity(2);
    let engine = established_engine();
    let ticket = engine.mint_resumption_ticket().unwrap();
    assert_eq!(ticket.peer(), session.public_key());
    assert_eq!(ticket.version(), 1);
    assert!(!ticket.ticket_id().iter().all(|b| *b == 0));

    // Resume with the ticket exporter and prove capability must be rebound.
    let mismatched_exporter = [0x55_u8; 48];
    let mut resumed = make_engine(Envelope::E2);
    resumed.add_path(PathId::new(7)).unwrap();
    assert_eq!(
        resumed.resume(&time(), &ticket, SuiteId::V1, mismatched_exporter, false),
        Err(TransportError::InvalidResumptionTicket)
    );
    resumed
        .resume(&time(), &ticket, SuiteId::V1, EXPORTER, false)
        .unwrap();
    assert_eq!(resumed.phase(), SessionPhase::Resumed);
    assert!(resumed.capability_for_path(PathId::new(7)).is_none());
    let (invocation, chain) = make_invocation(&session, EXPORTER, &time());
    resumed
        .bind_capability(
            &time(),
            invocation,
            &chain,
            &revocations(),
            PathId::new(7),
            &EXPORTER,
        )
        .unwrap();
    assert!(resumed.capability_for_path(PathId::new(7)).is_some());
    assert!(resumed.capability_for_path(PathId::new(1)).is_none());

    // Wrong exporter binding is rejected.
    let (invocation_bad, chain_bad) = make_invocation(&session, mismatched_exporter, &time());
    assert!(matches!(
        resumed.bind_capability(
            &time(),
            invocation_bad,
            &chain_bad,
            &revocations(),
            PathId::new(7),
            &mismatched_exporter
        ),
        Err(TransportError::CapabilityRejected(_))
    ));
    // Wrong path/state/time is rejected.
    let (invocation_path, chain_path) = make_invocation(&session, EXPORTER, &time());
    assert_eq!(
        resumed.bind_capability(
            &time(),
            invocation_path,
            &chain_path,
            &revocations(),
            PathId::new(99),
            &EXPORTER
        ),
        Err(TransportError::CapabilityNotBound)
    );
    // Self-signed invocation from a non-peer is rejected.
    let attacker = identity(9);
    let attacker_leaf = Delegation::issue(
        &attacker,
        did(&attacker),
        did(&attacker),
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        Lease::new(Some(100), 1_500).unwrap(),
        None,
    )
    .unwrap();
    let forged = InvocationBinding::sign(
        &attacker_leaf,
        &attacker,
        Capability::MsgSend {
            room: "lobby".into(),
        },
        EXPORTER,
        Lease::new(Some(100), 1_000).unwrap(),
    )
    .unwrap();
    assert!(matches!(
        resumed.bind_capability(
            &time(),
            forged,
            core::slice::from_ref(&attacker_leaf),
            &revocations(),
            PathId::new(7),
            &EXPORTER
        ),
        Err(TransportError::CapabilityRejected(_))
    ));
    // Incomplete chains are rejected even when the leaf invocation verifies.
    let (invocation_leaf_only, chain_full) = make_invocation(&session, EXPORTER, &time());
    let leaf_only = chain_full.last().cloned().unwrap();
    assert!(matches!(
        resumed.bind_capability(
            &time(),
            invocation_leaf_only,
            core::slice::from_ref(&leaf_only),
            &revocations(),
            PathId::new(7),
            &EXPORTER
        ),
        Err(TransportError::CapabilityRejected(_))
    ));
    // Migration clears bound capability and requires re-evaluation on path B.
    resumed.add_path(PathId::new(8)).unwrap();
    resumed.migrate_path(&time(), PathId::new(8)).unwrap();
    assert!(resumed.capability_for_path(PathId::new(7)).is_none());
    assert!(resumed.capability_for_path(PathId::new(8)).is_none());
    let (invocation_migrated, chain_migrated) = make_invocation(&session, EXPORTER, &time());
    resumed
        .bind_capability(
            &time(),
            invocation_migrated,
            &chain_migrated,
            &revocations(),
            PathId::new(8),
            &EXPORTER,
        )
        .unwrap();
    assert!(resumed.capability_for_path(PathId::new(8)).is_some());

    // Resumption rejects wrong version/poor time/suite floor and unknown paths.
    let mut v2 = SessionConfig::new(
        Envelope::E2,
        transcript_policy(Envelope::E2),
        AuthPolicy::default(),
    )
    .unwrap();
    v2.min_protocol_version = 2;
    v2.max_protocol_version = 2;
    let mut engine_v2 = SessionEngine::new(v2).unwrap();
    assert_eq!(
        engine_v2.resume(&time(), &ticket, SuiteId::V1, EXPORTER, false),
        Err(TransportError::InvalidResumptionTicket)
    );
    let mut bad_time = make_engine(Envelope::E2);
    assert_eq!(
        bad_time.resume(
            &TimeConfidence::new(500, 100).unwrap(),
            &ticket,
            SuiteId::V1,
            EXPORTER,
            false
        ),
        Err(TransportError::TimeConfidenceInsufficient)
    );
    let mut bad_suite = make_engine(Envelope::E2);
    assert_eq!(
        bad_suite.resume(&time(), &ticket, SuiteId::from_u16(9), EXPORTER, false),
        Err(TransportError::SuiteFloorRejected)
    );
    let mut migrated_twice = resumed;
    assert!(matches!(
        migrated_twice.migrate_path(&time(), PathId::new(99)),
        Err(TransportError::UnknownPath)
    ));
}

#[test]
fn zero_rtt_guards_reject_every_forbidden_operation_and_replay() {
    let mut engine = established_engine();
    let allowed = ZeroRttOperation::BlobRangeRequest {
        offset: 0,
        length: 1024,
    };
    engine
        .check_0rtt(&time(), &allowed, test_nonce("allowed-1"))
        .unwrap();
    // Replay of the same nonce is rejected.
    assert_eq!(
        engine.check_0rtt(&time(), &allowed, test_nonce("allowed-1")),
        Err(TransportError::ReplayDetected)
    );
    let forbidden = [
        ZeroRttOperation::CapabilityInvocation,
        ZeroRttOperation::CrdtMutation,
        ZeroRttOperation::ChatSend,
        ZeroRttOperation::ResolverUpdate,
        ZeroRttOperation::ControlMutation,
    ];
    for (index, operation) in forbidden.iter().enumerate() {
        let nonce = test_nonce(&format!("forbidden-{index}"));
        assert!(
            matches!(
                engine.check_0rtt(&time(), operation, nonce),
                Err(TransportError::ZeroRttForbidden(_))
            ),
            "operation {operation:?} must be forbidden"
        );
        // Rejected operations do not consume replay nonces.
        assert!(matches!(
            engine.check_0rtt(&time(), &allowed, nonce),
            Ok(())
        ));
    }

    // Policy-disabled, anonymous Profile C, E1, and poor time confidence.
    let mut disabled = established_engine();
    // Rebuild engine with modified config through explicit policy.
    let config = SessionConfig::new(
        Envelope::E2,
        transcript_policy(Envelope::E2),
        AuthPolicy::default(),
    )
    .unwrap();
    let mut config = config;
    config.allow_0rtt = false;
    let mut disabled_engine = SessionEngine::new(config).unwrap();
    disabled_engine.add_path(PathId::new(1)).unwrap();
    disabled_engine
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    disabled_engine
        .complete_handshake(
            &time(),
            identity(2).public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    assert_eq!(
        disabled_engine.check_0rtt(&time(), &allowed, test_nonce("disabled")),
        Err(TransportError::ZeroRttForbidden("disabled by policy"))
    );
    assert!(
        disabled
            .check_0rtt(&time(), &allowed, test_nonce("enabled-other"))
            .is_ok()
    );

    let mut anon_config = SessionConfig::new(
        Envelope::E2,
        transcript_policy(Envelope::E2),
        AuthPolicy::default(),
    )
    .unwrap();
    anon_config.profile_anonymous = true;
    let mut anon = SessionEngine::new(anon_config).unwrap();
    anon.add_path(PathId::new(1)).unwrap();
    anon.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    anon.complete_handshake(
        &time(),
        identity(2).public_key().clone(),
        SuiteId::V1,
        EXPORTER,
        false,
    )
    .unwrap();
    assert_eq!(
        anon.check_0rtt(&time(), &allowed, test_nonce("anonymous")),
        Err(TransportError::ZeroRttForbidden("Profile C disables 0-RTT"))
    );

    // E1 envelope rejects 0-RTT (needs E2+).
    let mut e1 = make_engine(Envelope::E1);
    e1.add_path(PathId::new(1)).unwrap();
    e1.begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    e1.complete_handshake(
        &time(),
        identity(2).public_key().clone(),
        SuiteId::V1,
        EXPORTER,
        false,
    )
    .unwrap();
    assert_eq!(
        e1.check_0rtt(&time(), &allowed, test_nonce("e1")),
        Err(TransportError::ZeroRttForbidden(
            "0-RTT requires E2 or above"
        ))
    );
    // Time confidence failure rejects 0-RTT.
    assert_eq!(
        engine.check_0rtt(
            &TimeConfidence::new(500, 100).unwrap(),
            &allowed,
            test_nonce("poor-time")
        ),
        Err(TransportError::TimeConfidenceInsufficient)
    );
}

#[test]
fn control_frames_and_transport_tuning() {
    let offer = ControlFrame::VersionOffer {
        min_version: 1,
        max_version: 2,
    };
    let bytes = offer.encode().unwrap();
    assert_eq!(ControlFrame::decode(&bytes).unwrap(), offer);
    let selected = ControlFrame::VersionSelect { version: 1 };
    assert_eq!(
        ControlFrame::decode(&selected.encode().unwrap()).unwrap(),
        selected
    );
    assert!(matches!(
        ControlFrame::decode(&[9]),
        Err(TransportError::InvalidEncoding(_))
    ));
    assert!(matches!(
        ControlFrame::decode(&[1]),
        Err(TransportError::InvalidEncoding(_))
    ));
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert!(matches!(
        ControlFrame::decode(&trailing),
        Err(TransportError::InvalidEncoding(_))
    ));
    let session = identity(2);
    let (invocation, _) = make_invocation(&session, EXPORTER, &time());
    let frame = ControlFrame::CapabilityInvocation {
        binding: Box::new(invocation.clone()),
    };
    assert!(
        size_of::<ControlFrame>() <= 2 * size_of::<usize>(),
        "ControlFrame must keep the large invocation binding boxed"
    );
    let encoded = frame.encode().unwrap();
    assert_eq!(ControlFrame::decode(&encoded).unwrap(), frame);

    let mut tuning = TransportTuning::default();
    tuning.congestion = CongestionAlgorithm::Bbr;
    tuning.high_bdp = true;
    tuning.multipath_paths = 2;
    assert!(tuning.to_noq_transport_config().is_ok());
    let mut cubic = TransportTuning::default();
    cubic.congestion = CongestionAlgorithm::Cubic;
    cubic.constrained = true;
    assert!(cubic.to_noq_transport_config().is_ok());
    let mut bad_idle = TransportTuning::default();
    bad_idle.max_idle_timeout_ms = Some(u64::MAX);
    assert!(matches!(
        bad_idle.to_noq_transport_config(),
        Err(TransportError::InvalidConfig(_))
    ));
}

#[test]
fn qlog_snapshot_matches_committed_events() {
    let session = identity(2);
    let mut engine = make_engine(Envelope::E2);
    engine.add_path(PathId::new(1)).unwrap();
    engine.select_plane(Plane::Control).unwrap();
    engine
        .begin_handshake(&time(), 1, 1, SessionAuthMode::RawPublicKey)
        .unwrap();
    engine.record_client_flight_bytes(5_000);
    engine.authorize_server_flight(7_219).unwrap();
    engine
        .complete_handshake(
            &time(),
            session.public_key().clone(),
            SuiteId::V1,
            EXPORTER,
            false,
        )
        .unwrap();
    let (invocation, chain) = make_invocation(&session, EXPORTER, &time());
    engine
        .bind_capability(
            &time(),
            invocation,
            &chain,
            &revocations(),
            PathId::new(1),
            &EXPORTER,
        )
        .unwrap();
    engine
        .check_0rtt(
            &time(),
            &ZeroRttOperation::BlobRangeRequest {
                offset: 0,
                length: 64,
            },
            test_nonce("snapshot"),
        )
        .unwrap();
    engine.add_path(PathId::new(2)).unwrap();
    engine.migrate_path(&time(), PathId::new(2)).unwrap();
    let snapshot = serde_json::to_string_pretty(engine.events()).unwrap();
    insta::assert_snapshot!("session_events", snapshot);
}
