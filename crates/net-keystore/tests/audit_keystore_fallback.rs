// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regression tests for primary/fallback keystore consistency.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test asserts fallback cleanup invariants with deterministic fake backends"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_keystore::backend::store_primary_or_fallback;
use net_keystore::{KeystoreError, MemoryOsStore, OsKeystoreBackend};

#[derive(Default)]
struct FakePrimary {
    secrets: BTreeMap<String, Vec<u8>>,
    fail_store: bool,
    fail_delete: bool,
}

impl OsKeystoreBackend for FakePrimary {
    fn backend_name(&self) -> &'static str {
        "fake-primary"
    }

    fn store_secret(&mut self, key_id: &str, secret: &[u8]) -> Result<(), KeystoreError> {
        if self.fail_store {
            return Err(KeystoreError::Backend(String::from(
                "primary store unavailable",
            )));
        }
        let _previous = self.secrets.insert(String::from(key_id), secret.to_vec());
        Ok(())
    }

    fn load_secret(&mut self, key_id: &str) -> Result<Vec<u8>, KeystoreError> {
        self.secrets
            .get(key_id)
            .cloned()
            .ok_or(KeystoreError::KeyNotFound)
    }

    fn delete_secret(&mut self, key_id: &str) -> Result<(), KeystoreError> {
        if self.fail_delete {
            return Err(KeystoreError::Backend(String::from(
                "primary delete unavailable",
            )));
        }
        let removed = self.secrets.remove(key_id);
        if removed.is_some() {
            Ok(())
        } else {
            Err(KeystoreError::KeyNotFound)
        }
    }
}

#[test]
fn fallback_store_clears_stale_primary_entry() {
    let mut primary = FakePrimary {
        secrets: BTreeMap::from([(String::from("node"), b"stale-secret".to_vec())]),
        fail_store: true,
        fail_delete: false,
    };
    let mut fallback = MemoryOsStore::new();
    store_primary_or_fallback(&mut primary, &mut fallback, "node", b"fresh-secret").unwrap();
    assert_eq!(
        primary.load_secret("node"),
        Err(KeystoreError::KeyNotFound),
        "stale primary entry must be removed after fallback store"
    );
    assert_eq!(fallback.load_secret("node").unwrap(), b"fresh-secret");
}

#[test]
fn primary_store_success_clears_fallback_entry() {
    let mut primary = FakePrimary::default();
    let mut fallback = MemoryOsStore::new();
    fallback.store_secret("node", b"stale-fallback").unwrap();
    store_primary_or_fallback(&mut primary, &mut fallback, "node", b"fresh-primary").unwrap();
    assert_eq!(primary.load_secret("node").unwrap(), b"fresh-primary");
    assert_eq!(
        fallback.load_secret("node"),
        Err(KeystoreError::KeyNotFound),
        "fallback entry must be removed after primary store succeeds"
    );
}

#[test]
fn stale_primary_cleanup_failure_is_surfaced() {
    let mut primary = FakePrimary {
        secrets: BTreeMap::from([(String::from("node"), b"stale-secret".to_vec())]),
        fail_store: true,
        fail_delete: true,
    };
    let mut fallback = MemoryOsStore::new();
    let error = store_primary_or_fallback(&mut primary, &mut fallback, "node", b"fresh-secret")
        .expect_err("cleanup failure must be returned");
    assert!(
        matches!(error, KeystoreError::Backend(_)),
        "unexpected error: {error:?}"
    );
}
