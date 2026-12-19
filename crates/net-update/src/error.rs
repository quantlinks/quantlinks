//! Structured update/verification errors.

use alloc::string::String;
use core::fmt;

/// Error returned by `net-update`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateError {
    /// Release manifest failed structural validation.
    InvalidManifest(String),
    /// ML-DSA or stateful release signature failed verification.
    InvalidSignature(String),
    /// Manifest channel is not allowed by this node's policy.
    ChannelRejected(String),
    /// Signed rollback counter is invalid or tampered.
    CounterInvalid(String),
    /// Counter store operation failed.
    CounterStore(String),
    /// Proposed update counter is not strictly newer than the stored counter.
    RollbackRejected {
        /// Counter proposed by the manifest.
        proposed: u64,
        /// Counter currently stored outside the installation.
        stored: u64,
    },
    /// Artifact digest did not match the signed manifest.
    ArtifactMismatch(String),
    /// Delta base/target verification failed.
    DeltaMismatch(String),
    /// Update slot operation failed.
    Slot(String),
    /// Post-update health probe failed.
    HealthCheckFailed(String),
    /// Pending update plan is invalid.
    InvalidPlan(String),
    /// Offline signing interface failed.
    OfflineSigner(String),
    /// SBOM hook failed.
    Sbom(String),
    /// Serialization failed.
    Serialization(String),
    /// Pinned panic-free check helper failure.
    Crypto(String),
    /// Remote update endpoint fetch failed.
    Remote(String),
}

impl fmt::Display for UpdateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidManifest(reason) => write!(f, "invalid release manifest: {reason}"),
            Self::InvalidSignature(reason) => write!(f, "invalid release signature: {reason}"),
            Self::ChannelRejected(channel) => write!(f, "update channel rejected: {channel}"),
            Self::CounterInvalid(reason) => write!(f, "invalid rollback counter: {reason}"),
            Self::CounterStore(reason) => write!(f, "counter store error: {reason}"),
            Self::RollbackRejected { proposed, stored } => write!(
                f,
                "rollback/replay rejected: proposed counter {proposed} <= stored {stored}"
            ),
            Self::ArtifactMismatch(reason) => write!(f, "artifact mismatch: {reason}"),
            Self::DeltaMismatch(reason) => write!(f, "delta verification failed: {reason}"),
            Self::Slot(reason) => write!(f, "update slot error: {reason}"),
            Self::HealthCheckFailed(reason) => {
                write!(f, "post-update health check failed: {reason}")
            }
            Self::InvalidPlan(reason) => write!(f, "invalid update plan: {reason}"),
            Self::OfflineSigner(reason) => write!(f, "offline signer error: {reason}"),
            Self::Sbom(reason) => write!(f, "SBOM hook error: {reason}"),
            Self::Serialization(reason) => write!(f, "update serialization error: {reason}"),
            Self::Crypto(reason) => write!(f, "update cryptography error: {reason}"),
            Self::Remote(reason) => write!(f, "remote update fetch error: {reason}"),
        }
    }
}

impl core::error::Error for UpdateError {}
