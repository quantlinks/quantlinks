// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Errors for configuration parsing, validation, policy resolution, and plans.

use core::fmt;

use net_auth::AuthError;
use net_envelope::EnvelopeError;

/// Error returned by `net-config`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfigError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// TOML syntax or deserialization failed.
    InvalidToml(String),
    /// An unknown key was encountered.
    UnknownKey(String),
    /// A field failed validation.
    InvalidValue(String),
    /// Unsupported schema version.
    UnsupportedVersion(u32),
    /// Migration failed.
    MigrationFailed(&'static str),
    /// A child policy layer attempted to loosen a parent restriction.
    PolicyLoosened(&'static str),
    /// Effective config violates a system policy restriction.
    PolicyViolation(&'static str),
    /// Policy signature or issuer failed verification.
    PolicySignatureInvalid,
    /// Secret references must be keystore handles, never raw key material.
    SecretReferenceInvalid(&'static str),
    /// Plan generation did not match the current generation.
    GenerationMismatch {
        /// Generation the plan expected.
        expected: u64,
        /// Actual current generation.
        actual: u64,
    },
    /// Serialization failed.
    Serialization(String),
    /// Configuration file I/O failed.
    Io(String),
    /// Authorization error while signing/verifying policy.
    Auth(AuthError),
    /// Envelope/preset validation failed.
    Envelope(EnvelopeError),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid configuration: {reason}"),
            Self::InvalidToml(reason) => write!(f, "invalid TOML: {reason}"),
            Self::UnknownKey(reason) => write!(f, "unknown configuration key: {reason}"),
            Self::InvalidValue(reason) => write!(f, "invalid configuration value: {reason}"),
            Self::UnsupportedVersion(version) => {
                write!(f, "unsupported configuration schema version {version}")
            }
            Self::MigrationFailed(reason) => write!(f, "configuration migration failed: {reason}"),
            Self::PolicyLoosened(field) => write!(f, "policy layer loosens field: {field}"),
            Self::PolicyViolation(reason) => write!(f, "configuration violates policy: {reason}"),
            Self::PolicySignatureInvalid => f.write_str("config policy signature invalid"),
            Self::SecretReferenceInvalid(reason) => write!(f, "invalid secret reference: {reason}"),
            Self::GenerationMismatch { expected, actual } => {
                write!(
                    f,
                    "configuration generation mismatch: expected {expected}, current {actual}"
                )
            }
            Self::Serialization(reason) => write!(f, "configuration serialization error: {reason}"),
            Self::Io(reason) => write!(f, "configuration I/O error: {reason}"),
            Self::Auth(error) => write!(f, "configuration auth error: {error}"),
            Self::Envelope(error) => write!(f, "configuration envelope error: {error}"),
        }
    }
}

impl core::error::Error for ConfigError {}

impl From<AuthError> for ConfigError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl From<EnvelopeError> for ConfigError {
    fn from(error: EnvelopeError) -> Self {
        Self::Envelope(error)
    }
}
