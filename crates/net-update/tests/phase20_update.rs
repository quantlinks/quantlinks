// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 20 update tests: LMS/XMSS known-answer vector verification, ML-DSA-87
//! signed manifests, SBOM hook, anti-rollback/replay counters, delta base
//! checks, A/B slot activation with health rollback, and offline signing
//! interface.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic update/signature/slot fixtures and NIST/RFC vectors"
)]

extern crate alloc;

include!("vectors/lms_rfc8554_tc1.rs");
include!("vectors/xmss_kat.rs");

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use net_crypto::{SignatureKeyPair, XmssSha256H10KeyPair, identity_from_seed, sign};
use net_update::{
    ApplyOutcome, CounterStore, FileCounterStore, InstalledRelease, MemoryCounterStore,
    MockHealthProbe, MockSlotManager, OfflineManifestSigner, ReleaseManifest, ReleaseTrustRoot,
    SbomComponent, SbomDocument, SbomHook, Sha384SbomHook, SignedCounter, SignedReleaseManifest,
    SlotId, StatefulScheme, StatefulSignature, UpdateAction, UpdateChannel, UpdateEngine,
    UpdateError, issue_signed_counter, sign_manifest_ml_dsa, sign_manifest_offline,
    verify_lms_signature, verify_sbom_attachment, verify_signed_counter, verify_signed_manifest,
    verify_xmss_signature,
};

/// Decodes an even-length hexadecimal string.
fn hex_decode(text: &str) -> Vec<u8> {
    text.as_bytes()
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let piece = core::str::from_utf8(pair).unwrap();
            u8::from_str_radix(piece, 16).unwrap()
        })
        .collect()
}

fn xmss_keypair(seed_byte: u8) -> XmssSha256H10KeyPair {
    let seed = vec![seed_byte; 96];
    XmssSha256H10KeyPair::from_seed(&seed).unwrap()
}

fn mldsa_key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn sha384(bytes: &[u8]) -> Vec<u8> {
    net_crypto::hash::sha384(bytes).unwrap().to_vec()
}

fn signed_xmss_manifest(
    manifest: ReleaseManifest,
    ml_key: &SignatureKeyPair,
    xmss_key: &mut XmssSha256H10KeyPair,
) -> SignedReleaseManifest {
    let ml_dsa_signature = sign_manifest_ml_dsa(&manifest, ml_key).unwrap();
    let payload = manifest.signing_bytes().unwrap();
    let detached = xmss_key.sign_detached(&payload).unwrap();
    SignedReleaseManifest::new(
        manifest,
        ml_dsa_signature,
        StatefulSignature::new(StatefulScheme::XmssSha256H10, detached),
    )
}

fn trust_root(ml_key: &SignatureKeyPair, xmss_key: &XmssSha256H10KeyPair) -> ReleaseTrustRoot {
    ReleaseTrustRoot::new(
        ml_key.public_key().as_bytes().to_vec(),
        None,
        Some(xmss_key.verifying_key_bytes()),
    )
    .unwrap()
}

fn initial_slots() -> MockSlotManager {
    let base_hash = sha384(b"installed-base");
    MockSlotManager::new().with_active(InstalledRelease::new(
        SlotId::A,
        "v0",
        0,
        base_hash.clone(),
        base_hash,
    ))
}

#[test]
fn lms_and_xmss_signatures_verify_against_known_answer_vectors() {
    verify_lms_signature(LMS_TC1_PUBLIC_KEY, LMS_TC1_MESSAGE, LMS_TC1_SIGNATURE).unwrap();
    let mut bad_message = LMS_TC1_MESSAGE.to_vec();
    bad_message[0] ^= 0x01;
    assert!(matches!(
        verify_lms_signature(LMS_TC1_PUBLIC_KEY, &bad_message, LMS_TC1_SIGNATURE,),
        Err(UpdateError::InvalidSignature(_))
    ));
    let truncated_lms = &LMS_TC1_SIGNATURE[..LMS_TC1_SIGNATURE.len() - 1];
    assert!(verify_lms_signature(LMS_TC1_PUBLIC_KEY, LMS_TC1_MESSAGE, truncated_lms,).is_err());

    let pk = hex_decode(XMSS_KAT_PK_HEX);
    let msg = hex_decode(XMSS_KAT_MSG_HEX);
    let sm = hex_decode(XMSS_KAT_SM_HEX);
    assert_eq!(pk.len(), 68);
    assert_eq!(msg.len(), 33);
    assert_eq!(sm.len(), 2_500);
    verify_xmss_signature(&pk, &msg, &sm).unwrap();
    let mut bad_msg = msg.clone();
    bad_msg[0] ^= 0x01;
    assert!(matches!(
        verify_xmss_signature(&pk, &bad_msg, &sm),
        Err(UpdateError::InvalidSignature(_))
    ));
    assert!(verify_xmss_signature(&pk, &msg, &sm[..sm.len() - 1]).is_err());
}

