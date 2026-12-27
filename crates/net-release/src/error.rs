// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Structured release-tooling errors.

use alloc::string::String;
use core::fmt;

/// Error returned by release generation and verification tooling.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReleaseError {
    /// Invalid command-line arguments.
    Usage(String),
    /// Filesystem or process execution failure.
    Io(String),
    /// JSON or manifest serialization failure.
    Serialization(String),
    /// Invalid hex encoding or malformed key/signature.
    Encoding(String),
    /// One-time stateful key index exhausted or inconsistent.
    KeyIndex(String),
    /// Policy, locale, docs, or reference asset validation failed.
    Validation(String),
    /// `net-update` verification or manifest error.
    Update(String),
    /// Cryptographic operation failed.
    Crypto(String),
}

impl fmt::Display for ReleaseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Usage(reason) => write!(f, "usage error: {reason}"),
            Self::Io(reason) => write!(f, "I/O error: {reason}"),
            Self::Serialization(reason) => write!(f, "serialization error: {reason}"),
            Self::Encoding(reason) => write!(f, "encoding error: {reason}"),
            Self::KeyIndex(reason) => write!(f, "offline key-index error: {reason}"),
            Self::Validation(reason) => write!(f, "release validation failed: {reason}"),
            Self::Update(reason) => write!(f, "update manifest error: {reason}"),
            Self::Crypto(reason) => write!(f, "cryptographic error: {reason}"),
        }
    }
}

impl core::error::Error for ReleaseError {}

impl From<net_update::UpdateError> for ReleaseError {
    fn from(error: net_update::UpdateError) -> Self {
        Self::Update(error.to_string())
    }
}
