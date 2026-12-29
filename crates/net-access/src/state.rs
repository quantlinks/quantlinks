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

/// Flushes directory entries so a completed rename survives power loss.
///
/// # Errors
///
/// Returns the I/O failure when the directory cannot be flushed.
pub fn sync_directory(directory: &Path) -> Result<(), AccessError> {
    #[cfg(unix)]
    {
        let directory = if directory.as_os_str().is_empty() {
            Path::new(".")
        } else {
            directory
        };
        fs::File::open(directory)
            .and_then(|handle| handle.sync_all())
            .map_err(|error| AccessError::Invalid(error.to_string()))
    }
    #[cfg(not(unix))]
    {
        // Windows offers no portable directory handle flush.
        let _directory = directory;
        Ok(())
    }
}

/// Returns the exact snapshot bytes inside a state envelope, so signatures
/// are checked over what was written and not over a re-encoded value.
fn raw_snapshot(bytes: &[u8]) -> Option<&[u8]> {
    const OPEN: &[u8] = b"{\"snapshot\":";
    const CLOSE: &[u8] = b",\"signature\":";
    let body = bytes.strip_prefix(OPEN)?.strip_suffix(b"}")?;
    let end = body.windows(CLOSE.len()).rposition(|part| part == CLOSE)?;
    body.get(..end)
}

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
        self.save_snapshot(&snapshot, signer)
    }

    /// Signs and atomically stores a complete public state snapshot. This is
    /// used by a live service after a committed mutation.
    ///
    /// # Errors
    ///
    /// Returns signing, serialization, permission, or I/O failure.
    pub fn save_snapshot(
        &self,
        snapshot: &AccessSnapshot,
        signer: &KeyPair,
    ) -> Result<(), AccessError> {
        let revocation_epoch = snapshot.revocation_epoch;
        let encoded = serde_json::to_vec(snapshot)?;
        let mut message = Vec::with_capacity(STATE_DOMAIN.len().saturating_add(encoded.len()));
        message.extend_from_slice(STATE_DOMAIN);
        message.extend_from_slice(&encoded);
        let envelope = StateEnvelope {
            snapshot: snapshot.clone(),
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
        sync_directory(parent)?;
        self.persist_epoch(revocation_epoch)?;
        Ok(())
    }

    /// Persists the greatest revocation epoch separately so restoring an
    /// older valid signed state file cannot make revoked grants usable.
    fn persist_epoch(&self, epoch: u64) -> Result<(), AccessError> {
        let existing = self.read_epoch()?.unwrap_or(0);
        if existing > epoch {
            return Ok(());
        }
        let path = self.epoch_path();
        let nonce = net_crypto::random_array::<12>()?;
        let temporary = path.with_extension(format!("epoch-{}.tmp", crate::key::hex(&nonce)));
        let mut options = OpenOptions::new();
        options.create(true).write(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        file.write_all(epoch.to_string().as_bytes())
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all())
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        drop(file);
        fs::rename(&temporary, &path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        if let Some(parent) = path.parent() {
            sync_directory(parent)?;
        }
        Ok(())
    }

    /// Verifies legacy state for migration. Version 1 objects are signed by
    /// their senders and cannot be converted, so they stay in the old file.
    pub fn read_for_migration(
        &self,
        server: &crate::PublicKey,
    ) -> Result<(AccessSnapshot, usize), AccessError> {
        if fs::metadata(&self.path)?.len() > MAX_STATE_BYTES {
            return Err(AccessError::Invalid("state file is too large".into()));
        }
        let bytes = fs::read(&self.path)?;
        let mut envelope: serde_json::Value = serde_json::from_slice(&bytes)?;
        let raw = raw_snapshot(&bytes)
            .ok_or_else(|| AccessError::Encoding("legacy state layout is unknown".into()))?;
        let signature: SignatureBytes = serde_json::from_value(
            envelope
                .get_mut("signature")
                .map(serde_json::Value::take)
                .unwrap_or_default(),
        )?;
        let mut message = STATE_DOMAIN.to_vec();
        message.extend_from_slice(raw);
        verify_signature(server, &message, &signature)?;
        let mut value = envelope
            .get_mut("snapshot")
            .map(serde_json::Value::take)
            .unwrap_or_default();
        let fields = value
            .as_object_mut()
            .ok_or_else(|| AccessError::Encoding("legacy state is not an object".into()))?;
        let dropped = fields
            .get("objects")
            .and_then(serde_json::Value::as_array)
            .map_or(0, Vec::len);
        for name in ["objects", "outbox"] {
            fields.insert(name.into(), serde_json::Value::Array(Vec::new()));
        }
        let snapshot: AccessSnapshot = serde_json::from_value(value)?;
        if self
            .read_epoch()?
            .is_some_and(|epoch| epoch > snapshot.revocation_epoch)
        {
            return Err(AccessError::Revoked);
        }
        Ok((snapshot, dropped))
    }

    fn epoch_path(&self) -> PathBuf {
        let mut path = self.path.as_os_str().to_os_string();
        path.push(".epoch");
        PathBuf::from(path)
    }

    fn read_epoch(&self) -> Result<Option<u64>, AccessError> {
        let path = self.epoch_path();
        if !path.exists() {
            return Ok(None);
        }
        let text =
            fs::read_to_string(&path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let epoch = text
            .trim()
            .parse::<u64>()
            .map_err(|_| AccessError::Invalid("revocation epoch marker is invalid".into()))?;
        Ok(Some(epoch))
    }

    /// Loads, authenticates, and verifies a service from disk.
    ///
    /// # Errors
    ///
    /// Returns an error for oversized, corrupt, unauthenticated, or invalid
    /// state. No partially valid service is returned.
    pub fn load(&self, server: KeyPair, now: u64) -> Result<AccessService, AccessError> {
        let owner = server.public_key();
        self.load_with_authority(owner, server, now)
    }

    /// Loads and verifies state for a service whose owner authority key is
    /// separate from the daemon-held service signing key.
    ///
    /// # Errors
    ///
    /// Returns an error for oversized, corrupt, unauthenticated, or invalid
    /// state, including a stale revocation epoch.
    pub fn load_with_authority(
        &self,
        owner: crate::key::PublicKey,
        server: KeyPair,
        now: u64,
    ) -> Result<AccessService, AccessError> {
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
        if let Some(persisted) = self.read_epoch()?
            && persisted > envelope.snapshot.revocation_epoch
        {
            return Err(AccessError::Revoked);
        }
        let encoded = match raw_snapshot(&bytes) {
            Some(raw) => raw.to_vec(),
            None => serde_json::to_vec(&envelope.snapshot)?,
        };
        let mut message = Vec::with_capacity(STATE_DOMAIN.len().saturating_add(encoded.len()));
        message.extend_from_slice(STATE_DOMAIN);
        message.extend_from_slice(&encoded);
        verify_signature(&server.public_key(), &message, &envelope.signature)?;
        let epoch = envelope.snapshot.revocation_epoch;
        let service = AccessService::restore_with_authority(owner, server, envelope.snapshot, now)?;
        self.persist_epoch(epoch)?;
        Ok(service)
    }
}
