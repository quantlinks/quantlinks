// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 persistence tests: reopen key records from a shared backend and
//! keep public metadata, unlock sessions, signing, and rotation stable.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests assert deterministic persistent keystore fixtures"
)]

use net_crypto::verify;
use net_keystore::{
    FileOsStore, KeyClass, KeyStore, MemoryOsStore, OsKeystoreBackend, SecretBytes, UnlockPolicy,
    recover_identity_from_shares,
};

#[test]
fn key_records_persist_across_reopen_and_unlock_after_restart() {
    let backend = MemoryOsStore::new();
    let policy = UnlockPolicy::default();
    let mut store = KeyStore::new(backend.clone(), policy);
    let node_meta = store.create_node_key("node", 1).unwrap();
    store.unlock_node_key("node", 2).unwrap();
    let node_sig = store.sign("node", b"node-persist", 3).unwrap();
    let node_public =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&node_meta.public_key_hex)).unwrap();
    verify(&node_public, b"node-persist", &node_sig).unwrap();

    let pass = SecretBytes::from_slice(b"persistent user passphrase");
    let user_meta = store.create_user_key("user", &pass, 4).unwrap();
    store.unlock_user_key("user", &pass, 5).unwrap();
    let _user_sig = store.sign("user", b"user-persist", 6).unwrap();
    let backend = store.into_backend();
    assert!(backend.contains("node"));
    assert!(backend.contains("user"));

    let mut reopened = KeyStore::open(backend.clone(), policy).unwrap();
    assert_eq!(reopened.key_metadata("node").unwrap(), node_meta);
    assert_eq!(reopened.key_metadata("user").unwrap(), user_meta);
    assert!(!reopened.is_unlocked("node"));
    assert!(!reopened.is_unlocked("user"));
    assert_eq!(reopened.list_keys().len(), 2);
    assert_eq!(reopened.list_keys()[0].class, KeyClass::Node);

    reopened.unlock_node_key("node", 7).unwrap();
    let sig = reopened.sign("node", b"after-restart", 8).unwrap();
    verify(&node_public, b"after-restart", &sig).unwrap();

    // Wrong passphrase fails before correct unlock on a fresh reopen.
    let mut wrong_reopen = KeyStore::open(backend.clone(), policy).unwrap();
    let wrong = SecretBytes::from_slice(b"wrong passphrase");
    assert!(wrong_reopen.unlock_user_key("user", &wrong, 8).is_err());
    wrong_reopen.unlock_user_key("user", &pass, 9).unwrap();
    let sig = wrong_reopen
        .sign("user", b"user-after-restart", 10)
        .unwrap();
    let user_public =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&user_meta.public_key_hex)).unwrap();
    verify(&user_public, b"user-after-restart", &sig).unwrap();

    let rotation = wrong_reopen.rotate_key("user", 11).unwrap();
    assert_eq!(rotation.rotation_epoch, 1);
    let backend = wrong_reopen.into_backend();
    let mut rotated_reopen = KeyStore::open(backend, policy).unwrap();
    assert_eq!(
        rotated_reopen.key_metadata("user").unwrap().rotation_epoch,
        1
    );
    rotated_reopen.unlock_user_key("user", &pass, 12).unwrap();
    let sig = rotated_reopen.sign("user", b"rotated", 13).unwrap();
    let rotated_public =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&rotation.new_public_key_hex)).unwrap();
    verify(&rotated_public, b"rotated", &sig).unwrap();
    let shares = rotated_reopen.recovery_shares("user", 2, 3, 14).unwrap();
    let recovered = recover_identity_from_shares(&shares[..2], 2).unwrap();
    assert_eq!(recovered.public_key().as_bytes(), rotated_public.as_bytes());
    rotated_reopen.delete_key("node").unwrap();
    let backend = rotated_reopen.into_backend();
    let after_delete = KeyStore::open(backend, policy).unwrap();
    assert!(after_delete.key_metadata("node").is_none());
    assert_eq!(after_delete.list_keys().len(), 1);
    assert!(after_delete.key_metadata("user").is_some());
}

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

#[test]
fn file_fallback_store_persists_secrets_privately_and_validates_names() {
    let root =
        std::env::temp_dir().join(format!("quantlinks-p25-file-store-{}", std::process::id()));
    let _cleanup = std::fs::remove_dir_all(&root);
    let mut store = FileOsStore::new(&root, "org.quantlinks.test").unwrap();
    assert_eq!(store.root(), root.as_path());
    assert_eq!(store.backend_name(), "file-private-os-fallback");
    store.store_secret("node", b"wrapped-dek-bytes").unwrap();
    assert_eq!(store.load_secret("node").unwrap(), b"wrapped-dek-bytes");
    let mut reopened = FileOsStore::new(&root, "org.quantlinks.test").unwrap();
    assert_eq!(reopened.load_secret("node").unwrap(), b"wrapped-dek-bytes");
    reopened.delete_secret("node").unwrap();
    assert_eq!(
        reopened.load_secret("node"),
        Err(net_keystore::KeystoreError::KeyNotFound)
    );
    assert!(FileOsStore::new("", "svc").is_err());
    assert!(FileOsStore::new(&root, "bad service").is_err());
    assert!(reopened.store_secret("../escape", b"x").is_err());
    std::fs::remove_dir_all(&root).unwrap();
}
