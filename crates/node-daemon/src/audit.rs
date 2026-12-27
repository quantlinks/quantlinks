// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable, tamper-evident control-plane audit log.
//!
//! Control actions that change node policy are rare and security-sensitive.
//! Each record is hash-chained to the previous record and persisted under the
//! daemon state directory so a restart preserves the sequence. The log carries
//! only action metadata (never bearer tokens, session chains, key material, or
//! raw configuration bodies).

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use net_crypto::hash::sha384;
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Name of the persisted audit file under the daemon state directory.
pub const CONTROL_AUDIT_FILE_NAME: &str = "control-audit.json";
/// Maximum retained audit entries in memory and on disk.
pub const MAX_CONTROL_AUDIT_ENTRIES: usize = 4_096;
/// Maximum accepted audit file size.
const MAX_CONTROL_AUDIT_BYTES: u64 = 8 * 1024 * 1024;
/// Stored audit document schema version.
const AUDIT_SCHEMA_VERSION: u32 = 1;
/// Domain separator for the audit entry hash.
const AUDIT_HASH_DOMAIN: &[u8] = b"quantlinks.control-audit.v1";
/// Maximum field lengths accepted by [`ControlAuditLog::record`].
const MAX_FIELD_BYTES: usize = 512;

/// One hash-chained control-plane audit record.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ControlAuditEntry {
    /// Monotonic sequence number within the retained log.
    pub sequence: u64,
    /// Daemon virtual timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Stable action identifier, for example `config.apply.completed`.
    pub action: String,
    /// Required admin capability scope.
    pub scope: String,
    /// `success`, `pending`, `denied`, or `failed`.
    pub outcome: String,
    /// Bounded operator-safe detail without configuration bodies or credentials.
    pub detail: String,
    /// Hash of the previous retained entry, or the genesis hash.
    pub previous_hash: String,
    /// Hash over this entry's fields and `previous_hash`.
    pub entry_hash: String,
}

/// Persisted audit document.
#[derive(Debug, Serialize, Deserialize)]
struct StoredAudit {
    /// Audit document schema version.
    version: u32,
    /// Retained hash-chained entries.
    entries: Vec<ControlAuditEntry>,
}

/// Control-plane audit log, optionally persisted atomically under a state dir.
#[derive(Debug, Clone)]
pub struct ControlAuditLog {
    /// Persistence path; `None` keeps records in memory only.
    path: Option<PathBuf>,
    /// Retained hash-chained entries.
    entries: Vec<ControlAuditEntry>,
}

impl ControlAuditLog {
    /// Creates an in-memory audit log.
    #[must_use]
    pub const fn in_memory() -> Self {
        Self {
            path: None,
            entries: Vec::new(),
        }
    }

