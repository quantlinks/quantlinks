// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Per-launch local session bearer tokens and re-exported OS peer credential
//! validation primitives.

use alloc::string::String;
use core::fmt;

use crate::error::DaemonError;

pub use net_local_ipc::{PeerCredentials, PeerValidator};

/// Number of random bytes in a launch session token.
pub const SESSION_TOKEN_BYTES: usize = 32;

/// Per-launch bearer token issued for local socket and loopback web clients.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken {
    /// Hex-encoded token secret.
    secret: String,
}

impl SessionToken {
    /// Generates a new random launch token.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] if OS randomness is unavailable.
    pub fn generate() -> Result<Self, DaemonError> {
        let bytes = net_crypto::random_array::<SESSION_TOKEN_BYTES>()
            .map_err(|_| DaemonError::Identity(String::from("launch token RNG failed")))?;
        Ok(Self {
            secret: hex_encode(&bytes),
        })
    }

    /// Parses a token from its hex form (minimum 32 lowercase hex chars).
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::InvalidConfig`] for malformed tokens.
    pub fn parse(secret: &str) -> Result<Self, DaemonError> {
        if secret.len() < 32
            || !secret
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(DaemonError::InvalidConfig(String::from(
                "session token must be at least 32 lowercase hex characters",
            )));
        }
        Ok(Self {
            secret: String::from(secret),
        })
    }

    /// Validates a presented bearer token in constant time.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::UnauthorizedSession`] on a missing/wrong token.
    pub fn validate(&self, candidate: &str) -> Result<(), DaemonError> {
        if constant_time_eq(self.secret.as_bytes(), candidate.as_bytes()) {
            Ok(())
        } else {
            Err(DaemonError::UnauthorizedSession(String::from(
                "invalid launch bearer token",
            )))
        }
    }

    /// Exposes the token to an in-process launch handshake client.
    #[must_use]
    pub fn expose(&self) -> &str {
        &self.secret
    }
}

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken([redacted])")
    }
}

/// Encodes bytes as lowercase hexadecimal.
fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let high = usize::from(*byte >> 4);
        let low = usize::from(*byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Constant-time byte comparison for secrets.
fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0_u8;
    for (lhs, rhs) in left.iter().zip(right.iter()) {
        diff |= lhs ^ rhs;
    }
    diff == 0
}
