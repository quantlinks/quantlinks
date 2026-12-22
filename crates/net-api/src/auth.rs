//! Admin session authority verification over `net-auth` pq-UCAN tokens.

use alloc::collections::BTreeMap;
use alloc::string::String;
use std::sync::Mutex;

use net_auth::{
    Capability, RevocationState, TimeConfidence, VerifiedChain, decode_e1_session_chain,
    session_chain_digest, verify_chain_owned,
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
/// Maximum verified session chains retained in the authority cache.
const MAX_CACHED_SESSION_CHAINS: usize = 64;

/// Verifies admin session chains against injected time/revocation state.
#[derive(Debug)]
pub struct SessionAuthority {
    /// Injected time confidence.
    time: TimeConfidence,
    /// Injected revocation state.
    revocations: RevocationState,
    /// Verified chains keyed by the SHA-384 digest of their wire bytes.
    verified: Mutex<BTreeMap<[u8; 48], VerifiedChain>>,
}

impl Clone for SessionAuthority {
    fn clone(&self) -> Self {
        let cached = self
            .verified
            .lock()
            .map_or_else(|_| BTreeMap::new(), |guard| guard.clone());
        Self {
            time: self.time,
            revocations: self.revocations.clone(),
            verified: Mutex::new(cached),
        }
    }
}

impl SessionAuthority {
    /// Creates a session authority.
    #[must_use]
    pub const fn new(time: TimeConfidence, revocations: RevocationState) -> Self {
        Self {
            time,
            revocations,
            verified: Mutex::new(BTreeMap::new()),
        }
    }

    /// Authorizes an encoded session chain for a required admin scope.
    ///
    /// Verified signatures and attenuation links are cached by chain digest;
    /// every call still rechecks lease time confidence and revocation state.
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
        let digest = session_chain_digest(session_chain).map_err(ApiError::Auth)?;
        let cached = {
            let guard = self
                .verified
                .lock()
                .map_err(|_| ApiError::Internal(String::from("session cache lock poisoned")))?;
            guard.get(&digest).cloned()
        };
        let verified = if let Some(verified) = cached {
            verified.recheck_context(&self.time, &self.revocations)?;
            verified
        } else {
            let chain = decode_e1_session_chain(session_chain)
                .map_err(|_| ApiError::Unauthorized(String::from("invalid admin session chain")))?;
            let verified = verify_chain_owned(chain, &self.time, &self.revocations)?;
            {
                let mut guard = self
                    .verified
                    .lock()
                    .map_err(|_| ApiError::Internal(String::from("session cache lock poisoned")))?;
                if guard.len() >= MAX_CACHED_SESSION_CHAINS {
                    guard.clear();
                }
                let _previous = guard.insert(digest, verified.clone());
            }
            verified
        };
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
