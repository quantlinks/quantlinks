// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for CRDT sync, signed event logs, projections, and receipts.

use core::fmt;

/// Error returned by `net-sync`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SyncError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed binary encoding or event payload.
    InvalidEncoding(&'static str),
    /// CRDT backend operation failed.
    CrdtBackend(&'static str),
    /// Signature verification failed.
    SignatureInvalid,
    /// Event log sequence or chain validation failed.
    InvalidChain(&'static str),
    /// Snapshot or checkpoint verification failed.
    SnapshotInvalid(&'static str),
    /// Attachment handle does not match blob content.
    AttachmentMismatch,
    /// Delivery receipt replay or non-monotonic acknowledgement.
    ReceiptInvalid(&'static str),
    /// Authorization failure for a sync operation.
    Unauthorized(&'static str),
    /// Persistent sync store I/O failure.
    Io(&'static str),
}

impl fmt::Display for SyncError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid sync configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid sync encoding: {reason}"),
            Self::CrdtBackend(reason) => write!(f, "CRDT backend error: {reason}"),
            Self::SignatureInvalid => f.write_str("sync signature verification failed"),
            Self::InvalidChain(reason) => write!(f, "invalid event chain: {reason}"),
            Self::SnapshotInvalid(reason) => write!(f, "invalid snapshot: {reason}"),
            Self::AttachmentMismatch => f.write_str("attachment handle mismatch"),
            Self::ReceiptInvalid(reason) => write!(f, "invalid delivery receipt: {reason}"),
            Self::Unauthorized(reason) => write!(f, "sync operation unauthorized: {reason}"),
            Self::Io(reason) => write!(f, "sync persistence I/O error: {reason}"),
        }
    }
}

impl core::error::Error for SyncError {}
