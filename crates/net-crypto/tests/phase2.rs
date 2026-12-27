// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 2 tests: suite lifecycle, DID/rotation chains, recovery, ceremony, and workers.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert against deterministic fixtures"
)]

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Barrier};

use net_crypto::identity::{generate_identity, identity_from_seed, resolve_successor_chain};
use net_crypto::recovery::{
    RecoveryPolicy, ShamirShare, SignedRecoveryPolicy, combine_shares, split_secret,
};
use net_crypto::{
    CeremonyBundle, CeremonyInitiator, DidDocument, Error, ShortHandle, SignatureKeyPair,
    SignedVerificationMethod, SigningPool, SuccessorRecord, SuiteId, SuitePolicy, SuiteRegistry,
    SuiteState, accept_ceremony, finish_ceremony, generate_ceremony_kem_keypair,
};

fn test_identity() -> SignatureKeyPair {
    identity_from_seed(&[0x11_u8; 32]).unwrap()
}

fn other_identity() -> SignatureKeyPair {
    generate_identity().unwrap()
}

#[test]
fn suite_lifecycle_disable_removes_from_selection_and_reports_status() {
    let mut registry = SuiteRegistry::new();
    let policy = SuitePolicy::new(SuiteId::V1, vec![SuiteId::V1]);
    assert_eq!(
        registry.select_at(&[SuiteId::V1], &policy, 0).unwrap().id(),
        SuiteId::V1
    );
    assert_eq!(registry.state(SuiteId::V1), Some(SuiteState::Active));
    assert_eq!(registry.status(0)[0].state(), SuiteState::Active);

    registry.deprecate(SuiteId::V1, 100).unwrap();
    assert_eq!(registry.state(SuiteId::V1), Some(SuiteState::Deprecated));
    assert!(registry.select_at(&[SuiteId::V1], &policy, 100).is_ok());
    assert!(registry.select_at(&[SuiteId::V1], &policy, 124).is_ok());
    assert_eq!(
        registry.select_at(&[SuiteId::V1], &policy, 125),
        Err(Error::NoCommonSuite)
    );
    let status = &registry.status(125)[0];
    assert_eq!(status.state(), SuiteState::Deprecated);
    assert!(!status.accepted());
    assert_eq!(status.deprecated_at_month(), Some(100));
    assert_eq!(status.overlap_months(), 24);

    registry.activate(SuiteId::V1).unwrap();
    assert!(registry.select_at(&[SuiteId::V1], &policy, 125).is_ok());

    registry.disable(SuiteId::V1).unwrap();
    assert_eq!(registry.state(SuiteId::V1), Some(SuiteState::Disabled));
    assert_eq!(
        registry.select_at(&[SuiteId::V1], &policy, 0),
        Err(Error::NoCommonSuite)
    );
    let status = &registry.status(0)[0];
    assert_eq!(status.state(), SuiteState::Disabled);
    assert!(!status.accepted());

    registry.activate(SuiteId::V1).unwrap();
    registry.remove(SuiteId::V1).unwrap();
    assert_eq!(registry.state(SuiteId::V1), Some(SuiteState::Removed));
    assert_eq!(
        registry.select_at(&[SuiteId::V1], &policy, 0),
        Err(Error::NoCommonSuite)
    );
    assert!(matches!(
        registry.activate(SuiteId::V1),
        Err(Error::InvalidSuitePolicy(_))
    ));
    assert!(matches!(
        registry.disable(SuiteId::from_u16(9)),
        Err(Error::UnsupportedSuite(_))
    ));
}

#[test]
fn suite_selection_never_downgrades_below_floor_or_disabled_state() {
    // Property-style exhaustive checks over offered sets, floors, and states.
    let ids = [SuiteId::V1, SuiteId::from_u16(2), SuiteId::from_u16(3)];
    for offered_mask in 0_u8..8 {
        let offered: Vec<SuiteId> = ids
            .iter()
            .enumerate()
            .filter(|(index, _)| offered_mask & (1_u8 << index) != 0)
            .map(|(_, id)| *id)
            .collect();
        for floor in ids {
            for allowed in [vec![], ids.to_vec(), vec![SuiteId::from_u16(9)]] {
                let mut registry = SuiteRegistry::new();
                let policy = SuitePolicy::new(floor, allowed);
                match registry.select_at(&offered, &policy, 0) {
                    Ok(suite) => {
                        assert!(suite.id() >= floor);
                        assert!(policy.allows(suite.id()));
                        assert!(offered.contains(&suite.id()));
                    }
                    Err(Error::NoCommonSuite) => {
                        assert!(
                            !offered
                                .iter()
                                .any(|id| *id == SuiteId::V1 && policy.allows(*id))
                        );
                    }
                    Err(other) => panic!("unexpected error: {other}"),
                }
                registry.disable(SuiteId::V1).unwrap();
                assert_eq!(
                    registry.select_at(&[SuiteId::V1], &SuitePolicy::new(SuiteId::V1, vec![]), 0),
                    Err(Error::NoCommonSuite)
                );
            }
        }
    }
}

