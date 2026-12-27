// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Session authentication modes, policy, and bound capability state.

use net_auth::InvocationBinding;

use crate::error::TransportError;

use crate::session::PathId;

/// Session authentication mechanism.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SessionAuthMode {
    /// RFC 7250 raw public key carrying ML-DSA-87 key and handshake signature.
    RawPublicKey,
    /// Self-signed X.509 wrapper option.
    SelfSignedX509,
    /// Short TLS handshake followed by did:key auth on the control stream.
    ApplicationDidKeyControlStream,
}

/// Authentication and constrained-profile policy for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthPolicy {
    /// Allowed authentication modes.
    pub allowed_modes: Vec<SessionAuthMode>,
    /// Whether constrained-profile chain caps/resumption preference are active.
    pub constrained_profile: bool,
    /// Optional maximum encoded capability chain bytes on constrained links.
    pub max_chain_bytes: Option<u32>,
    /// Prefer resumption over full PQ handshake on constrained links.
    pub prefer_resumption: bool,
    /// Optional certificate-compression hook marker (implementation outside sans-io).
    pub certificate_compression: bool,
}

impl AuthPolicy {
    /// Creates a policy allowing the listed authentication modes.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidPolicy`] for an empty list.
    pub fn new(allowed_modes: Vec<SessionAuthMode>) -> Result<Self, TransportError> {
        if allowed_modes.is_empty() {
            return Err(TransportError::InvalidPolicy(
                "at least one auth mode is required",
            ));
        }
        Ok(Self {
            allowed_modes,
            constrained_profile: false,
            max_chain_bytes: None,
            prefer_resumption: false,
            certificate_compression: false,
        })
    }

    /// Returns whether a mode is allowed.
    #[must_use]
    pub fn allows(&self, mode: SessionAuthMode) -> bool {
        self.allowed_modes.contains(&mode)
    }
}

impl Default for AuthPolicy {
    fn default() -> Self {
        Self {
            allowed_modes: vec![
                SessionAuthMode::RawPublicKey,
                SessionAuthMode::SelfSignedX509,
                SessionAuthMode::ApplicationDidKeyControlStream,
            ],
            constrained_profile: false,
            max_chain_bytes: None,
            prefer_resumption: false,
            certificate_compression: false,
        }
    }
}

/// A capability invocation bound to a specific session path and exporter hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundCapability {
    /// Path this capability was verified on.
    path_id: PathId,
    /// Signed invocation binding.
    invocation: InvocationBinding,
    /// SHA-384 exporter/transcript binding checked at bind time.
    exporter_binding: [u8; 48],
}

impl BoundCapability {
    /// Creates a bound capability record.
    #[must_use]
    pub const fn new(
        path_id: PathId,
        invocation: InvocationBinding,
        exporter_binding: [u8; 48],
    ) -> Self {
        Self {
            path_id,
            invocation,
            exporter_binding,
        }
    }

    /// Returns the bound path.
    #[must_use]
    pub const fn path_id(&self) -> PathId {
        self.path_id
    }

    /// Returns the invocation binding.
    #[must_use]
    pub const fn invocation(&self) -> &InvocationBinding {
        &self.invocation
    }

    /// Returns the exporter binding hash.
    #[must_use]
    pub const fn exporter_binding(&self) -> &[u8; 48] {
        &self.exporter_binding
    }
}
