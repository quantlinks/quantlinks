// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for redacted observability and support bundles.

use alloc::string::String;
use core::fmt;

/// Error returned by `net-obs`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObsError {
    /// Invalid observability configuration.
    InvalidConfig(String),
    /// A redaction or approval invariant was violated.
    RedactionViolation(String),
    /// Serialization failed.
    Serialization(String),
    /// OTLP export failed.
    Export(String),
    /// Support-bundle validation or writing failed.
    Bundle(String),
    /// Filesystem operation failed.
    Io(String),
}

impl fmt::Display for ObsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid observability config: {reason}"),
            Self::RedactionViolation(reason) => write!(f, "redaction violation: {reason}"),
            Self::Serialization(reason) => write!(f, "observability serialization error: {reason}"),
            Self::Export(reason) => write!(f, "OTLP export error: {reason}"),
            Self::Bundle(reason) => write!(f, "support bundle error: {reason}"),
            Self::Io(reason) => write!(f, "observability I/O error: {reason}"),
        }
    }
}

impl core::error::Error for ObsError {}
