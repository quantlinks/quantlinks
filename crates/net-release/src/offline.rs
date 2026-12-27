// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Offline/HSM one-time stateful key-index handling.
//!
//! The [`FileKeyIndex`] durable state is owned by the air-gapped signer or HSM
//! boundary, never by `netd`. It atomically persists the next one-time key
//! index before exposing a signature, so a crash cannot reuse an LMS/XMSS leaf.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt;
use std::fs::{self, OpenOptions, TryLockError};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_update::{OfflineManifestSigner, StatefulScheme, UpdateError};
use serde::{Deserialize, Serialize};

use crate::error::ReleaseError;

/// Durable one-time key index state for an offline stateful signer.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeyIndexState {
    /// Stateful signature scheme bound to this index stream.
    pub scheme: StatefulScheme,
    /// Next one-time key index to reserve.
    pub next_index: u64,
    /// Exclusive upper bound (key exhaustion is rejected at this value).
    pub max_index: u64,
}

/// File-backed offline one-time key index with atomic advance-before-sign
/// persistence.
#[derive(Debug, Clone)]
pub struct FileKeyIndex {
    /// JSON state file path.
    path: PathBuf,
    /// Expected stateful scheme.
    scheme: StatefulScheme,
    /// Exclusive upper bound on one-time key indices.
    max_index: u64,
}

impl FileKeyIndex {
    /// Opens or initializes an offline key-index state file.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::KeyIndex`] for malformed, inconsistent, or
    /// unreadable state, or [`ReleaseError::Io`] for write failures.
    pub fn open(
        path: impl Into<PathBuf>,
        scheme: StatefulScheme,
        max_index: u64,
    ) -> Result<Self, ReleaseError> {
        if max_index == 0 {
            return Err(ReleaseError::KeyIndex(String::from(
                "max_index must be non-zero",
            )));
        }
        let index = Self {
            path: path.into(),
            scheme,
            max_index,
        };
        if index.path.exists() {
            let state = index.load_state()?;
            index.check_state(&state)?;
        }
        Ok(index)
    }

    /// Returns the state file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the next unreserved one-time key index without advancing.
    ///
    /// # Errors
    ///
    /// Returns state/I/O errors.
    pub fn next_index(&self) -> Result<u64, ReleaseError> {
        let state = self.load_or_default()?;
        self.check_state(&state)?;
        Ok(state.next_index)
    }

    /// Returns how many one-time signatures remain available.
    ///
    /// # Errors
    ///
    /// Returns state/I/O errors.
    pub fn remaining(&self) -> Result<u64, ReleaseError> {
        let next = self.next_index()?;
        Ok(self.max_index.saturating_sub(next))
    }

    /// Reserves and atomically persists the next one-time key index before
    /// returning it. If signing later fails, that index is burned rather than
    /// reused.
    ///
    /// # Errors
    ///
    /// Returns [`ReleaseError::KeyIndex`] on exhaustion/inconsistency or
    /// [`ReleaseError::Io`] when persistence fails.
    pub fn reserve(&mut self) -> Result<u64, ReleaseError> {
        let lock_path = self.path.with_extension("json.lock");
        if let Some(parent) = lock_path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                ReleaseError::Io(format!(
                    "cannot create key-index lock directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let lock = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&lock_path)
            .map_err(|error| {
                ReleaseError::KeyIndex(format!(
                    "cannot acquire key-index lock {}: {error}",
                    lock_path.display()
                ))
            })?;
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                return Err(ReleaseError::KeyIndex(format!(
                    "key-index lock {} is held by another process",
                    lock_path.display()
                )));
            }
            Err(TryLockError::Error(error)) => {
                return Err(ReleaseError::Io(format!(
                    "cannot acquire key-index lock {}: {error}",
                    lock_path.display()
                )));
            }
        }
        let result = self.reserve_locked();
        drop(lock);
        result
    }

    fn reserve_locked(&self) -> Result<u64, ReleaseError> {
        let mut state = self.load_or_default()?;
        self.check_state(&state)?;
        if state.next_index >= self.max_index {
            return Err(ReleaseError::KeyIndex(format!(
                "{} one-time key indices exhausted at {}",
                self.scheme.as_str(),
                state.next_index
            )));
        }
        let reserved = state.next_index;
        state.next_index = state.next_index.saturating_add(1);
        self.persist(&state)?;
        Ok(reserved)
    }

    fn load_or_default(&self) -> Result<KeyIndexState, ReleaseError> {
        if self.path.exists() {
            self.load_state()
        } else {
            Ok(KeyIndexState {
                scheme: self.scheme,
                next_index: 0,
                max_index: self.max_index,
            })
        }
    }

    fn load_state(&self) -> Result<KeyIndexState, ReleaseError> {
        let bytes = fs::read(&self.path).map_err(|error| {
            ReleaseError::Io(format!(
                "cannot read key-index {}: {error}",
                self.path.display()
            ))
        })?;
        serde_json::from_slice(&bytes).map_err(|error| {
            ReleaseError::KeyIndex(format!(
                "malformed key-index {}: {error}",
                self.path.display()
            ))
        })
    }

