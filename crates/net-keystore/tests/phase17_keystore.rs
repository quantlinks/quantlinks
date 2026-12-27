// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 17 keystore tests: Argon2id fallback, secret redaction, node/user
//! unlock sessions, idle/expiry re-lock, rotation, recovery shares, memory
//! protection helpers, and platform backend compile checks.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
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
    reason = "integration tests assert deterministic key custody/session/recovery fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;

use net_crypto::hash::sha384;
use net_crypto::verify;
use net_keystore::{
    ARGON2_ITERATIONS, ARGON2_KEY_LEN, ARGON2_MEMORY_KIB, ARGON2_PARALLELISM, ARGON2_SALT_LEN,
    Argon2Params, KeyClass, KeyStore, MemoryOsStore, MemoryProtectionPlan, OsKeystoreBackend,
    PlatformOsStore, SecretBytes, UnlockPolicy, apply_memory_protection, derive_kek,
    dump_exclusion_supported, memory_locking_supported, platform_backend_name,
    recover_identity_from_shares, unlock_process_memory,
};

fn passphrase() -> SecretBytes {
    SecretBytes::from_slice(b"correct horse battery staple")
}

fn derived_salt(label: &str) -> [u8; ARGON2_SALT_LEN] {
    let digest = sha384(label.as_bytes()).unwrap();
    digest[..ARGON2_SALT_LEN].try_into().unwrap()
}

#[test]
fn argon2id_fallback_parameters_are_documented_and_deterministic() {
    assert_eq!(ARGON2_MEMORY_KIB, 19_456);
    assert_eq!(ARGON2_ITERATIONS, 2);
    assert_eq!(ARGON2_PARALLELISM, 1);
    assert_eq!(ARGON2_SALT_LEN, 16);
    assert_eq!(ARGON2_KEY_LEN, 32);
    let params = Argon2Params::default();
    assert_eq!(params.memory_kib, ARGON2_MEMORY_KIB);
    assert_eq!(params.iterations, ARGON2_ITERATIONS);
    assert_eq!(params.parallelism, ARGON2_PARALLELISM);
    params.validate().unwrap();
    assert!(
        Argon2Params {
            memory_kib: 0,
            iterations: 2,
            parallelism: 1,
        }
        .validate()
        .is_err()
    );
    assert!(
        Argon2Params {
            memory_kib: 19_456,
            iterations: 0,
            parallelism: 1,
        }
        .validate()
        .is_err()
    );
    assert!(
        Argon2Params {
            memory_kib: 19_456,
            iterations: 2,
            parallelism: 0,
        }
        .validate()
        .is_err()
    );
    assert!(
        Argon2Params {
            memory_kib: 4 * 1024 * 1024 + 1,
            iterations: 2,
            parallelism: 1,
        }
        .validate()
        .is_err()
    );

    let salt = derived_salt("phase17-argon-salt");
    let key1 = derive_kek(&passphrase(), &salt, params).unwrap();
    let key2 = derive_kek(&passphrase(), &salt, params).unwrap();
    assert_eq!(key1.as_slice(), key2.as_slice());
    assert_eq!(key1.len(), ARGON2_KEY_LEN);
    let other_salt = derived_salt("phase17-argon-salt-2");
    let key3 = derive_kek(&passphrase(), &other_salt, params).unwrap();
    assert_ne!(key1.as_slice(), key3.as_slice());
    let other_pass = SecretBytes::from_slice(b"another passphrase value");
    let key4 = derive_kek(&other_pass, &salt, params).unwrap();
    assert_ne!(key1.as_slice(), key4.as_slice());
    assert!(derive_kek(&SecretBytes::from_slice(b""), &salt, params).is_err());
    assert!(derive_kek(&passphrase(), &salt[..8], params).is_err());
    let fast = Argon2Params {
        memory_kib: 64,
        iterations: 1,
        parallelism: 1,
    };
    let fast_key = derive_kek(&passphrase(), &salt, fast).unwrap();
    assert_eq!(fast_key.len(), ARGON2_KEY_LEN);
}

