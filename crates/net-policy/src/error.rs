// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Errors for `PolicyBundle` parsing, validation, merging, and signing.

use core::fmt;

/// Error returned by `net-policy` operations.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PolicyError {
    /// The bundle schema or field values are invalid.
    InvalidBundle(&'static str),
    /// A child layer attempted to loosen a parent restriction.
    PolicyLoosened(&'static str),
    /// Serialization/deserialization failed.
    Serialization(String),
    /// The bundle version is unsupported.
    UnsupportedVersion(u32),
    /// A signature or issuer failed verification.
    InvalidSignature,
    /// Hex or signed-bundle encoding was malformed.
    InvalidEncoding(&'static str),
    /// Cryptographic backend failure.
    CryptographicFailure,
}

impl fmt::Display for PolicyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidBundle(reason) => write!(f, "invalid policy bundle: {reason}"),
            Self::PolicyLoosened(field) => write!(f, "child policy loosens parent field: {field}"),
            Self::Serialization(reason) => write!(f, "policy serialization error: {reason}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported policy bundle version {version}")
            }
            Self::InvalidSignature => f.write_str("policy bundle signature verification failed"),
            Self::InvalidEncoding(reason) => write!(f, "invalid policy encoding: {reason}"),
            Self::CryptographicFailure => f.write_str("cryptographic backend failure"),
        }
    }
}

impl core::error::Error for PolicyError {}