#[test]
fn did_document_lists_multiple_suite_methods_and_stable_handle() {
    let root = test_identity();
    let migrated = other_identity();
    let method_v1 =
        SignedVerificationMethod::issue(&root, SuiteId::V1, root.public_key().clone()).unwrap();
    let method_v2 =
        SignedVerificationMethod::issue(&root, SuiteId::from_u16(2), migrated.public_key().clone())
            .unwrap();
    let document = DidDocument::new(
        root.public_key().clone(),
        vec![method_v1.clone(), method_v2.clone()],
    )
    .unwrap();
    document.verify().unwrap();
    assert_eq!(document.method_for(SuiteId::V1), Some(root.public_key()));
    assert_eq!(
        document.method_for(SuiteId::from_u16(2)),
        Some(migrated.public_key())
    );
    assert_eq!(document.method_for(SuiteId::from_u16(9)), None);
    assert_eq!(
        document.short_handle().unwrap(),
        ShortHandle::from_root_key(root.public_key()).unwrap()
    );
    assert_eq!(document.short_handle().unwrap().as_bytes().len(), 8);
    assert_eq!(document.short_handle().unwrap().to_hex().len(), 16);

    assert!(matches!(
        DidDocument::new(root.public_key().clone(), vec![]),
        Err(Error::InvalidIdentityDocument(_))
    ));
    assert!(matches!(
        DidDocument::new(
            root.public_key().clone(),
            vec![method_v1.clone(), method_v1.clone()]
        ),
        Err(Error::InvalidIdentityDocument(_))
    ));
    let other = other_identity();
    assert!(method_v1.verify(other.public_key()).is_err());
    let bad_method =
        SignedVerificationMethod::issue(&other, SuiteId::V1, root.public_key().clone()).unwrap();
    assert!(matches!(
        DidDocument::new(root.public_key().clone(), vec![bad_method]),
        Err(Error::AuthenticationFailed)
    ));

    let same_handle_other_suite = DidDocument::new(
        root.public_key().clone(),
        vec![
            SignedVerificationMethod::issue(
                &root,
                SuiteId::from_u16(2),
                migrated.public_key().clone(),
            )
            .unwrap(),
        ],
    )
    .unwrap();
    assert_eq!(
        document.short_handle().unwrap(),
        same_handle_other_suite.short_handle().unwrap()
    );
}

#[test]
fn successor_chain_rotation_overlap_and_terminal_compromise() {
    let k1 = test_identity();
    let k2 = other_identity();
    let k3 = other_identity();
    let k4 = other_identity();
    let r1 = SuccessorRecord::issue(&k1, Some(k2.public_key().clone()), 1, 24).unwrap();
    let r2 = SuccessorRecord::issue(&k2, Some(k3.public_key().clone()), 2, 48).unwrap();
    assert_eq!(r1.version(), 1);
    assert!(!r1.is_terminal());
    assert_eq!(r1.next_key(), Some(k2.public_key()));

    let resolved = resolve_successor_chain(k1.public_key(), &[r1.clone(), r2.clone()], 10).unwrap();
    assert_eq!(resolved.current_key(), Some(k3.public_key()));
    assert!(resolved.accepts(k1.public_key()));
    assert!(resolved.accepts(k2.public_key()));
    assert!(resolved.accepts(k3.public_key()));
    assert_eq!(resolved.version(), 2);

    let later = resolve_successor_chain(k1.public_key(), &[r1.clone(), r2.clone()], 30).unwrap();
    assert!(!later.accepts(k1.public_key()));
    assert!(later.accepts(k2.public_key()));
    assert!(later.accepts(k3.public_key()));

    let latest = resolve_successor_chain(k1.public_key(), &[r1.clone(), r2.clone()], 60).unwrap();
    assert!(!latest.accepts(k1.public_key()));
    assert!(!latest.accepts(k2.public_key()));
    assert!(latest.accepts(k3.public_key()));

    // Rollback: version must strictly increase.
    let rollback = SuccessorRecord::issue(&k2, Some(k4.public_key().clone()), 1, 48).unwrap();
    assert!(matches!(
        resolve_successor_chain(k1.public_key(), &[r1.clone(), rollback], 10),
        Err(Error::InvalidRotationChain(_))
    ));

    // Branching: a record must extend the current key.
    let branch = SuccessorRecord::issue(&k1, Some(k4.public_key().clone()), 2, 48).unwrap();
    assert!(matches!(
        resolve_successor_chain(k1.public_key(), &[r1.clone(), branch], 10),
        Err(Error::InvalidRotationChain(_))
    ));

    // Unknown predecessor.
    assert!(matches!(
        resolve_successor_chain(k2.public_key(), std::slice::from_ref(&r1), 10),
        Err(Error::InvalidRotationChain(_))
    ));

    // Terminal compromise entry removes accepted keys and rejects further records.
    let terminal = SuccessorRecord::issue_terminal(&k3, 3).unwrap();
    assert!(terminal.is_terminal());
    assert_eq!(terminal.next_key(), None);
    let terminated = resolve_successor_chain(
        k1.public_key(),
        &[r1.clone(), r2.clone(), terminal.clone()],
        10,
    )
    .unwrap();
    assert!(terminated.is_terminal());
    assert_eq!(terminated.current_key(), None);
    assert_eq!(terminated.accepted_keys().len(), 0);
    assert!(!terminated.accepts(k3.public_key()));
    let after = SuccessorRecord::issue(&k3, Some(k4.public_key().clone()), 4, 60).unwrap();
    assert!(matches!(
        resolve_successor_chain(k1.public_key(), &[r1, r2, terminal, after], 10),
        Err(Error::InvalidRotationChain(_))
    ));

    // Zero versions are rejected at issuance.
    assert!(matches!(
        SuccessorRecord::issue(&k1, Some(k2.public_key().clone()), 0, 24),
        Err(Error::InvalidRotationChain(_))
    ));

    // Empty chain resolves to the root.
    let root_only = resolve_successor_chain(k1.public_key(), &[], 100).unwrap();
    assert_eq!(root_only.current_key(), Some(k1.public_key()));
    assert_eq!(root_only.version(), 0);
    assert!(root_only.accepts(k1.public_key()));
}