#[test]
fn signed_manifests_require_mldsa_and_stateful_signatures_and_verify_sbom_hook() {
    let ml_key = mldsa_key(1);
    let mut xmss_key = xmss_keypair(2);
    let artifact = b"release artifact one".to_vec();
    let digest = sha384(&artifact);
    let sbom = SbomDocument::cyclone_dx(vec![SbomComponent::new(
        "quantlinks-node",
        "1.0.0",
        "AGPL-3.0-only",
    )]);
    let mut hook = Sha384SbomHook;
    let mut manifest =
        ReleaseManifest::new_full("v1.0.0", 1, UpdateChannel::Stable, digest, None).unwrap();
    let sbom_digest = hook.attach(&mut manifest, &sbom).unwrap();
    assert_eq!(manifest.sbom_sha384.as_ref(), Some(&sbom_digest));
    let signed = signed_xmss_manifest(manifest, &ml_key, &mut xmss_key);
    let root = trust_root(&ml_key, &xmss_key);
    verify_signed_manifest(&signed, &root).unwrap();
    verify_sbom_attachment(&signed.manifest, &sbom).unwrap();

    let mut tampered_manifest = signed.clone();
    tampered_manifest.manifest.release_id = String::from("v9.9.9");
    assert!(matches!(
        verify_signed_manifest(&tampered_manifest, &root),
        Err(UpdateError::InvalidSignature(_))
    ));
    let mut tampered_stateful = signed.clone();
    tampered_stateful.stateful.signature[0] ^= 0x01;
    assert!(matches!(
        verify_signed_manifest(&tampered_stateful, &root),
        Err(UpdateError::InvalidSignature(_))
    ));
    let mut wrong_root = root;
    wrong_root.xmss_public_key = None;
    assert!(matches!(
        verify_signed_manifest(&signed, &wrong_root),
        Err(UpdateError::InvalidSignature(_))
    ));
    let mut other_sbom = sbom.clone();
    other_sbom
        .components
        .push(SbomComponent::new("extra", "0.1", "MIT"));
    assert!(verify_sbom_attachment(&signed.manifest, &other_sbom).is_err());
    assert!(ReleaseTrustRoot::new(vec![0_u8; 32], None, None).is_err());
}

