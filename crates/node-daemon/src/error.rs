// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Structured daemon errors and mapping into the management API error model.

use alloc::string::String;
use core::fmt;

use net_api::ApiError;

/// Error returned by `node-daemon`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DaemonError {
    /// Another `netd` instance owns the single-instance lock.
    AlreadyRunning(String),
    /// Instance-lock or filesystem operation failed.
    Io(String),
    /// Network-state journal operation failed.
    Journal(String),
    /// Invalid daemon or configuration parameters.
    InvalidConfig(String),
    /// The advertised node role forbids the requested surface or configuration.
    RoleDenied(String),
    /// Signed deployment policy rejected the configuration.
    PolicyRefused(String),
    /// Airtime or regulatory profile refused the configuration.
    RegulatoryRefused(String),
    /// Configuration generation did not match.
    GenerationMismatch {
        /// Expected generation.
        expected: u64,
        /// Actual current generation.
        actual: u64,
    },
    /// Peer credentials were absent or unverifiable.
    UnauthenticatedPeer,
    /// Peer credentials did not match the local authority binding.
    UnauthorizedPeer(String),
    /// Bearer token or admin session chain was invalid.
    UnauthorizedSession(String),
    /// Local endpoint or IPC protocol failed.
    LocalIpc(String),
    /// Loopback web mode is disabled.
    WebDisabled,
    /// Web request failed Host/Origin/token hardening checks.
    WebHardening(String),
    /// Keystore or identity bootstrap failed.
    Identity(String),
    /// Time-confidence samples were unavailable or inconsistent.
    TimeUnavailable(String),
    /// Workload supervisor operation failed.
    Supervisor(String),
    /// Configuration parsing, validation, or planning failed.
    Config(String),
    /// Authorization chain error.
    Auth(String),
    /// Operation lookup failed.
    Operation(String),
    /// Signed update verification, slot, artifact, or counter error.
    Update(String),
    /// Host operation is not supported by the current platform backend.
    Unsupported(String),
    /// Observability/support-bundle/diagnostics error.
    Observability(String),
}

impl fmt::Display for DaemonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning(path) => write!(f, "another netd instance is running ({path})"),
            Self::Io(reason) => write!(f, "daemon I/O error: {reason}"),
            Self::Journal(reason) => write!(f, "network journal error: {reason}"),
            Self::InvalidConfig(reason) => write!(f, "invalid daemon configuration: {reason}"),
            Self::RoleDenied(reason) => {
                write!(f, "node role does not authorize this operation: {reason}")
            }
            Self::PolicyRefused(reason) => {
                write!(f, "signed policy refused configuration: {reason}")
            }
            Self::RegulatoryRefused(reason) => {
                write!(f, "airtime/regulatory refusal: {reason}")
            }
            Self::GenerationMismatch { expected, actual } => {
                write!(
                    f,
                    "generation mismatch: expected {expected}, current {actual}"
                )
            }
            Self::UnauthenticatedPeer => f.write_str("peer credentials are missing"),
            Self::UnauthorizedPeer(reason) => write!(f, "unauthorized local peer: {reason}"),
            Self::UnauthorizedSession(reason) => write!(f, "unauthorized local session: {reason}"),
            Self::LocalIpc(reason) => write!(f, "local IPC error: {reason}"),
            Self::WebDisabled => f.write_str("loopback web mode is disabled by default"),
            Self::WebHardening(reason) => write!(f, "web hardening check failed: {reason}"),
            Self::Identity(reason) => write!(f, "identity custody error: {reason}"),
            Self::TimeUnavailable(reason) => write!(f, "time confidence unavailable: {reason}"),
            Self::Supervisor(reason) => write!(f, "supervisor error: {reason}"),
            Self::Config(reason) => write!(f, "configuration error: {reason}"),
            Self::Auth(reason) => write!(f, "authorization error: {reason}"),
            Self::Operation(reason) => write!(f, "operation error: {reason}"),
            Self::Update(reason) => write!(f, "update error: {reason}"),
            Self::Unsupported(reason) => write!(f, "unsupported host operation: {reason}"),
            Self::Observability(reason) => write!(f, "observability error: {reason}"),
        }
    }
}