#[test]
fn shamir_recovery_and_signed_recovery_policy() {
    let secret = b"quantlinks-identity-seed-32-bytes";
    let shares = split_secret(secret, 3, 5).unwrap();
    assert_eq!(shares.len(), 5);
    assert_eq!(shares[0].index(), 1);
    assert_eq!(
        format!("{:?}", shares[0]),
        "ShamirShare { index: 1, y: \"[redacted]\" }"
    );
    let recovered = combine_shares(
        &[shares[0].clone(), shares[2].clone(), shares[4].clone()],
        3,
    )
    .unwrap();
    assert_eq!(recovered.as_slice(), secret);

    let recovered2 = combine_shares(
        &[shares[1].clone(), shares[2].clone(), shares[3].clone()],
        3,
    )
    .unwrap();
    assert_eq!(recovered2.as_slice(), secret);

    assert!(matches!(
        combine_shares(&[shares[0].clone(), shares[1].clone()], 3),
        Err(Error::InvalidRecovery(_))
    ));
    assert!(matches!(
        combine_shares(
            &[shares[0].clone(), shares[0].clone(), shares[1].clone()],
            3
        ),
        Err(Error::InvalidRecovery(_))
    ));
    assert!(matches!(
        split_secret(secret, 2, 1),
        Err(Error::InvalidRecovery(_))
    ));
    assert!(matches!(
        split_secret(secret, 1, 3),
        Err(Error::InvalidRecovery(_))
    ));
    assert!(matches!(
        split_secret(&[], 2, 3),
        Err(Error::InvalidRecovery(_))
    ));
    assert!(matches!(
        ShamirShare::new(0, b"x"),
        Err(Error::InvalidRecovery(_))
    ));

    let wrong_split = split_secret(secret, 3, 5).unwrap();
    let wrong_combo = combine_shares(
        &[
            wrong_split[0].clone(),
            wrong_split[1].clone(),
            shares[2].clone(),
        ],
        3,
    )
    .unwrap();
    assert_ne!(wrong_combo.as_slice(), secret);

    let root = test_identity();
    let principal = other_identity();
    let policy = RecoveryPolicy::new(principal.public_key().clone(), 3, 5).unwrap();
    assert_eq!(policy.threshold(), 3);
    assert_eq!(policy.total_shares(), 5);
    assert_eq!(policy.recovery_principal(), principal.public_key());
    let signed = SignedRecoveryPolicy::issue(&root, policy).unwrap();
    signed.verify(root.public_key()).unwrap();
    assert!(signed.verify(principal.public_key()).is_err());
    assert!(matches!(
        RecoveryPolicy::new(principal.public_key().clone(), 5, 3),
        Err(Error::InvalidRecovery(_))
    ));
}

