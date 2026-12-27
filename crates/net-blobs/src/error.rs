// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for blob Merkle verification, storage, compression, and tickets.

use core::fmt;

/// Error returned by `net-blobs`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlobError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed binary encoding, proof, outboard, bitfield, or manifest.
    InvalidEncoding(&'static str),
    /// Requested byte range is out of bounds or not chunk-aligned.
    RangeOutOfBounds,
    /// A chunk or Merkle proof hash did not match the expected root.
    HashMismatch,
    /// A bitfield index is out of range.
    BitfieldOutOfRange,
    /// Compression or decompression failed.
    Compression(&'static str),
    /// Decompression exceeded the declared or configured limit.
    DecompressLimitExceeded,
    /// Compression codec or dictionary is unsupported for this operation.
    UnsupportedCodec(&'static str),
    /// Compression manifest signature verification failed.
    ManifestSignatureInvalid,
    /// Blob ticket verification or authorization failed.
    TicketUnauthorized(&'static str),
    /// Blob ticket capability does not cover the requested range.
    TicketRangeDenied,
    /// Blob was not found in the store.
    BlobNotFound,
    /// Storage quota would be exceeded and eviction could not reclaim enough.
    QuotaExceeded,
    /// Resumable download buffer window is full.
    DownloadWindowFull,
    /// Resumable download is incomplete.
    DownloadIncomplete,
    /// Storage or cryptographic backend failure.
    Backend(&'static str),
}

impl fmt::Display for BlobError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid blob configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid blob encoding: {reason}"),
            Self::RangeOutOfBounds => f.write_str("blob byte range is out of bounds"),
            Self::HashMismatch => f.write_str("blob hash or Merkle proof mismatch"),
            Self::BitfieldOutOfRange => f.write_str("bitfield index out of range"),
            Self::Compression(reason) => write!(f, "blob compression error: {reason}"),
            Self::DecompressLimitExceeded => f.write_str("blob decompression limit exceeded"),
            Self::UnsupportedCodec(reason) => write!(f, "unsupported blob codec: {reason}"),
            Self::ManifestSignatureInvalid => f.write_str("compression manifest signature invalid"),
            Self::TicketUnauthorized(reason) => write!(f, "blob ticket unauthorized: {reason}"),
            Self::TicketRangeDenied => f.write_str("blob ticket range denied"),
            Self::BlobNotFound => f.write_str("blob not found"),
            Self::QuotaExceeded => f.write_str("blob storage quota exceeded"),
            Self::DownloadWindowFull => f.write_str("resumable download window is full"),
            Self::DownloadIncomplete => f.write_str("resumable download is incomplete"),
            Self::Backend(reason) => write!(f, "blob backend error: {reason}"),
        }
    }
}

impl core::error::Error for BlobError {}
