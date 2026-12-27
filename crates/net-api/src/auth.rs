// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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

/// Mutable verification context refreshed as time and revocations advance.
#[derive(Debug, Clone)]
struct AuthorityContext {
    /// Time confidence at the last context refresh.
    time: TimeConfidence,
    /// Revocation state at the last context refresh.
    revocations: RevocationState,
    /// Monotonic instant when `time` was captured.
    observed_at: std::time::Instant,
}

/// Verifies admin session chains against advancing time/revocation state.
#[derive(Debug)]
pub struct SessionAuthority {
    /// Current mutable verification context.
    context: Mutex<AuthorityContext>,
    /// Verified chains keyed by the SHA-384 digest of their wire bytes.
    verified: Mutex<BTreeMap<[u8; 48], VerifiedChain>>,
}

impl Clone for SessionAuthority {
    fn clone(&self) -> Self {
        let cached = self
            .verified
            .lock()
            .map_or_else(|_| BTreeMap::new(), |guard| guard.clone());
        let context = self
            .context
            .lock()
            .map_or_else(|poison| poison.into_inner().clone(), |guard| guard.clone());
        Self {
            context: Mutex::new(context),
            verified: Mutex::new(cached),
        }
    }
}

impl SessionAuthority {
    /// Creates a session authority.
    #[must_use]
    #[allow(
        clippy::disallowed_methods,
        reason = "authority advances the lease-time interval from monotonic wall-clock elapsed time between context refreshes"
    )]
    pub fn new(time: TimeConfidence, revocations: RevocationState) -> Self {
        Self {
            context: Mutex::new(AuthorityContext {
                time,
                revocations,
                observed_at: std::time::Instant::now(),
            }),
            verified: Mutex::new(BTreeMap::new()),
        }
    }

    /// Replaces the time/revocation context used by subsequent checks.
    ///
    /// # Errors
    ///
    /// Returns an internal error if the context lock is poisoned.
    #[allow(
        clippy::disallowed_methods,
        reason = "context refresh records the monotonic instant used to advance lease time confidence"
    )]
    pub fn refresh_context(
        &self,
        time: TimeConfidence,
        revocations: RevocationState,
    ) -> Result<(), ApiError> {
        {
            let mut context = self
                .context
                .lock()
                .map_err(|_| ApiError::Internal(String::from("session context lock poisoned")))?;
            *context = AuthorityContext {
                time,
                revocations,
                observed_at: std::time::Instant::now(),
            };
        }
        Ok(())
    }

    /// Returns a copy of the current time/revocation context, advancing the
    /// time-confidence interval by elapsed monotonic time since refresh.
    fn current_context(&self) -> Result<(TimeConfidence, RevocationState), ApiError> {
        let context = self
            .context
            .lock()
            .map_err(|_| ApiError::Internal(String::from("session context lock poisoned")))?;
        let elapsed = context.observed_at.elapsed().as_secs();
        let earliest = context.time.earliest().saturating_add(elapsed);
        let latest = context.time.latest().saturating_add(elapsed);
        let time = TimeConfidence::from_interval(earliest, latest).unwrap_or(context.time);
        Ok((time, context.revocations.clone()))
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
        let (time, revocations) = self.current_context()?;
        let cached = {
            let guard = self
                .verified
                .lock()
                .map_err(|_| ApiError::Internal(String::from("session cache lock poisoned")))?;
            guard.get(&digest).cloned()
        };
        let verified = if let Some(verified) = cached {
            verified.recheck_context(&time, &revocations)?;
            verified
        } else {
            let chain = decode_e1_session_chain(session_chain)
                .map_err(|_| ApiError::Unauthorized(String::from("invalid admin session chain")))?;
            let verified = verify_chain_owned(chain, &time, &revocations)?;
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