#[test]
fn anti_rollback_replay_delta_and_health_rollback_with_mock_slots() {
    let ml_key = mldsa_key(3);
    let mut xmss_key = xmss_keypair(4);
    let root = trust_root(&ml_key, &xmss_key);
    let store = MemoryCounterStore::new();
    let slots = initial_slots();
    let mut engine = UpdateEngine::new(
        root.clone(),
        UpdateChannel::Stable,
        Box::new(slots),
        Box::new(MockHealthProbe::new(true)),
        Box::new(store.clone()),
        mldsa_key(9),
    );

    let artifact_one = b"release-one-artifact".to_vec();
    let manifest_one = ReleaseManifest::new_full(
        "v1.0.0",
        1,
        UpdateChannel::Stable,
        sha384(&artifact_one),
        None,
    )
    .unwrap();
    let signed_one = signed_xmss_manifest(manifest_one, &ml_key, &mut xmss_key);
    let plan = engine.plan(&signed_one).unwrap();
    assert_eq!(plan.action, UpdateAction::Full);
    assert_eq!(plan.proposed_counter, 1);
    assert_eq!(plan.stored_counter, 0);
    assert!(plan.health_check_required);
    assert!(plan.diff.iter().any(|entry| entry.field == "release_id"));
    let outcome = engine.apply(&signed_one, &artifact_one).unwrap();
    let ApplyOutcome::Activated {
        slot,
        release,
        previous,
    } = outcome
    else {
        panic!("expected activation");
    };
    assert_eq!(slot, SlotId::B);
    assert_eq!(release.counter, 1);
    assert_eq!(
        previous.as_ref().map(|release| release.slot),
        Some(SlotId::A)
    );
    assert_eq!(engine.stored_counter().unwrap(), 1);
    assert_eq!(store.current().unwrap().counter, 1);

    // Replay of the same valid manifest is rejected.
    assert!(matches!(
        engine.apply(&signed_one, &artifact_one),
        Err(UpdateError::RollbackRejected {
            proposed: 1,
            stored: 1
        })
    ));

    // Old valid counter is rejected too.
    let old_manifest =
        ReleaseManifest::new_full("v0.9.0", 0, UpdateChannel::Stable, sha384(b"old"), None)
            .unwrap();
    let signed_old = signed_xmss_manifest(old_manifest, &ml_key, &mut xmss_key);
    assert!(matches!(
        engine.plan(&signed_old),
        Err(UpdateError::RollbackRejected {
            proposed: 0,
            stored: 1
        })
    ));

    // Unreconstructed delta payloads must fail closed until full-release
    // reconstruction and target_full_release_hash verification exist.
    let delta_payload = b"delta-from-one-to-two".to_vec();
    let full_two = b"full-release-two".to_vec();
    let full_two_hash = sha384(&full_two);
    let delta_manifest = ReleaseManifest::new_delta(
        "v2.0.0",
        2,
        UpdateChannel::Stable,
        sha384(&delta_payload),
        signed_one.manifest.full_release_hash.clone(),
        full_two_hash.clone(),
        None,
    )
    .unwrap();
    let signed_delta = signed_xmss_manifest(delta_manifest, &ml_key, &mut xmss_key);
    assert!(matches!(
        engine.plan(&signed_delta),
        Err(UpdateError::DeltaMismatch(_))
    ));
    assert!(matches!(
        engine.apply(&signed_delta, &delta_payload),
        Err(UpdateError::DeltaMismatch(_))
    ));
    assert_eq!(engine.stored_counter().unwrap(), 1);

    let manifest_two =
        ReleaseManifest::new_full("v2.0.0", 2, UpdateChannel::Stable, sha384(&full_two), None)
            .unwrap();
    let signed_two = signed_xmss_manifest(manifest_two, &ml_key, &mut xmss_key);
    let full_two_outcome = engine.apply(&signed_two, &full_two).unwrap();
    let ApplyOutcome::Activated {
        slot,
        release,
        previous,
    } = full_two_outcome
    else {
        panic!("expected full activation");
    };
    assert_eq!(slot, SlotId::A);
    assert_eq!(release.counter, 2);
    assert_eq!(release.full_release_hash, full_two_hash);
    assert_eq!(
        previous.as_ref().map(|release| release.slot),
        Some(SlotId::B)
    );
    assert_eq!(engine.stored_counter().unwrap(), 2);

    // Wrong delta base is still rejected at plan time.
    let bad_base_manifest = ReleaseManifest::new_delta(
        "v2.1.0",
        3,
        UpdateChannel::Stable,
        sha384(&delta_payload),
        sha384(b"wrong-base"),
        sha384(b"full-release-two-one"),
        None,
    )
    .unwrap();
    let signed_bad_base = signed_xmss_manifest(bad_base_manifest, &ml_key, &mut xmss_key);
    assert!(matches!(
        engine.plan(&signed_bad_base),
        Err(UpdateError::DeltaMismatch(_))
    ));

    // Corrupt artifact is rejected before slot write.
    let artifact_bad = b"corrupted".to_vec();
    let bad_artifact_manifest = ReleaseManifest::new_full(
        "v3.0.0",
        3,
        UpdateChannel::Stable,
        sha384(&artifact_one),
        None,
    )
    .unwrap();
    let signed_bad_artifact = signed_xmss_manifest(bad_artifact_manifest, &ml_key, &mut xmss_key);
    assert!(matches!(
        engine.apply(&signed_bad_artifact, &artifact_bad),
        Err(UpdateError::ArtifactMismatch(_))
    ));

    // Failing health probe rolls back to the previous active slot without
    // advancing the signed counter.
    let artifact_three = b"release-three-artifact".to_vec();
    let manifest_three = ReleaseManifest::new_full(
        "v3.0.0",
        3,
        UpdateChannel::Stable,
        sha384(&artifact_three),
        None,
    )
    .unwrap();
    let signed_three = signed_xmss_manifest(manifest_three, &ml_key, &mut xmss_key);
    let slots_after_two = MockSlotManager::new().with_active(InstalledRelease::new(
        SlotId::A,
        "v2.0.0",
        2,
        full_two_hash,
        sha384(&full_two),
    ));
    let mut failing_engine = UpdateEngine::new(
        root,
        UpdateChannel::Stable,
        Box::new(slots_after_two),
        Box::new(MockHealthProbe::new(false)),
        Box::new(store.clone()),
        mldsa_key(9),
    );
    let rolled_back = failing_engine
        .apply(&signed_three, &artifact_three)
        .unwrap();
    let ApplyOutcome::RolledBack {
        failed_slot,
        restored,
        cause,
    } = rolled_back
    else {
        panic!("expected rollback");
    };
    assert_eq!(failed_slot, SlotId::B);
    assert!(cause.contains("health"));
    assert_eq!(restored.as_ref().map(|release| release.counter), Some(2));
    assert_eq!(failing_engine.stored_counter().unwrap(), 2);

    // Channel policy rejects a different channel.
    let beta_manifest = ReleaseManifest::new_full(
        "v4.0.0-beta",
        4,
        UpdateChannel::Beta,
        sha384(&artifact_three),
        None,
    )
    .unwrap();
    let signed_beta = signed_xmss_manifest(beta_manifest, &ml_key, &mut xmss_key);
    assert!(matches!(
        engine.plan(&signed_beta),
        Err(UpdateError::ChannelRejected(_))
    ));

    // Signed counter tampering is rejected.
    store
        .tamper(SignedCounter::new(99, vec![0_u8; 10]))
        .unwrap();
    assert!(matches!(
        engine.stored_counter(),
        Err(UpdateError::CounterInvalid(_))
    ));
}