#[test]
fn secret_redaction_and_node_key_unlock_lock_sign() {
    let mut secret = SecretBytes::from_slice(b"super-secret-passphrase");
    assert_eq!(secret.len(), 23);
    assert!(!secret.is_empty());
    let debug = format!("{secret:?}");
    assert_eq!(debug, "SecretBytes([redacted])");
    assert!(!debug.contains("super-secret"));
    secret.zeroize_now();
    assert!(secret.as_slice().iter().all(|byte| *byte == 0));
    assert!(secret.is_empty());

    let backend = MemoryOsStore::new();
    let mut store = KeyStore::new(backend, UnlockPolicy::default());
    assert_eq!(store.backend_name(), "memory-mock-os-store");
    let metadata = store.create_node_key("node-key", 0).unwrap();
    assert_eq!(metadata.class, KeyClass::Node);
    assert_eq!(metadata.key_id, "node-key");
    assert_eq!(metadata.rotation_epoch, 0);
    assert!(!metadata.public_key_hex.is_empty());
    assert!(store.backend().contains("node-key"));
    assert!(!store.is_unlocked("node-key"));
    assert_eq!(
        store.create_node_key("node-key", 0),
        Err(net_keystore::KeystoreError::KeyExists)
    );
    assert!(store.create_node_key("bad key!", 0).is_err());
    assert!(store.create_node_key("__ql_keystore_meta", 0).is_err());
    assert!(store.create_node_key("__ql_other", 0).is_err());
    let debug_store = format!("{store:?}");
    assert!(!debug_store.contains("super-secret"));
    assert!(debug_store.contains("node-key"));

    let metadata_json = serde_json::to_string(&metadata).unwrap();
    assert!(metadata_json.contains("node-key"));
    assert!(metadata_json.contains("node"));
    assert!(!metadata_json.contains("secret"));

    let unlocked = store.unlock_node_key("node-key", 10).unwrap();
    assert_eq!(unlocked, metadata);
    assert!(store.is_unlocked("node-key"));
    let message = b"node signature payload";
    let signature = store.sign("node-key", message, 11).unwrap();
    let public_key =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&metadata.public_key_hex).unwrap())
            .unwrap();
    verify(&public_key, message, &signature).unwrap();

    store.lock("node-key").unwrap();
    assert!(!store.is_unlocked("node-key"));
    assert_eq!(
        store.sign("node-key", message, 12),
        Err(net_keystore::KeystoreError::Locked)
    );
    assert_eq!(
        store.unlock_node_key("missing", 12),
        Err(net_keystore::KeystoreError::KeyNotFound)
    );
    store.unlock_node_key("node-key", 13).unwrap();
    assert!(store.sign("node-key", message, 14).is_ok());
    assert_eq!(
        store.lock("missing"),
        Err(net_keystore::KeystoreError::KeyNotFound)
    );
    store.delete_key("node-key").unwrap();
    assert!(store.key_metadata("node-key").is_none());
    assert!(!store.backend().contains("node-key"));
    assert_eq!(
        store.delete_key("node-key"),
        Err(net_keystore::KeystoreError::KeyNotFound)
    );
    assert_eq!(store.list_keys().len(), 0);
}