impl core::error::Error for DaemonError {}

impl From<DaemonError> for ApiError {
    fn from(error: DaemonError) -> Self {
        match error {
            DaemonError::GenerationMismatch { expected, actual } => {
                Self::GenerationMismatch { expected, actual }
            }
            DaemonError::Operation(reason) => Self::NotFound(reason),
            DaemonError::TimeUnavailable(reason) | DaemonError::Journal(reason) => {
                Self::State(reason)
            }
            DaemonError::Auth(reason) | DaemonError::UnauthorizedSession(reason) => {
                Self::Unauthorized(reason)
            }
            other => Self::InvalidRequest(other.to_string()),
        }
    }
}

impl From<net_local_ipc::LocalIpcError> for DaemonError {
    fn from(error: net_local_ipc::LocalIpcError) -> Self {
        match error {
            net_local_ipc::LocalIpcError::Io(reason) => Self::LocalIpc(reason),
            net_local_ipc::LocalIpcError::UnauthenticatedPeer => Self::UnauthenticatedPeer,
            net_local_ipc::LocalIpcError::UnauthorizedPeer(reason) => {
                Self::UnauthorizedPeer(reason)
            }
            _ => Self::LocalIpc(String::from("unknown local IPC error")),
        }
    }
}

impl From<net_auth::AuthError> for DaemonError {
    fn from(error: net_auth::AuthError) -> Self {
        Self::Auth(error.to_string())
    }
}

impl From<net_config::ConfigError> for DaemonError {
    fn from(error: net_config::ConfigError) -> Self {
        match error {
            net_config::ConfigError::GenerationMismatch { expected, actual } => {
                Self::GenerationMismatch { expected, actual }
            }
            other => Self::Config(other.to_string()),
        }
    }
}

impl From<net_keystore::KeystoreError> for DaemonError {
    fn from(error: net_keystore::KeystoreError) -> Self {
        Self::Identity(error.to_string())
    }
}

impl From<net_supervisor::SupervisorError> for DaemonError {
    fn from(error: net_supervisor::SupervisorError) -> Self {
        Self::Supervisor(error.to_string())
    }
}

impl From<net_policy::PolicyError> for DaemonError {
    fn from(error: net_policy::PolicyError) -> Self {
        Self::PolicyRefused(error.to_string())
    }
}

impl From<net_air::AirError> for DaemonError {
    fn from(error: net_air::AirError) -> Self {
        Self::RegulatoryRefused(error.to_string())
    }
}

impl From<net_web::WebError> for DaemonError {
    fn from(error: net_web::WebError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_blobs::BlobError> for DaemonError {
    fn from(error: net_blobs::BlobError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_sync::SyncError> for DaemonError {
    fn from(error: net_sync::SyncError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_parcel::ParcelError> for DaemonError {
    fn from(error: net_parcel::ParcelError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_dtn::DtnError> for DaemonError {
    fn from(error: net_dtn::DtnError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_constrained::ConstrainedError> for DaemonError {
    fn from(error: net_constrained::ConstrainedError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_media::MediaError> for DaemonError {
    fn from(error: net_media::MediaError) -> Self {
        Self::Operation(error.to_string())
    }
}

impl From<net_plugins::PluginError> for DaemonError {
    fn from(error: net_plugins::PluginError) -> Self {
        match error {
            net_plugins::PluginError::RoleDenied(reason) => Self::RoleDenied(String::from(reason)),
            other => Self::Operation(other.to_string()),
        }
    }
}

impl From<net_update::UpdateError> for DaemonError {
    fn from(error: net_update::UpdateError) -> Self {
        Self::Update(error.to_string())
    }
}

impl From<net_obs::ObsError> for DaemonError {
    fn from(error: net_obs::ObsError) -> Self {
        Self::Observability(error.to_string())
    }
}
