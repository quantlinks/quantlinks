// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for the E0 constrained plane.

use core::fmt;

/// Error returned by `net-constrained`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConstrainedError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed binary encoding or frame.
    InvalidEncoding(&'static str),
    /// A policy or envelope guard rejected the operation.
    PolicyRejected(&'static str),
    /// Cryptographic operation failed.
    Crypto(&'static str),
    /// Ceremony or identity verification failed.
    AuthenticationFailed,
    /// A message or sequence was rejected by the sequence window/dedupe.
    SequenceRejected(&'static str),
    /// Per-source rate limit rejected the parcel.
    RateLimited,
    /// Custody quota would be exceeded.
    QuotaExceeded,
    /// Requested parcel was not found.
    ParcelNotFound,
    /// A duty-cycle hook rejected or throttled transmission.
    DutyCycleExceeded,
    /// A virtual-time or negotiation operation timed out.
    Timeout,
    /// Requested route could not be completed.
    RouteUnavailable,
}

impl fmt::Display for ConstrainedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid constrained config: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid constrained encoding: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "constrained policy rejected: {reason}"),
            Self::Crypto(reason) => write!(f, "constrained crypto error: {reason}"),
            Self::AuthenticationFailed => f.write_str("ceremony or identity authentication failed"),
            Self::SequenceRejected(reason) => write!(f, "sequence rejected: {reason}"),
            Self::RateLimited => f.write_str("per-source rate limit exceeded"),
            Self::QuotaExceeded => f.write_str("custody quota exceeded"),
            Self::ParcelNotFound => f.write_str("parcel not found in custody"),
            Self::DutyCycleExceeded => f.write_str("duty-cycle budget exceeded"),
            Self::Timeout => f.write_str("constrained operation timed out"),
            Self::RouteUnavailable => f.write_str("constrained route unavailable"),
        }
    }
}

impl core::error::Error for ConstrainedError {}
