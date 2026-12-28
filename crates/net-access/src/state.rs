// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable, authenticated public access state.

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::key::{KeyPair, SignatureBytes, verify_signature};
use crate::protocol::{AccessService, AccessSnapshot};

const STATE_DOMAIN: &[u8] = b"quantlinks.integration.state.v1\0";
const MAX_STATE_BYTES: u64 = 128 * 1024 * 1024;

/// Signed durable state file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct StateEnvelope {
    snapshot: AccessSnapshot,
    signature: SignatureBytes,
}

/// File-backed access state. Saves use a unique sibling temporary file,
/// flush it, and atomically replace the destination on Unix.
#[derive(Debug, Clone)]
pub struct StateFile {
    path: PathBuf,
}

impl StateFile {
    /// Creates a state-file handle. Parent directories are created on save.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// Returns the state-file path.
    #[must_use]
    pub fn path(&self) -> &Path {
        self.path.as_path()
    }

    /// Signs and atomically stores complete public state.
    ///
    /// # Errors
    ///
    /// Returns signing, serialization, permission, or I/O failure.
    pub fn save(&self, service: &AccessService, signer: &KeyPair) -> Result<(), AccessError> {
        let snapshot = service.snapshot()?;
        let encoded = serde_json::to_vec(&snapshot)?;
        let mut message = Vec::with_capacity(STATE_DOMAIN.len().saturating_add(encoded.len()));
        message.extend_from_slice(STATE_DOMAIN);
        message.extend_from_slice(&encoded);
        let envelope = StateEnvelope {
            snapshot,
            signature: signer.sign(&message)?,
        };
        let bytes = serde_json::to_vec(&envelope)?;
        let parent = self
            .path
            .parent()
            .ok_or_else(|| AccessError::Invalid("state path has no parent".into()))?;
        fs::create_dir_all(parent).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let nonce = net_crypto::random_array::<12>()?;
        let suffix = crate::key::hex(&nonce);
        let temporary = parent.join(format!(".access-state-{suffix}.tmp"));
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        let write_result = file
            .write_all(&bytes)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all());
        if let Err(error) = write_result {
            drop(fs::remove_file(&temporary));
            return Err(AccessError::Invalid(error.to_string()));
        }
        drop(file);
        if let Err(error) = fs::rename(&temporary, &self.path) {
            drop(fs::remove_file(&temporary));
            return Err(AccessError::Invalid(error.to_string()));
        }
        Ok(())
    }

    /// Loads, authenticates, and verifies a service from disk.
    ///
    /// # Errors
    ///
    /// Returns an error for oversized, corrupt, unauthenticated, or invalid
    /// state. No partially valid service is returned.
    pub fn load(&self, server: KeyPair, now: u64) -> Result<AccessService, AccessError> {
        let metadata =
            fs::metadata(&self.path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        if metadata.len() == 0 || metadata.len() > MAX_STATE_BYTES {
            return Err(AccessError::Invalid(
                "state file size is outside limits".into(),
            ));
        }
        let bytes =
            fs::read(&self.path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let envelope: StateEnvelope = serde_json::from_slice(&bytes)?;
        let encoded = serde_json::to_vec(&envelope.snapshot)?;
        let mut message = Vec::with_capacity(STATE_DOMAIN.len().saturating_add(encoded.len()));
        message.extend_from_slice(STATE_DOMAIN);
        message.extend_from_slice(&encoded);
        verify_signature(&server.public_key(), &message, &envelope.signature)?;
        AccessService::restore(server, envelope.snapshot, now)
    }
}