#[test]
fn user_unlock_relock_idle_timeout_session_expiry_and_wrong_passphrase() {
    let policy = UnlockPolicy::new(1_000, 300, None).unwrap();
    assert!(UnlockPolicy::new(0, 1, None).is_err());
    assert!(UnlockPolicy::new(1, 0, None).is_err());
    assert!(UnlockPolicy::new(1, 1, Some(0)).is_err());
    let mut store = KeyStore::new(MemoryOsStore::new(), policy);
    assert_eq!(
        store.create_user_key("user-key", &SecretBytes::from_slice(b"short"), 0),
        Err(net_keystore::KeystoreError::InvalidConfig(
            "user passphrase must be at least 8 bytes"
        ))
    );
    let pass = passphrase();
    let metadata = store.create_user_key("user-key", &pass, 0).unwrap();
    assert_eq!(metadata.class, KeyClass::UserIdentity);
    let wrapped_dek = store.backend_mut().load_secret("user-key").unwrap();
    assert!(wrapped_dek.len() > 32);
    assert!(!store.is_unlocked("user-key"));

    let wrong = SecretBytes::from_slice(b"wrong passphrase value");
    assert_eq!(
        store.unlock_user_key("user-key", &wrong, 0),
        Err(net_keystore::KeystoreError::AuthenticationFailed)
    );
    store.unlock_user_key("user-key", &pass, 0).unwrap();
    assert!(store.is_unlocked("user-key"));
    let message = b"user signature payload";
    let signature = store.sign("user-key", message, 100).unwrap();
    let public_key =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&metadata.public_key_hex).unwrap())
            .unwrap();
    verify(&public_key, message, &signature).unwrap();
    // Idle timeout is measured from last activity.
    assert!(store.sign("user-key", message, 399).is_ok());
    assert_eq!(
        store.sign("user-key", message, 699),
        Err(net_keystore::KeystoreError::IdleTimeout)
    );
    assert!(!store.is_unlocked("user-key"));

    // Session expiry is bounded even with recent activity.
    let mut expiry_store = KeyStore::new(
        MemoryOsStore::new(),
        UnlockPolicy::new(1_000, 5_000, None).unwrap(),
    );
    expiry_store.create_user_key("user-key", &pass, 0).unwrap();
    expiry_store.unlock_user_key("user-key", &pass, 0).unwrap();
    assert!(expiry_store.sign("user-key", message, 900).is_ok());
    assert!(expiry_store.relock_expired(999).is_empty());
    assert_eq!(
        expiry_store.sign("user-key", message, 1_000),
        Err(net_keystore::KeystoreError::SessionExpired)
    );
    assert!(!expiry_store.is_unlocked("user-key"));

    let mut relock_store = KeyStore::new(
        MemoryOsStore::new(),
        UnlockPolicy::new(1_000, 300, None).unwrap(),
    );
    relock_store.create_user_key("user-key", &pass, 0).unwrap();
    relock_store.unlock_user_key("user-key", &pass, 0).unwrap();
    assert!(relock_store.relock_expired(299).is_empty());
    assert_eq!(
        relock_store.relock_expired(300),
        vec![String::from("user-key")]
    );
    assert!(!relock_store.is_unlocked("user-key"));
    // Unlock works after re-lock with the same passphrase.
    relock_store
        .unlock_user_key("user-key", &pass, 400)
        .unwrap();
    assert!(relock_store.sign("user-key", message, 401).is_ok());
    assert_eq!(
        relock_store.unlock_node_key("user-key", 500),
        Err(net_keystore::KeystoreError::InvalidConfig(
            "unlock_node_key requires a node key"
        ))
    );
    let mut node_store = KeyStore::new(MemoryOsStore::new(), UnlockPolicy::default());
    node_store.create_node_key("node-key", 0).unwrap();
    assert_eq!(
        node_store.unlock_user_key("node-key", &pass, 0),
        Err(net_keystore::KeystoreError::InvalidConfig(
            "unlock_user_key requires a user identity key"
        ))
    );
}