    fn check_state(&self, state: &KeyIndexState) -> Result<(), ReleaseError> {
        if state.scheme != self.scheme {
            return Err(ReleaseError::KeyIndex(format!(
                "key-index scheme {} does not match expected {}",
                state.scheme.as_str(),
                self.scheme.as_str()
            )));
        }
        if state.max_index != self.max_index {
            return Err(ReleaseError::KeyIndex(String::from(
                "key-index max_index does not match configured bound",
            )));
        }
        if state.next_index > state.max_index {
            return Err(ReleaseError::KeyIndex(String::from(
                "key-index next_index exceeds max_index",
            )));
        }
        Ok(())
    }

    fn persist(&self, state: &KeyIndexState) -> Result<(), ReleaseError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                ReleaseError::Io(format!(
                    "cannot create key-index directory {}: {error}",
                    parent.display()
                ))
            })?;
        }
        let encoded = serde_json::to_vec_pretty(state)
            .map_err(|error| ReleaseError::Serialization(error.to_string()))?;
        let temp = self
            .path
            .with_extension(format!("json.{}.tmp", std::process::id()));
        let mut options = OpenOptions::new();
        let _opts = options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let _mode = options.mode(0o600);
        }
        let mut file = options.open(&temp).map_err(|error| {
            ReleaseError::Io(format!(
                "cannot open key-index temp {}: {error}",
                temp.display()
            ))
        })?;
        file.write_all(&encoded)
            .map_err(|error| ReleaseError::Io(error.to_string()))?;
        file.write_all(b"\n")
            .map_err(|error| ReleaseError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| ReleaseError::Io(error.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
                .map_err(|error| ReleaseError::Io(error.to_string()))?;
        }
        if let Err(first) = fs::rename(&temp, &self.path) {
            if fs::remove_file(&self.path).is_err() {
                return Err(ReleaseError::Io(first.to_string()));
            }
            fs::rename(&temp, &self.path).map_err(|error| ReleaseError::Io(error.to_string()))?;
        }
        Ok(())
    }
}

/// External offline/HSM signing backend that signs with a one-time index
/// supplied by [`FileKeyIndex`].
pub trait OfflineHsmBackend {
    /// Stateful scheme implemented by this HSM/offline backend.
    fn scheme(&self) -> StatefulScheme;

    /// Signs canonical manifest bytes with the offline ML-DSA-87 key.
    ///
    /// # Errors
    ///
    /// Returns signer errors.
    fn sign_ml_dsa(&mut self, message: &[u8]) -> Result<Vec<u8>, ReleaseError>;

    /// Signs canonical manifest bytes using the externally reserved one-time
    /// LMS/XMSS key index. Implementations must never reuse an index.
    ///
    /// # Errors
    ///
    /// Returns signer errors or exhaustion.
    fn sign_stateful(
        &mut self,
        message: &[u8],
        one_time_index: u64,
    ) -> Result<Vec<u8>, ReleaseError>;
}

/// Adapter exposing an HSM/offline backend as `net-update`'s
/// [`OfflineManifestSigner`] while enforcing durable one-time key index
/// advance-before-sign semantics.
pub struct IndexedOfflineSigner<'a, H: OfflineHsmBackend> {
    /// External offline/HSM backend.
    hsm: &'a mut H,
    /// Durable one-time index ledger.
    index: FileKeyIndex,
}

impl<H: OfflineHsmBackend> fmt::Debug for IndexedOfflineSigner<'_, H> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IndexedOfflineSigner")
            .field("scheme", &self.index.scheme)
            .field("key_index_path", &self.index.path)
            .finish_non_exhaustive()
    }
}

impl<'a, H: OfflineHsmBackend> IndexedOfflineSigner<'a, H> {
    /// Opens the durable index state and binds it to an external HSM backend.
    ///
    /// # Errors
    ///
    /// Returns key-index state or I/O errors.
    pub fn open(
        hsm: &'a mut H,
        index_path: impl Into<PathBuf>,
        max_index: u64,
    ) -> Result<Self, ReleaseError> {
        let scheme = hsm.scheme();
        let index = FileKeyIndex::open(index_path, scheme, max_index)?;
        Ok(Self { hsm, index })
    }

    /// Returns the underlying index ledger.
    #[must_use]
    pub const fn key_index(&self) -> &FileKeyIndex {
        &self.index
    }
}

impl<H: OfflineHsmBackend> OfflineManifestSigner for IndexedOfflineSigner<'_, H> {
    fn stateful_scheme(&self) -> StatefulScheme {
        self.index.scheme
    }

    fn sign_ml_dsa(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError> {
        self.hsm
            .sign_ml_dsa(message)
            .map_err(|error| UpdateError::OfflineSigner(error.to_string()))
    }

    fn sign_stateful(&mut self, message: &[u8]) -> Result<Vec<u8>, UpdateError> {
        let index = self
            .index
            .reserve()
            .map_err(|error| UpdateError::OfflineSigner(error.to_string()))?;
        self.hsm
            .sign_stateful(message, index)
            .map_err(|error| UpdateError::OfflineSigner(error.to_string()))
    }
}
