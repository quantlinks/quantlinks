// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Session credential file loading and no-secret-printing validation.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::{CliError, CliErrorKind};

/// Maximum accepted session credential file size.
pub const MAX_SESSION_FILE_BYTES: usize = 1_048_576;

/// Per-launch session credentials issued by `netd` at startup.
///
/// `Debug` redacts token and chain material so it can never appear in logs.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SessionCredentials {
    /// Per-launch bearer token for local socket/Named Pipe auth.
    bearer_token: String,
    /// Admin session chain scoped `session:*`.
    admin_chain: Vec<u8>,
    /// Attenuated read-only chain scoped `session:read`.
    read_only_chain: Vec<u8>,
}

impl fmt::Debug for SessionCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SessionCredentials")
            .field("bearer_token", &"[redacted]")
            .field("admin_chain_len", &self.admin_chain.len())
            .field("read_only_chain_len", &self.read_only_chain.len())
            .finish()
    }
}

impl SessionCredentials {
    /// Creates validated credentials from parts.
    ///
    /// # Errors
    ///
    /// Returns [`CliErrorKind::Credentials`] for empty/invalid fields.
    pub fn from_parts(
        bearer_token: String,
        admin_chain: Vec<u8>,
        read_only_chain: Vec<u8>,
    ) -> Result<Self, CliError> {
        if bearer_token.len() < 32
            || !bearer_token
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(CliError::new(
                CliErrorKind::Credentials,
                "session bearer token must be >= 32 lowercase hex characters",
            ));
        }
        if admin_chain.is_empty() || read_only_chain.is_empty() {
            return Err(CliError::new(
                CliErrorKind::Credentials,
                "session chains must be non-empty",
            ));
        }
        Ok(Self {
            bearer_token,
            admin_chain,
            read_only_chain,
        })
    }

    /// Loads credentials from a user-only JSON session file.
    ///
    /// # Errors
    ///
    /// Returns [`CliErrorKind::Credentials`] for missing/insecure/malformed
    /// credential files.
    pub fn load(path: &Path) -> Result<Self, CliError> {
        let metadata = fs::metadata(path).map_err(|error| {
            CliError::new(
                CliErrorKind::Credentials,
                alloc::format!("cannot read session file {}: {error}", path.display()),
            )
        })?;
        if metadata.len() > u64::try_from(MAX_SESSION_FILE_BYTES).unwrap_or(u64::MAX) {
            return Err(CliError::new(
                CliErrorKind::Credentials,
                "session file exceeds size bound",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = metadata.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(CliError::new(
                    CliErrorKind::Credentials,
                    alloc::format!(
                        "session file {} must be user-only (0600), got mode {:o}",
                        path.display(),
                        mode
                    ),
                ));
            }
        }
        let bytes = fs::read(path).map_err(|error| {
            CliError::new(
                CliErrorKind::Credentials,
                alloc::format!("cannot read session file {}: {error}", path.display()),
            )
        })?;
        let parsed: Self = serde_json::from_slice(&bytes).map_err(|error| {
            CliError::new(
                CliErrorKind::Credentials,
                alloc::format!("malformed session file: {error}"),
            )
        })?;
        let _validated = Self::from_parts(
            parsed.bearer_token.clone(),
            parsed.admin_chain.clone(),
            parsed.read_only_chain.clone(),
        )?;
        Ok(parsed)
    }

    /// Returns the bearer token for request envelopes.
    #[must_use]
    pub fn bearer_token(&self) -> &str {
        &self.bearer_token
    }

    /// Returns the admin session chain for mutations/plan.
    #[must_use]
    pub fn admin_chain(&self) -> &[u8] {
        &self.admin_chain
    }

    /// Returns the attenuated read-only chain for reads.
    #[must_use]
    pub fn read_only_chain(&self) -> &[u8] {
        &self.read_only_chain
    }
}
