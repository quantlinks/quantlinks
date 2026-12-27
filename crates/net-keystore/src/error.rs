// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Errors for key custody, unlock, rotation, recovery, and backends.

use core::fmt;

/// Error returned by `net-keystore`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeystoreError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Invalid key identifier.
    InvalidKeyId(&'static str),
    /// Key does not exist.
    KeyNotFound,
    /// Key identifier already exists.
    KeyExists,
    /// Key is locked and requires unlock.
    Locked,
    /// User session expired.
    SessionExpired,
    /// User session was idle beyond the timeout.
    IdleTimeout,
    /// Passphrase or authentication failed.
    AuthenticationFailed,
    /// OS or mock keystore backend failed.
    Backend(String),
    /// Cryptographic operation failed.
    Crypto(&'static str),
    /// Argon2id derivation failed.
    Argon2(&'static str),
    /// Recovery share operation failed.
    Recovery(&'static str),
    /// Backend data was malformed.
    InvalidBackendData(&'static str),
    /// Memory protection helper failed.
    MemoryProtection(&'static str),
}

impl fmt::Display for KeystoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid keystore config: {reason}"),
            Self::InvalidKeyId(reason) => write!(f, "invalid key id: {reason}"),
            Self::KeyNotFound => f.write_str("key not found"),
            Self::KeyExists => f.write_str("key already exists"),
            Self::Locked => f.write_str("key is locked"),
            Self::SessionExpired => f.write_str("unlocked key session expired"),
            Self::IdleTimeout => f.write_str("unlocked key session idle timeout"),
            Self::AuthenticationFailed => f.write_str("keystore authentication failed"),
            Self::Backend(reason) => write!(f, "keystore backend error: {reason}"),
            Self::Crypto(reason) => write!(f, "keystore crypto error: {reason}"),
            Self::Argon2(reason) => write!(f, "argon2id error: {reason}"),
            Self::Recovery(reason) => write!(f, "recovery share error: {reason}"),
            Self::InvalidBackendData(reason) => {
                write!(f, "invalid keystore backend data: {reason}")
            }
            Self::MemoryProtection(reason) => write!(f, "memory protection error: {reason}"),
        }
    }
}

impl core::error::Error for KeystoreError {}
