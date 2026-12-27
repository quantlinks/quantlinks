// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Error types for plugin manifests, tokens, sandboxing, limits, and IPC.

use core::fmt;

use net_auth::AuthError;

/// Error returned by `net-plugins`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PluginError {
    /// Invalid configuration or parameters.
    InvalidConfig(&'static str),
    /// Malformed manifest, token, or IPC encoding.
    InvalidEncoding(&'static str),
    /// Plugin manifest failed schema validation.
    ManifestInvalid(&'static str),
    /// Plugin manifest signature failed verification.
    ManifestSignatureInvalid,
    /// A bound plugin token did not match the manifest or resource.
    TokenInvalid(&'static str),
    /// An invocation or write was not authorized by the token.
    Unauthorized(&'static str),
    /// Plugin runtime is denied for this node role or envelope.
    RoleDenied(&'static str),
    /// Fuel limit was exhausted during guest execution.
    FuelExhausted,
    /// Memory limit was exceeded.
    MemoryLimitExceeded,
    /// Disk quota was exceeded.
    DiskQuotaExceeded,
    /// Invalid lifecycle transition.
    Lifecycle(&'static str),
    /// Opaque resource table operation failed.
    ResourceTable(&'static str),
    /// Guest `WebAssembly` execution or compilation failed.
    Wasm(String),
    /// Local IPC transport or gRPC failed.
    Ipc(String),
    /// Authorization chain or signature error.
    Auth(AuthError),
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfig(reason) => write!(f, "invalid plugin configuration: {reason}"),
            Self::InvalidEncoding(reason) => write!(f, "invalid plugin encoding: {reason}"),
            Self::ManifestInvalid(reason) => write!(f, "invalid plugin manifest: {reason}"),
            Self::ManifestSignatureInvalid => f.write_str("plugin manifest signature invalid"),
            Self::TokenInvalid(reason) => write!(f, "invalid plugin token: {reason}"),
            Self::Unauthorized(reason) => write!(f, "plugin invocation unauthorized: {reason}"),
            Self::RoleDenied(reason) => write!(f, "plugin runtime denied: {reason}"),
            Self::FuelExhausted => f.write_str("plugin fuel exhausted"),
            Self::MemoryLimitExceeded => f.write_str("plugin memory limit exceeded"),
            Self::DiskQuotaExceeded => f.write_str("plugin disk quota exceeded"),
            Self::Lifecycle(reason) => write!(f, "invalid plugin lifecycle transition: {reason}"),
            Self::ResourceTable(reason) => write!(f, "plugin resource table error: {reason}"),
            Self::Wasm(error) => write!(f, "plugin wasm error: {error}"),
            Self::Ipc(error) => write!(f, "plugin local IPC error: {error}"),
            Self::Auth(error) => write!(f, "plugin authorization error: {error}"),
        }
    }
}

impl core::error::Error for PluginError {}

impl From<AuthError> for PluginError {
    fn from(error: AuthError) -> Self {
        Self::Auth(error)
    }
}
