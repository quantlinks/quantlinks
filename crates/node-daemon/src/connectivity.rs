// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Persistent offline/pause connectivity intent.
//!
//! The daemon persists whether networking is intended to be paused so a crash
//! or restart cannot silently resume traffic. This module owns the validated
//! intent state; transport teardown and resume are wired by the daemon.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    reason = "small persisted intent state with documented public API"
)]

use alloc::string::String;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// File name for persisted connectivity intent.
pub const CONNECTIVITY_FILE_NAME: &str = "connectivity.json";
/// Maximum pause-reason bytes.
pub const MAX_PAUSE_REASON_BYTES: usize = 160;

/// Whether the node intends to perform network traffic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum ConnectivityMode {
    /// Normal networking.
    Online,
    /// Networking paused; local admin stays available.
    Paused {
        /// Pause start timestamp in milliseconds.
        since_ms: u64,
        /// Short reason shown to the operator.
        reason: String,
    },
}

/// Persisted connectivity intent with fail-safe corruption handling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectivityStore {
    mode: ConnectivityMode,
    recovered_from_corruption: bool,
}

fn valid_reason(reason: &str) -> bool {
    !reason.is_empty()
        && reason.len() <= MAX_PAUSE_REASON_BYTES
        && !reason.chars().any(|ch| ch < ' ' || ch == '\u{7f}')
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), DaemonError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| DaemonError::Io(String::from("cannot create connectivity directory")))?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, bytes)
        .map_err(|_| DaemonError::Io(String::from("cannot write connectivity state")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        drop(fs::set_permissions(
            &temp,
            fs::Permissions::from_mode(0o600),
        ));
    }
    fs::rename(&temp, path)
        .map_err(|_| DaemonError::Io(String::from("cannot persist connectivity state")))?;
    Ok(())
}

impl Default for ConnectivityStore {
    fn default() -> Self {
        Self {
            mode: ConnectivityMode::Online,
            recovered_from_corruption: false,
        }
    }
}

impl ConnectivityStore {
    /// Loads persisted connectivity intent. Missing state starts online; a
    /// corrupt or unsupported file fails safe to paused.
    #[must_use]
    pub fn open(state_dir: &Path) -> Self {
        let path = state_dir.join(CONNECTIVITY_FILE_NAME);
        match fs::read(&path) {
            Ok(bytes) if bytes.len() <= 4096 => {
                match serde_json::from_slice::<ConnectivityMode>(&bytes) {
                    Ok(ConnectivityMode::Paused { since_ms, reason }) if valid_reason(&reason) => {
                        Self {
                            mode: ConnectivityMode::Paused { since_ms, reason },
                            recovered_from_corruption: false,
                        }
                    }
                    Ok(ConnectivityMode::Online) => Self::default(),
                    _ => Self::fail_safe_paused(),
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Ok(_) | Err(_) => Self::fail_safe_paused(),
        }
    }

    fn fail_safe_paused() -> Self {
        Self {
            mode: ConnectivityMode::Paused {
                since_ms: 0,
                reason: String::from("connectivity state corrupt"),
            },
            recovered_from_corruption: true,
        }
    }

    /// Returns the current intent.
    #[must_use]
    pub const fn mode(&self) -> &ConnectivityMode {
        &self.mode
    }

    /// Returns whether loading recovered from corrupt state.
    #[must_use]
    pub const fn recovered_from_corruption(&self) -> bool {
        self.recovered_from_corruption
    }

    /// Returns whether networking is intended paused.
    #[must_use]
    pub const fn is_paused(&self) -> bool {
        matches!(self.mode, ConnectivityMode::Paused { .. })
    }

    /// Sets paused intent, validates the reason, and persists it.
    ///
    /// # Errors
    ///
    /// Returns validation or I/O errors.
    pub fn pause(
        &mut self,
        state_dir: &Path,
        reason: &str,
        now_ms: u64,
    ) -> Result<(), DaemonError> {
        if !valid_reason(reason) {
            return Err(DaemonError::Operation(String::from(
                "pause reason must be 1-160 printable bytes",
            )));
        }
        let mode = ConnectivityMode::Paused {
            since_ms: now_ms,
            reason: reason.to_string(),
        };
        Self::save_mode(state_dir, &mode)?;
        self.mode = mode;
        self.recovered_from_corruption = false;
        Ok(())
    }

    /// Resumes networking intent and persists it.
    ///
    /// # Errors
    ///
    /// Returns I/O errors.
    pub fn resume(&mut self, state_dir: &Path) -> Result<(), DaemonError> {
        let mode = ConnectivityMode::Online;
        Self::save_mode(state_dir, &mode)?;
        self.mode = mode;
        self.recovered_from_corruption = false;
        Ok(())
    }

    fn save_mode(state_dir: &Path, mode: &ConnectivityMode) -> Result<(), DaemonError> {
        let bytes = serde_json::to_vec(mode).map_err(|_| {
            DaemonError::Operation(String::from("cannot encode connectivity state"))
        })?;
        write_atomic(&state_dir.join(CONNECTIVITY_FILE_NAME), &bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::{CONNECTIVITY_FILE_NAME, ConnectivityMode, ConnectivityStore};

    #[test]
    fn pause_persists_and_resume_clears() {
        let dir = std::env::temp_dir().join(format!("ql-conn-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).expect("dir");
        let mut store = ConnectivityStore::open(&dir);
        assert!(!store.is_paused());
        store.pause(&dir, "user requested", 42).expect("pause");
        assert!(store.is_paused());
        let reloaded = ConnectivityStore::open(&dir);
        assert_eq!(
            reloaded.mode(),
            &ConnectivityMode::Paused {
                since_ms: 42,
                reason: String::from("user requested")
            }
        );
        let mut resumed = reloaded;
        resumed.resume(&dir).expect("resume");
        assert!(!ConnectivityStore::open(&dir).is_paused());
        assert!(store.pause(&dir, "", 0).is_err());
        assert!(store.pause(&dir, &"x".repeat(200), 0).is_err());
        drop(std::fs::remove_dir_all(&dir));
    }

    #[test]
    fn corrupt_state_fails_safe_paused() {
        let dir = std::env::temp_dir().join(format!("ql-conn-bad-{}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).expect("dir");
        std::fs::write(dir.join(CONNECTIVITY_FILE_NAME), b"{bad").expect("write");
        let store = ConnectivityStore::open(&dir);
        assert!(store.is_paused());
        assert!(store.recovered_from_corruption());
        drop(std::fs::remove_dir_all(&dir));
    }
}