#[test]
fn signed_counter_file_store_persists_outside_install_and_verifies() {
    let dir = std::env::temp_dir().join(format!("quantlinks-p20-counter-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("rollback-counter.json");
    let store = FileCounterStore::new(&path);
    assert!(CounterStore::load(&store).unwrap().is_none());
    let state_key = mldsa_key(9);
    let first = issue_signed_counter(&state_key, 7).unwrap();
    CounterStore::store(&store, &first).unwrap();
    let loaded = CounterStore::load(&store).unwrap().unwrap();
    assert_eq!(loaded, first);
    verify_signed_counter(state_key.public_key(), &loaded).unwrap();
    let second = issue_signed_counter(&state_key, 8).unwrap();
    CounterStore::store(&store, &second).unwrap();
    assert_eq!(CounterStore::load(&store).unwrap().unwrap().counter, 8);
    assert_eq!(store.path(), path.as_path());
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

struct TestOfflineSigner {
    ml_key: SignatureKeyPair,
    xmss_key: XmssSha256H10KeyPair,
    stateful_calls: u32,
}

impl OfflineManifestSigner for TestOfflineSigner {
    fn stateful_scheme(&self) -> StatefulScheme {
        StatefulScheme::XmssSha256H10
    }

    fn sign_ml_dsa(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError> {
        sign(self.ml_key.secret_key(), message)
            .map(|signature| signature.as_bytes().to_vec())
            .map_err(|_| UpdateError::OfflineSigner(String::from("ML-DSA offline signing failed")))
    }

    fn sign_stateful(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError> {
        let signature = self
            .xmss_key
            .sign_detached(message)
            .map_err(|_| UpdateError::OfflineSigner(String::from("XMSS offline signing failed")))?;
        self.stateful_calls = self.stateful_calls.saturating_add(1);
        Ok(signature)
    }
}

#[test]
fn offline_signer_interface_keeps_one_time_index_external_and_manifest_verifies() {
    let ml_key = mldsa_key(5);
    let root_xmss = xmss_keypair(6);
    let root = trust_root(&ml_key, &root_xmss);
    let verifying_key = root_xmss.verifying_key_bytes();
    let mut signer = TestOfflineSigner {
        ml_key: mldsa_key(5),
        xmss_key: xmss_keypair(6),
        stateful_calls: 0,
    };
    let artifact = b"offline-signed-artifact".to_vec();
    let manifest_a =
        ReleaseManifest::new_full("v5.0.0", 5, UpdateChannel::Stable, sha384(&artifact), None)
            .unwrap();
    let signed_a = sign_manifest_offline(manifest_a, &mut signer).unwrap();
    verify_signed_manifest(&signed_a, &root).unwrap();
    assert_eq!(signed_a.stateful.scheme, StatefulScheme::XmssSha256H10);
    assert_eq!(signer.stateful_calls, 1);
    assert_eq!(signer.xmss_key.verifying_key_bytes(), verifying_key);

    let manifest_b = ReleaseManifest::new_full(
        "v5.0.1",
        6,
        UpdateChannel::Stable,
        sha384(b"offline-signed-artifact-b"),
        None,
    )
    .unwrap();
    let signed_b = sign_manifest_offline(manifest_b, &mut signer).unwrap();
    verify_signed_manifest(&signed_b, &root).unwrap();
    assert_eq!(signer.stateful_calls, 2);
    assert_ne!(signed_a.stateful.signature, signed_b.stateful.signature);
}
