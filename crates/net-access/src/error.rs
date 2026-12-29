// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Access errors.

use core::fmt;

/// Failure to authenticate, authorize, or validate access state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessError {
    /// A signature or key did not authenticate the signed value.
    Authentication,
    /// The grant, session, pairing, or ticket has expired.
    Expired,
    /// The grant or session was revoked.
    Revoked,
    /// A peer presented older or less complete revocation state.
    Rollback,
    /// The operation is outside the granted capability or resource.
    Denied,
    /// A connection binding did not match the session.
    BindingMismatch,
    /// A request was malformed or outside its limits.
    Invalid(String),
    /// A resource revision did not match the committed value.
    Conflict,
    /// The typed change requires owner-presence approval.
    ApprovalRequired,
    /// An interactive stream ended or could not start.
    Relay(crate::relay::EndReason),
    /// Cryptographic provider failure.
    Crypto(String),
    /// Serialization failure.
    Encoding(String),
    /// The carrier failed or timed out. The request may be retried.
    Transport(String),
    /// Durable storage failed. The change was not committed.
    Storage(String),
}

impl fmt::Display for AccessError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Authentication => formatter.write_str("authentication failed"),
            Self::Expired => formatter.write_str("authorization expired"),
            Self::Revoked => formatter.write_str("authorization was revoked"),
            Self::Rollback => formatter.write_str("revocation state went backwards"),
            Self::Denied => formatter.write_str("operation is not granted"),
            Self::BindingMismatch => formatter.write_str("connection binding does not match"),
            Self::Invalid(message) => write!(formatter, "invalid request: {message}"),
            Self::Conflict => formatter.write_str("resource revision conflicts"),
            Self::ApprovalRequired => formatter.write_str("owner approval is required"),
            Self::Relay(reason) => write!(formatter, "{reason}"),
            Self::Crypto(message) => write!(formatter, "cryptographic failure: {message}"),
            Self::Encoding(message) => write!(formatter, "encoding failure: {message}"),
            Self::Transport(message) => write!(formatter, "transport failure: {message}"),
            Self::Storage(message) => write!(formatter, "storage failure: {message}"),
        }
    }
}

impl core::error::Error for AccessError {}

impl From<net_crypto::Error> for AccessError {
    fn from(error: net_crypto::Error) -> Self {
        Self::Crypto(error.to_string())
    }
}

impl From<serde_json::Error> for AccessError {
    fn from(error: serde_json::Error) -> Self {
        Self::Encoding(error.to_string())
    }
}
