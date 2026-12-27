// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for site resolution, manifests, assets, bundles, and tables.

use core::fmt;

use net_auth::AuthError;
use net_blobs::BlobError;
use net_sync::SyncError;

/// Error returned by `net-web`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed CBOR, URL, bundle, or table encoding.
    InvalidEncoding(&'static str),
    /// A `p2p://` URL was malformed or used an unsupported identifier.
    InvalidUrl(&'static str),
    /// A site manifest failed schema validation.
    ManifestInvalid(&'static str),
    /// A manifest signature failed verification.
    ManifestSignatureInvalid,
    /// A manifest did not match the requested site identifier.
    ManifestMismatch(&'static str),
    /// The site was not found in cache or an injected directory.
    SiteNotFound,
    /// Offline resolution missed the local cache.
    OfflineMiss,
    /// The requested asset path is absent from the manifest.
    AssetNotFound,
    /// A requested asset range was malformed or not chunk-aligned.
    RangeRejected(&'static str),
    /// Asset bytes did not match the manifest/Merkle root.
    AssetHashMismatch,
    /// A bundle is not recommended for this content type or link.
    BundleNotRecommended,
    /// A bundle failed cached-manifest or compression verification.
    BundleInvalid(&'static str),
    /// An E0 parcel plan exceeded the configured budget.
    FrameTooLarge,
    /// A write was rejected by the site's UCAN write policy.
    WriteUnauthorized(&'static str),
    /// The delegated capability or chain was rejected.
    Auth(AuthError),
    /// A blob operation failed.
    Blob(BlobError),
    /// A CRDT sync operation failed.
    Sync(SyncError),
    /// A live gateway transport or I/O operation failed.
    Io(&'static str),
    /// A live HTTP/3 or TLS transport operation failed.
    Transport(String),
}

impl fmt::Display for WebError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid web configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid web encoding: {reason}"),
            Self::InvalidUrl(reason) => write!(f, "invalid p2p URL: {reason}"),
            Self::ManifestInvalid(reason) => write!(f, "invalid site manifest: {reason}"),
            Self::ManifestSignatureInvalid => f.write_str("site manifest signature invalid"),
            Self::ManifestMismatch(reason) => write!(f, "site manifest mismatch: {reason}"),
            Self::SiteNotFound => f.write_str("site not found in local cache or directory"),
            Self::OfflineMiss => f.write_str("site is not available offline in local cache"),
            Self::AssetNotFound => f.write_str("asset not found in site manifest"),
            Self::RangeRejected(reason) => write!(f, "asset range rejected: {reason}"),
            Self::AssetHashMismatch => f.write_str("asset hash or Merkle proof mismatch"),
            Self::BundleNotRecommended => {
                f.write_str("signed bundle is not recommended for this asset/link")
            }
            Self::BundleInvalid(reason) => write!(f, "invalid site bundle: {reason}"),
            Self::FrameTooLarge => f.write_str("E0 parcel plan exceeds budget"),
            Self::WriteUnauthorized(reason) => write!(f, "site write unauthorized: {reason}"),
            Self::Auth(error) => write!(f, "web authorization error: {error}"),
            Self::Blob(error) => write!(f, "web blob error: {error}"),
            Self::Sync(error) => write!(f, "web sync error: {error}"),
            Self::Io(reason) => write!(f, "web gateway I/O error: {reason}"),
            Self::Transport(reason) => write!(f, "web gateway transport error: {reason}"),
        }
    }
}

impl core::error::Error for WebError {}

impl From<AuthError> for WebError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}

impl From<BlobError> for WebError {
    fn from(error: BlobError) -> Self {
        Self::Blob(error)
    }
}

impl From<SyncError> for WebError {
    fn from(error: SyncError) -> Self {
        Self::Sync(error)
    }
}