#[test]
fn rotation_recovery_shares_memory_protection_and_platform_compile_check() {
    let pass = passphrase();
    let mut store = KeyStore::new(MemoryOsStore::new(), UnlockPolicy::default());
    store.create_user_key("user-key", &pass, 0).unwrap();
    assert_eq!(
        store.rotate_key("user-key", 1),
        Err(net_keystore::KeystoreError::Locked)
    );
    let old = store.unlock_user_key("user-key", &pass, 1).unwrap();
    let old_key = hex_decode(&old.public_key_hex).unwrap();
    let signature_before = store.sign("user-key", b"before rotation", 2).unwrap();
    verify(
        &net_crypto::VerifyingKey::from_bytes(&old_key).unwrap(),
        b"before rotation",
        &signature_before,
    )
    .unwrap();
    let rotation = store.rotate_key("user-key", 3).unwrap();
    assert_eq!(rotation.key_id, "user-key");
    assert_eq!(rotation.rotation_epoch, 1);
    assert_ne!(
        rotation.previous_public_key_hex,
        rotation.new_public_key_hex
    );
    assert_eq!(rotation.previous_public_key_hex, old.public_key_hex);
    let new_meta = store.key_metadata("user-key").unwrap();
    assert_eq!(new_meta.rotation_epoch, 1);
    assert_eq!(new_meta.public_key_hex, rotation.new_public_key_hex);
    let new_key = hex_decode(&new_meta.public_key_hex).unwrap();
    let signature_after = store.sign("user-key", b"after rotation", 4).unwrap();
    verify(
        &net_crypto::VerifyingKey::from_bytes(&new_key).unwrap(),
        b"after rotation",
        &signature_after,
    )
    .unwrap();
    assert!(
        verify(
            &net_crypto::VerifyingKey::from_bytes(&old_key).unwrap(),
            b"after rotation",
            &signature_after,
        )
        .is_err()
    );
    store.lock("user-key").unwrap();
    store.unlock_user_key("user-key", &pass, 5).unwrap();
    let signature_reopened = store.sign("user-key", b"reopened", 6).unwrap();
    verify(
        &net_crypto::VerifyingKey::from_bytes(&new_key).unwrap(),
        b"reopened",
        &signature_reopened,
    )
    .unwrap();

    let shares = store.recovery_shares("user-key", 2, 3, 7).unwrap();
    assert_eq!(shares.len(), 3);
    let recovered =
        recover_identity_from_shares(&[shares[0].clone(), shares[2].clone()], 2).unwrap();
    assert_eq!(recovered.public_key().as_bytes(), new_key.as_slice());
    let recovered_sig = net_crypto::sign(recovered.secret_key(), b"recovered").unwrap();
    verify(recovered.public_key(), b"recovered", &recovered_sig).unwrap();
    assert!(recover_identity_from_shares(&shares[..1], 2).is_err());
    store.lock("user-key").unwrap();
    assert_eq!(
        store.recovery_shares("user-key", 2, 3, 8),
        Err(net_keystore::KeystoreError::Locked)
    );

    let mut node_store = KeyStore::new(MemoryOsStore::new(), UnlockPolicy::default());
    node_store.create_node_key("node-key", 0).unwrap();
    node_store.unlock_node_key("node-key", 1).unwrap();
    let node_rotation = node_store.rotate_key("node-key", 2).unwrap();
    assert_eq!(node_rotation.rotation_epoch, 1);
    let node_meta = node_store.key_metadata("node-key").unwrap();
    assert_eq!(node_meta.public_key_hex, node_rotation.new_public_key_hex);
    node_store.lock("node-key").unwrap();
    node_store.unlock_node_key("node-key", 3).unwrap();
    assert!(node_store.sign("node-key", b"node rotated", 4).is_ok());

    let plan = MemoryProtectionPlan::default();
    assert!(plan.lock_memory);
    assert!(plan.exclude_dumps);
    assert_eq!(dump_exclusion_supported(), cfg!(unix));
    assert_eq!(memory_locking_supported(), cfg!(unix));
    let report = apply_memory_protection(MemoryProtectionPlan {
        lock_memory: false,
        exclude_dumps: true,
    })
    .unwrap();
    assert_eq!(report.dumps_excluded, cfg!(unix));
    assert!(!report.memory_locked);
    if !cfg!(unix) {
        assert!(unlock_process_memory().is_err());
    }

    let platform = PlatformOsStore::new("quantlinks-test").unwrap();
    assert_eq!(platform.service(), "quantlinks-test");
    assert_eq!(platform.backend_name(), platform_backend_name());
    assert!(!platform.backend_name().is_empty());
    assert!(PlatformOsStore::new("").is_err());
    assert!(PlatformOsStore::new("bad service").is_err());

    let mut memory = MemoryOsStore::new();
    assert!(memory.is_empty());
    memory.store_secret("key", b"value").unwrap();
    assert_eq!(memory.load_secret("key").unwrap(), b"value");
    assert_eq!(memory.len(), 1);
    let debug = format!("{memory:?}");
    assert!(!debug.contains("value"));
    memory.delete_secret("key").unwrap();
    assert!(memory.is_empty());
    assert_eq!(
        memory.load_secret("key"),
        Err(net_keystore::KeystoreError::KeyNotFound)
    );
}

