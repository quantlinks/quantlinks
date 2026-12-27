// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed monotonic anti-rollback counter persisted outside the replaceable
//! installation slots.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};
use serde::{Deserialize, Serialize};

use crate::error::UpdateError;

/// Domain separator for signed update counters.
const COUNTER_DOMAIN: &[u8] = b"quantlinks.update.counter.v1\n";

/// Signed monotonic update counter record.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedCounter {
    /// Highest accepted manifest counter.
    pub counter: u64,
    /// ML-DSA-87 signature over the counter payload.
    pub signature: Vec<u8>,
}

impl SignedCounter {
    /// Creates a signed counter record (primarily for tamper tests).
    #[must_use]
    pub const fn new(counter: u64, signature: Vec<u8>) -> Self {
        Self { counter, signature }
    }
}

/// Durable store placed outside the replaceable application installation.
pub trait CounterStore: Send {
    /// Loads the signed counter if one exists.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::CounterStore`] on I/O or parse failures.
    fn load(&self) -> Result<Option<SignedCounter>, UpdateError>;
    /// Persists a newly signed counter.
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::CounterStore`] on write failures.
    fn store(&self, counter: &SignedCounter) -> Result<(), UpdateError>;
}

/// In-memory signed counter store for tests.
#[derive(Debug, Clone, Default)]
pub struct MemoryCounterStore {
    /// Stored signed counter.
    state: Arc<Mutex<Option<SignedCounter>>>,
}

impl MemoryCounterStore {
    /// Creates an empty in-memory counter store.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the current signed record directly.
    #[must_use]
    pub fn current(&self) -> Option<SignedCounter> {
        self.state
            .lock()
            .map_or_else(|_| None, |guard| guard.clone())
    }

    /// Replaces the current record (used to simulate counter-store tampering).
    ///
    /// # Errors
    ///
    /// Returns [`UpdateError::CounterStore`] if the lock is poisoned.
    pub fn tamper(&self, replacement: SignedCounter) -> Result<(), UpdateError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| UpdateError::CounterStore(String::from("memory counter lock poisoned")))?;
        *guard = Some(replacement);
        drop(guard);
        Ok(())
    }
}

impl CounterStore for MemoryCounterStore {
    fn load(&self) -> Result<Option<SignedCounter>, UpdateError> {
        self.state
            .lock()
            .map(|guard| guard.clone())
            .map_err(|_| UpdateError::CounterStore(String::from("memory counter lock poisoned")))
    }

    fn store(&self, counter: &SignedCounter) -> Result<(), UpdateError> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| UpdateError::CounterStore(String::from("memory counter lock poisoned")))?;
        *guard = Some(counter.clone());
        drop(guard);
        Ok(())
    }
}

/// File-backed counter store at a path outside the installation directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileCounterStore {
    /// Counter JSON file path.
    path: PathBuf,
}

impl FileCounterStore {
    /// Creates a file-backed counter store.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the storage path.
    #[must_use]
    pub fn path(&self) -> &std::path::Path {
        &self.path
    }
}

impl CounterStore for FileCounterStore {
    fn load(&self) -> Result<Option<SignedCounter>, UpdateError> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(UpdateError::CounterStore(error.to_string())),
        };
        serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| UpdateError::CounterStore(error.to_string()))
    }

    fn store(&self, counter: &SignedCounter) -> Result<(), UpdateError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| UpdateError::CounterStore(error.to_string()))?;
        }
        let encoded = serde_json::to_vec_pretty(counter)
            .map_err(|error| UpdateError::CounterStore(error.to_string()))?;
        let temp = self.path.with_extension("json.tmp");
        fs::write(&temp, &encoded).map_err(|error| UpdateError::CounterStore(error.to_string()))?;
        if let Err(first) = fs::rename(&temp, &self.path) {
            if fs::remove_file(&self.path).is_err() {
                if let Err(_cleanup) = fs::remove_file(&temp) {}
                return Err(UpdateError::CounterStore(first.to_string()));
            }
            if let Err(second) = fs::rename(&temp, &self.path) {
                if let Err(_cleanup) = fs::remove_file(&temp) {}
                return Err(UpdateError::CounterStore(second.to_string()));
            }
        }
        Ok(())
    }
}

/// Issues a signed monotonic counter using the node/local state key.
///
/// # Errors
///
/// Returns [`UpdateError::Crypto`] if ML-DSA signing fails.
pub fn issue_signed_counter(
    state_key: &SignatureKeyPair,
    counter: u64,
) -> Result<SignedCounter, UpdateError> {
    let payload = counter_payload(counter);
    let signature = sign(state_key.secret_key(), &payload)
        .map_err(|_error| UpdateError::Crypto(String::from("counter signing failed")))?;
    Ok(SignedCounter {
        counter,
        signature: signature.as_bytes().to_vec(),
    })
}

/// Verifies a signed counter record against the pinned state verifying key.
///
/// # Errors
///
/// Returns [`UpdateError::CounterInvalid`] for malformed/tampered records.
pub fn verify_signed_counter(
    verifying_key: &VerifyingKey,
    signed: &SignedCounter,
) -> Result<(), UpdateError> {
    let payload = counter_payload(signed.counter);
    let signature = Signature::from_bytes(&signed.signature).map_err(|_error| {
        UpdateError::CounterInvalid(String::from("invalid counter signature encoding"))
    })?;
    verify(verifying_key, &payload, &signature).map_err(|_error| {
        UpdateError::CounterInvalid(String::from("counter signature verification failed"))
    })
}

/// Builds domain-separated counter payload bytes.
fn counter_payload(counter: u64) -> Vec<u8> {
    let mut payload = Vec::with_capacity(COUNTER_DOMAIN.len().saturating_add(8));
    payload.extend_from_slice(COUNTER_DOMAIN);
    payload.extend_from_slice(&counter.to_be_bytes());
    payload
}