#[test]
fn ceremony_bundle_and_psk_key_agreement() {
    let root = test_identity();
    let recoverer = other_identity();
    let recoverer_policy = SignedRecoveryPolicy::issue(
        &root,
        RecoveryPolicy::new(recoverer.public_key().clone(), 2, 3).unwrap(),
    )
    .unwrap();
    let initiator = CeremonyInitiator::start(b"quantlinks-ceremony-psk").unwrap();
    let bundle = CeremonyBundle::create(
        &root,
        initiator.public_key().clone(),
        Some(recoverer_policy),
    )
    .unwrap();
    bundle.verify().unwrap();
    assert_eq!(
        bundle.short_handle().unwrap(),
        ShortHandle::from_root_key(root.public_key()).unwrap()
    );
    assert_eq!(bundle.kem_public_key(), initiator.public_key());
    assert!(bundle.recovery().is_some());
    assert_eq!(bundle.root_key(), root.public_key());

    let transcript = b"ceremony-transcript-v1";
    let (ciphertext, responder_key) = accept_ceremony(
        b"quantlinks-ceremony-psk",
        bundle.kem_public_key(),
        transcript,
    )
    .unwrap();
    let initiator_key = finish_ceremony(&initiator, &ciphertext, transcript).unwrap();
    assert_eq!(initiator_key.as_slice(), responder_key.as_slice());
    assert_eq!(initiator_key.len(), 32);

    let (ciphertext_wrong_psk, wrong_key) = accept_ceremony(
        b"different-ceremony-psk",
        bundle.kem_public_key(),
        transcript,
    )
    .unwrap();
    let initiator_wrong = finish_ceremony(&initiator, &ciphertext_wrong_psk, transcript).unwrap();
    assert_ne!(initiator_wrong.as_slice(), wrong_key.as_slice());
    assert_ne!(initiator_wrong.as_slice(), initiator_key.as_slice());

    assert!(matches!(
        CeremonyInitiator::start(b"short"),
        Err(Error::InvalidSecretLength { .. })
    ));
    let kem = generate_ceremony_kem_keypair().unwrap();
    assert_eq!(kem.public_key().as_bytes().len(), 1568);
    assert_eq!(bundle.identity_document().methods().len(), 1);
}

#[test]
fn signing_pool_bounds_concurrency_and_preserves_results() {
    assert!(matches!(
        SigningPool::new(0, 1),
        Err(Error::InvalidWorkerPool(_))
    ));
    assert!(matches!(
        SigningPool::new(1, 0),
        Err(Error::InvalidWorkerPool(_))
    ));

    let pool = Arc::new(SigningPool::new(2, 2).unwrap());
    assert_eq!(pool.worker_count(), 2);
    assert_eq!(pool.queue_capacity(), 2);

    let results: Vec<usize> = (0..20)
        .map(|index: usize| pool.submit(move || index.saturating_mul(3)).unwrap())
        .collect();
    assert_eq!(results, (0..20).map(|index| index * 3).collect::<Vec<_>>());

    let identity = test_identity();
    let secret =
        Arc::new(net_crypto::SigningKey::from_bytes(identity.secret_key().as_bytes()).unwrap());
    let public = Arc::new(identity.public_key().clone());
    let message = b"worker pool message".to_vec();
    let signature = pool.sign(Arc::clone(&secret), message.clone()).unwrap();
    pool.verify(Arc::clone(&public), message.clone(), signature.clone())
        .unwrap();
    assert_eq!(
        pool.verify(Arc::clone(&public), b"different".to_vec(), signature),
        Err(Error::AuthenticationFailed)
    );

    // Concurrency bound: every task waits for a partner at the barrier; if more
    // than two jobs ran at once max_active would exceed 2, and if fewer the
    // barrier would reveal a broken pool.
    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let barrier = Arc::new(Barrier::new(2));
    let handles: Vec<_> = (0..4)
        .map(|_| {
            let active = Arc::clone(&active);
            let max_active = Arc::clone(&max_active);
            let barrier = Arc::clone(&barrier);
            let pool = Arc::clone(&pool);
            std::thread::spawn(move || {
                pool.submit(move || {
                    let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                    max_active.fetch_max(current, Ordering::SeqCst);
                    barrier.wait();
                    active.fetch_sub(1, Ordering::SeqCst);
                })
                .unwrap();
            })
        })
        .collect();
    // Note: the pool is still alive while the scoped helper threads submit.
    for handle in handles {
        handle.join().unwrap();
    }
    assert_eq!(max_active.load(Ordering::SeqCst), 2);

    // Panicking tasks are contained and reported as pool errors.
    assert_eq!(
        pool.submit(|| -> usize { panic!("task panic") }),
        Err(Error::WorkerPoolClosed)
    );
    assert_eq!(pool.submit(|| 7).unwrap(), 7);
}