fn hex_decode(value: &str) -> Result<Vec<u8>, ()> {
    let bytes = value.as_bytes();
    if !bytes.len().is_multiple_of(2) {
        return Err(());
    }
    bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            let text = core::str::from_utf8(pair.as_slice()).map_err(|_| ())?;
            u8::from_str_radix(text, 16).map_err(|_| ())
        })
        .collect()
}

#[derive(Clone)]
struct FailMetaStore {
    inner: MemoryOsStore,
    fail_meta_store: bool,
}

impl OsKeystoreBackend for FailMetaStore {
    fn backend_name(&self) -> &'static str {
        "fail-meta-store"
    }

    fn store_secret(
        &mut self,
        key_id: &str,
        secret: &[u8],
    ) -> Result<(), net_keystore::KeystoreError> {
        if self.fail_meta_store && key_id == "__ql_keystore_meta" {
            return Err(net_keystore::KeystoreError::Backend(
                "injected metadata persist failure".into(),
            ));
        }
        self.inner.store_secret(key_id, secret)
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, net_keystore::KeystoreError> {
        self.inner.load_secret(key_id)
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), net_keystore::KeystoreError> {
        self.inner.delete_secret(key_id)
    }
}

#[test]
fn reserved_key_ids_invalid_argon_and_persist_failure_do_not_diverge() {
    let mut store = KeyStore::new(
        FailMetaStore {
            inner: MemoryOsStore::new(),
            fail_meta_store: false,
        },
        UnlockPolicy::default(),
    );
    store.create_node_key("node-a", 1).unwrap();
    store.backend_mut().fail_meta_store = true;
    assert!(store.create_node_key("node-b", 2).is_err());
    assert!(store.key_metadata("node-b").is_none());
    assert!(!store.backend().inner.contains("node-b"));
    store.backend_mut().fail_meta_store = false;
    store.unlock_node_key("node-a", 3).unwrap();
    let before = store.key_metadata("node-a").unwrap();
    store.backend_mut().fail_meta_store = true;
    assert!(store.rotate_key("node-a", 4).is_err());
    store.backend_mut().fail_meta_store = false;
    assert_eq!(store.key_metadata("node-a").unwrap(), before);
    let signature = store.sign("node-a", b"still-original", 5).unwrap();
    let public =
        net_crypto::VerifyingKey::from_bytes(&hex_decode(&before.public_key_hex).unwrap()).unwrap();
    verify(&public, b"still-original", &signature).unwrap();

    let mut persist = KeyStore::new(MemoryOsStore::new(), UnlockPolicy::default());
    persist.create_user_key("user-a", &passphrase(), 1).unwrap();
    let mut backend = persist.into_backend();
    let encoded = backend.load_secret("__ql_keystore_meta").unwrap();
    let mut records: serde_json::Value = serde_json::from_slice(&encoded).unwrap();
    records[0]["params"]["memory_kib"] = serde_json::json!(0);
    backend
        .store_secret("__ql_keystore_meta", &serde_json::to_vec(&records).unwrap())
        .unwrap();
    assert!(KeyStore::open(backend, UnlockPolicy::default()).is_err());
}

#[test]
fn platform_cfg_source_guards_against_windows_only_clippy_pitfalls() {
    let backend = include_str!("../src/backend.rs");
    let env_pos = backend.find("std::env::var").unwrap();
    let env_before = &backend[env_pos.saturating_sub(600)..env_pos];
    assert!(
        env_before.contains("clippy::disallowed_methods"),
        "Windows LOCALAPPDATA read must carry a documented clippy::disallowed_methods allow"
    );
    let protection = include_str!("../src/protection.rs");
    for signature in [
        "pub fn apply_memory_protection",
        "pub fn unlock_process_memory",
    ] {
        let position = protection.find(signature).unwrap();
        let before = &protection[position.saturating_sub(600)..position];
        assert!(
            before.contains("clippy::missing_const_for_fn"),
            "{signature} must carry a documented missing_const_for_fn allow for the Windows branch"
        );
    }
}