    /// Opens or creates the audit log for `state_dir`.
    ///
    /// A malformed, oversized, or hash-chain-invalid file is rejected instead
    /// of silently resetting the audit history.
    ///
    /// # Errors
    ///
    /// Returns a journal error when an existing audit file cannot be read or
    /// fails integrity validation, or when the state directory cannot be used.
    pub fn open(state_dir: Option<&Path>) -> Result<Self, DaemonError> {
        let Some(dir) = state_dir else {
            return Ok(Self::in_memory());
        };
        let path = dir.join(CONTROL_AUDIT_FILE_NAME);
        if !path.exists() {
            return Ok(Self {
                path: Some(path),
                entries: Vec::new(),
            });
        }
        let metadata = fs::metadata(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot inspect control audit log: {error}"))
        })?;
        if metadata.len() > MAX_CONTROL_AUDIT_BYTES {
            return Err(DaemonError::Journal(String::from(
                "control audit log exceeds size limit",
            )));
        }
        let bytes = fs::read(&path).map_err(|error| {
            DaemonError::Journal(format!("cannot read control audit log: {error}"))
        })?;
        let stored: StoredAudit = serde_json::from_slice(&bytes).map_err(|error| {
            DaemonError::Journal(format!("control audit log is malformed: {error}"))
        })?;
        if stored.version != AUDIT_SCHEMA_VERSION {
            return Err(DaemonError::Journal(format!(
                "unsupported control audit schema version {}",
                stored.version
            )));
        }
        if stored.entries.len() > MAX_CONTROL_AUDIT_ENTRIES {
            return Err(DaemonError::Journal(String::from(
                "control audit log exceeds entry limit",
            )));
        }
        verify_chain(&stored.entries)?;
        Ok(Self {
            path: Some(path),
            entries: stored.entries,
        })
    }

    /// Returns the retained audit entries in sequence order.
    #[must_use]
    pub fn entries(&self) -> &[ControlAuditEntry] {
        &self.entries
    }

    /// Appends one audit entry and persists the bounded log atomically.
    ///
    /// # Errors
    ///
    /// Returns an invalid-config error for empty or over-long fields, or a
    /// journal error when the entry cannot be written.
    pub fn record(
        &mut self,
        action: &str,
        scope: &str,
        outcome: &str,
        detail: &str,
        timestamp_ms: u64,
    ) -> Result<ControlAuditEntry, DaemonError> {
        validate_field("action", action)?;
        validate_field("scope", scope)?;
        validate_field("outcome", outcome)?;
        validate_field("detail", detail)?;
        let sequence = self
            .entries
            .last()
            .map_or(1, |entry| entry.sequence.saturating_add(1));
        let previous_hash = self
            .entries
            .last()
            .map_or_else(|| hex(&genesis_hash()), |entry| entry.entry_hash.clone());
        let entry_hash = entry_hash(
            &previous_hash,
            sequence,
            timestamp_ms,
            action,
            scope,
            outcome,
            detail,
        )?;
        let entry = ControlAuditEntry {
            sequence,
            timestamp_ms,
            action: action.to_string(),
            scope: scope.to_string(),
            outcome: outcome.to_string(),
            detail: detail.to_string(),
            previous_hash,
            entry_hash,
        };
        self.entries.push(entry.clone());
        if self.entries.len() > MAX_CONTROL_AUDIT_ENTRIES {
            let excess = self.entries.len().saturating_sub(MAX_CONTROL_AUDIT_ENTRIES);
            self.entries.drain(..excess);
        }
        self.persist()?;
        Ok(entry)
    }

    /// Persists the retained entries atomically with owner-only permissions.
    fn persist(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| {
                DaemonError::Journal(format!("cannot create control audit dir: {error}"))
            })?;
        }
        let stored = StoredAudit {
            version: AUDIT_SCHEMA_VERSION,
            entries: self.entries.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&stored).map_err(|error| {
            DaemonError::Journal(format!("cannot encode control audit log: {error}"))
        })?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > MAX_CONTROL_AUDIT_BYTES {
            return Err(DaemonError::Journal(String::from(
                "control audit log exceeds size limit",
            )));
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, &bytes).map_err(|error| {
            DaemonError::Journal(format!("cannot write control audit log: {error}"))
        })?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _permissions = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|error| {
                DaemonError::Journal(format!("cannot replace control audit log: {error}"))
            })?;
        }
        Ok(())
    }
}

/// Validates one bounded single-line control-audit field.
fn validate_field(name: &str, value: &str) -> Result<(), DaemonError> {
    if value.is_empty() || value.len() > MAX_FIELD_BYTES || value.chars().any(char::is_control) {
        return Err(DaemonError::InvalidConfig(format!(
            "control audit {name} must be 1-{MAX_FIELD_BYTES} printable bytes without control characters"
        )));
    }
    Ok(())
}

/// Verifies consecutive hashes, sequences, and entry hashes in a retained log.
fn verify_chain(entries: &[ControlAuditEntry]) -> Result<(), DaemonError> {
    let mut previous: Option<&ControlAuditEntry> = None;
    for entry in entries {
        if entry.sequence == 0 {
            return Err(DaemonError::Journal(String::from(
                "control audit sequence must be positive",
            )));
        }
        if let Some(prior) = previous {
            if entry.sequence != prior.sequence.saturating_add(1) {
                return Err(DaemonError::Journal(String::from(
                    "control audit sequence gap",
                )));
            }
            if entry.previous_hash != prior.entry_hash {
                return Err(DaemonError::Journal(String::from(
                    "control audit chain mismatch",
                )));
            }
        } else if entry.previous_hash.len() != 96
            || !entry
                .previous_hash
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit())
        {
            return Err(DaemonError::Journal(String::from(
                "control audit previous hash is malformed",
            )));
        }
        let expected = entry_hash(
            &entry.previous_hash,
            entry.sequence,
            entry.timestamp_ms,
            &entry.action,
            &entry.scope,
            &entry.outcome,
            &entry.detail,
        )?;
        if entry.entry_hash != expected {
            return Err(DaemonError::Journal(String::from(
                "control audit entry hash mismatch",
            )));
        }
        previous = Some(entry);
    }
    Ok(())
}

