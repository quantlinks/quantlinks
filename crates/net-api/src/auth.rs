//! Admin session authority verification over `net-auth` pq-UCAN tokens.

use alloc::string::String;

use net_auth::{
    Capability, RevocationState, TimeConfidence, VerifiedChain, decode_e1_session_chain,
    verify_chain,
};

use crate::error::ApiError;

/// Required scope for read-only status/subscription/log RPCs.
pub const SCOPE_READ: &str = "session:read";
/// Required scope for config plan/apply RPCs.
pub const SCOPE_CONFIG: &str = "session:config";
/// Required scope for workload mutations.
pub const SCOPE_WORKLOAD: &str = "session:workload";
/// Required scope for emergency stop.
pub const SCOPE_EMERGENCY: &str = "session:emergency";
/// Required owner scope for telemetry consent changes.
pub const SCOPE_TELEMETRY: &str = "telemetry:owner";

/// Verifies admin session chains against injected time/revocation state.
#[derive(Debug, Clone)]
pub struct SessionAuthority {
    /// Injected time confidence.
    time: TimeConfidence,
    /// Injected revocation state.
    revocations: RevocationState,
}

impl SessionAuthority {
    /// Creates a session authority.
    #[must_use]
    pub const fn new(time: TimeConfidence, revocations: RevocationState) -> Self {
        Self { time, revocations }
    }

    /// Authorizes an encoded session chain for a required admin scope.
    ///
    /// # Errors
    ///
    /// Returns [`ApiError::Unauthorized`], [`ApiError::Auth`], or encoding errors.
    pub fn authorize(
        &self,
        session_chain: &[u8],
        required_scope: &str,
    ) -> Result<VerifiedChain, ApiError> {
        if session_chain.is_empty() {
            return Err(ApiError::Unauthorized(String::from(
                "missing admin session chain",
            )));
        }
        let chain = decode_e1_session_chain(session_chain)
            .map_err(|_| ApiError::Unauthorized(String::from("invalid admin session chain")))?;
        let verified = verify_chain(&chain, &self.time, &self.revocations)?;
        let authorized = verified
            .capabilities()
            .iter()
            .any(|capability| match capability {
                Capability::AdminSession { scope } => scope_covers(scope, required_scope),
                _ => false,
            });
        if authorized {
            Ok(verified)
        } else {
            Err(ApiError::Unauthorized(alloc::format!(
                "session lacks {required_scope}"
            )))
        }
    }
}

/// Checks whether an admin scope pattern covers a required scope.
#[must_use]
pub fn scope_covers(pattern: &str, required: &str) -> bool {
    if pattern == required {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix('*') {
        return required.starts_with(prefix);
    }
    false
}
