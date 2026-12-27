// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for durable E0 custody storage.

use core::fmt;

/// Error returned by `net-parcel`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParcelError {
    /// Invalid configuration.
    InvalidConfig(&'static str),
    /// Malformed stored record or bundle.
    InvalidEncoding(&'static str),
    /// Policy rejected the parcel (for example already expired).
    PolicyRejected(&'static str),
    /// Sequence window or duplicate message id rejection.
    SequenceRejected(&'static str),
    /// Store quota would be exceeded.
    QuotaExceeded,
    /// Requested parcel or bundle was not found.
    NotFound,
    /// Storage backend failure.
    Backend(&'static str),
}

impl fmt::Display for ParcelError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid parcel storage config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid parcel encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "parcel policy rejected: {reason}"),
            Self::SequenceRejected(reason) => write!(f, "parcel sequence rejected: {reason}"),
            Self::QuotaExceeded => f.write_str("parcel storage quota exceeded"),
            Self::NotFound => f.write_str("parcel or bundle not found"),
            Self::Backend(reason) => write!(f, "parcel storage backend error: {reason}"),
        }
    }
}

impl core::error::Error for ParcelError {}