/// Computes the genesis hash for an empty audit chain.
fn genesis_hash() -> [u8; 48] {
    sha384(AUDIT_HASH_DOMAIN).unwrap_or([0_u8; 48])
}

/// Computes one audit entry hash over length-delimited fields.
#[allow(
    clippy::too_many_arguments,
    reason = "the audit hash covers every stored entry field explicitly"
)]
fn entry_hash(
    previous_hash: &str,
    sequence: u64,
    timestamp_ms: u64,
    action: &str,
    scope: &str,
    outcome: &str,
    detail: &str,
) -> Result<String, DaemonError> {
    let mut input = Vec::new();
    input.extend_from_slice(AUDIT_HASH_DOMAIN);
    input.extend_from_slice(previous_hash.as_bytes());
    input.extend_from_slice(&sequence.to_be_bytes());
    input.extend_from_slice(&timestamp_ms.to_be_bytes());
    for field in [action, scope, outcome, detail] {
        let length = u64::try_from(field.len()).map_err(|_| {
            DaemonError::Journal(String::from("control audit field length overflow"))
        })?;
        input.extend_from_slice(&length.to_be_bytes());
        input.extend_from_slice(field.as_bytes());
    }
    let digest = sha384(&input)
        .map_err(|_| DaemonError::Journal(String::from("control audit hash computation failed")))?;
    Ok(hex(&digest))
}

/// Encodes bytes as lowercase hexadecimal.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ignored = write!(&mut out, "{byte:02x}");
    }
    out
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(tag: &str) -> PathBuf {
        let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "quantlinks-audit-{}-{seq}-{tag}",
            std::process::id()
        ))
    }

    #[test]
    fn records_are_hash_chained_and_persist() {
        let dir = temp_dir("persist");
        fs::create_dir_all(&dir).unwrap();
        let mut log = ControlAuditLog::open(Some(&dir)).unwrap();
        let first = log
            .record("config.plan", "session:config", "success", "changes=1", 10)
            .unwrap();
        let second = log
            .record(
                "config.apply.completed",
                "session:config",
                "success",
                "generation=1 changed_keys=1",
                11,
            )
            .unwrap();
        assert_eq!(first.sequence, 1);
        assert_eq!(second.sequence, 2);
        assert_eq!(second.previous_hash, first.entry_hash);

        let reopened = ControlAuditLog::open(Some(&dir)).unwrap();
        assert_eq!(reopened.entries(), log.entries());
        assert_eq!(reopened.entries().len(), 2);
        let _removed = fs::remove_dir_all(&dir);
    }

    #[test]
    fn tampering_is_rejected_on_open() {
        let dir = temp_dir("tamper");
        fs::create_dir_all(&dir).unwrap();
        let mut log = ControlAuditLog::open(Some(&dir)).unwrap();
        let _entry = log
            .record("config.plan", "session:config", "success", "changes=0", 10)
            .unwrap();
        let path = dir.join(CONTROL_AUDIT_FILE_NAME);
        let text = fs::read_to_string(&path).unwrap();
        fs::write(&path, text.replace("changes=0", "changes=9")).unwrap();
        assert!(ControlAuditLog::open(Some(&dir)).is_err());
        let _removed = fs::remove_dir_all(&dir);
    }

    #[test]
    fn rejects_control_characters_and_empty_fields() {
        let mut log = ControlAuditLog::in_memory();
        assert!(
            log.record("config.plan", "session:config", "success", "a\nb", 1)
                .is_err()
        );
        assert!(
            log.record("", "session:config", "success", "detail", 1)
                .is_err()
        );
        assert_eq!(log.entries(), &[]);
    }
}
