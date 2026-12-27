// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for DHT records, unannounce, rendezvous, and mesh routing.

use core::fmt;

/// Error returned by `net-overlay`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OverlayError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed binary encoding or record payload.
    InvalidEncoding(&'static str),
    /// The operating envelope forbids DHT discovery (below E2).
    DhtCutoff(&'static str),
    /// A hard cutoff or routing policy rejected the operation.
    PolicyRejected(&'static str),
    /// Signature verification failed.
    SignatureInvalid,
    /// Record key does not match its derivation or signer.
    RecordKeyMismatch,
    /// Mutable record sequence rollback or duplicate sequence.
    SeqRollback {
        /// Existing stored sequence.
        existing: u64,
        /// Incoming rejected sequence.
        incoming: u64,
    },
    /// Record was not found.
    RecordNotFound,
    /// Unannounce attempted more than once in one suspend cycle.
    UnannounceAlreadyAttempted,
    /// Mesh tree or routing state is invalid.
    MeshInvalid(&'static str),
    /// Guard isolation could not provide a long-lived guard.
    GuardUnavailable(&'static str),
    /// Tunnel state machine or cell operation is invalid.
    TunnelInvalid(&'static str),
    /// Friend-to-friend allowlist rejected the peer.
    F2fRejected,
    /// Requested route could not be completed.
    RouteUnavailable,
}

impl fmt::Display for OverlayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid overlay configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid overlay encoding: {reason}"),
            Self::DhtCutoff(reason) => write!(f, "DHT cutoff: {reason}"),
            Self::PolicyRejected(reason) => write!(f, "overlay policy rejected: {reason}"),
            Self::SignatureInvalid => f.write_str("overlay signature invalid"),
            Self::RecordKeyMismatch => f.write_str("DHT record key does not match derivation"),
            Self::SeqRollback { existing, incoming } => {
                write!(
                    f,
                    "DHT mutable record sequence rollback: existing {existing}, incoming {incoming}"
                )
            }
            Self::RecordNotFound => f.write_str("DHT record not found"),
            Self::UnannounceAlreadyAttempted => {
                f.write_str("unannounce already attempted in this suspend cycle")
            }
            Self::MeshInvalid(reason) => write!(f, "invalid mesh state: {reason}"),
            Self::GuardUnavailable(reason) => write!(f, "guard unavailable: {reason}"),
            Self::TunnelInvalid(reason) => write!(f, "invalid tunnel state: {reason}"),
            Self::F2fRejected => f.write_str("friend-to-friend allowlist rejected peer"),
            Self::RouteUnavailable => f.write_str("overlay route unavailable"),
        }
    }
}

impl core::error::Error for OverlayError {}
