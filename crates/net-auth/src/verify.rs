// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Delegation chain verification and attenuation enforcement.

use alloc::sync::Arc;
use alloc::vec::Vec;

use crate::capability::{Capability, verify_attenuation};
use crate::did::DidKey;
use crate::error::AuthError;
use crate::revocation::RevocationState;
use crate::time::TimeConfidence;
use crate::token::{Delegation, MAX_CHAIN_LEN, TokenId};

/// A fully verified delegation chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedChain {
    /// Tokens in root-to-leaf order.
    chain: Arc<[Delegation]>,
    /// Token IDs in root-to-leaf order.
    token_ids: Arc<[TokenId]>,
    /// Subject/resource owner at the root.
    subject: Arc<DidKey>,
    /// Leaf audience/delegate.
    leaf_audience: Arc<DidKey>,
}

impl VerifiedChain {
    /// Returns the verified chain tokens.
    #[must_use]
    pub fn chain(&self) -> &[Delegation] {
        &self.chain
    }

    /// Returns the verified token IDs.
    #[must_use]
    pub fn token_ids(&self) -> &[TokenId] {
        &self.token_ids
    }

    /// Returns the resource owner/subject.
    #[must_use]
    pub fn subject(&self) -> &DidKey {
        &self.subject
    }

    /// Returns the leaf delegate/audience.
    #[must_use]
    pub fn leaf_audience(&self) -> &DidKey {
        &self.leaf_audience
    }

    /// Returns the leaf token.
    #[must_use]
    pub fn leaf(&self) -> Option<&Delegation> {
        self.chain.last()
    }

    /// Returns the leaf's effective capabilities.
    #[must_use]
    pub fn capabilities(&self) -> &[Capability] {
        match self.chain.last() {
            Some(leaf) => leaf.capabilities(),
            None => &[],
        }
    }

    /// Rechecks time leases and revocation status without re-verifying immutable
    /// signatures or attenuation proofs.
    ///
    /// # Errors
    ///
    /// Returns lease/time-confidence or revocation errors when the previously
    /// verified chain is no longer valid for the supplied context.
    pub fn recheck_context(
        &self,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), AuthError> {
        for (token, id) in self.chain.iter().zip(self.token_ids.iter()) {
            token.lease().check_time(time)?;
            if revocations.is_revoked(id) {
                return Err(AuthError::Revoked);
            }
        }
        Ok(())
    }
}

/// Verifies a delegation chain at `time` against `revocations`.
///
/// Enforces signatures, root issuer == subject, linear proof links, unchanged
/// subject, per-hop attenuation, lease containment and time confidence, chain
/// depth, and revocation state.
///
/// # Errors
///
/// Returns the first failed check as an [`AuthError`].
pub fn verify_chain(
    chain: &[Delegation],
    time: &TimeConfidence,
    revocations: &RevocationState,
) -> Result<VerifiedChain, AuthError> {
    verify_chain_owned(chain.to_vec(), time, revocations)
}

/// Verifies an owned delegation chain without copying it again into the result.
///
/// # Errors
///
/// Returns the first failed check as an [`AuthError`].
pub fn verify_chain_owned(
    chain: Vec<Delegation>,
    time: &TimeConfidence,
    revocations: &RevocationState,
) -> Result<VerifiedChain, AuthError> {
    if chain.is_empty() {
        return Err(AuthError::EmptyChain);
    }
    if chain.len() > MAX_CHAIN_LEN {
        return Err(AuthError::ChainTooDeep);
    }
    let mut token_ids = Vec::with_capacity(chain.len());
    for token in &chain {
        let id = token.verify_signature_with_id()?;
        token.lease().check_time(time)?;
        if revocations.is_revoked(&id) {
            return Err(AuthError::Revoked);
        }
        token_ids.push(id);
    }
    let root = chain.first().ok_or(AuthError::EmptyChain)?;
    if root.issuer() != root.subject() {
        return Err(AuthError::RootIssuerNotSubject);
    }
    let subject = root.subject().clone();
    let mut previous = root;
    let mut previous_id = token_ids.first().copied().ok_or(AuthError::EmptyChain)?;
    for (token, current_id) in chain.iter().skip(1).zip(token_ids.iter().skip(1)) {
        if token.parent() != Some(previous_id) {
            return Err(AuthError::InvalidProofLink);
        }
        if token.issuer() != previous.audience() {
            return Err(AuthError::InvalidProofLink);
        }
        if token.subject() != &subject {
            return Err(AuthError::SubjectChanged);
        }
        verify_attenuation(previous.capabilities(), token.capabilities())?;
        if !previous.lease().contains(&token.lease()) {
            return Err(AuthError::LeaseExpansion);
        }
        previous = token;
        previous_id = *current_id;
    }
    let leaf = chain.last().ok_or(AuthError::EmptyChain)?;
    let leaf_audience = leaf.audience().clone();
    Ok(VerifiedChain {
        chain: Arc::from(chain),
        token_ids: Arc::from(token_ids),
        subject: Arc::new(subject),
        leaf_audience: Arc::new(leaf_audience),
    })
}

/// Mints a session-scoped admin token rooted at the daemon identity.
///
/// # Errors
///
/// Returns an error if token issuance fails.
pub fn mint_session_admin_token(
    daemon_key: &net_crypto::SignatureKeyPair,
    session_audience: DidKey,
    lease: crate::time::Lease,
) -> Result<Delegation, AuthError> {
    let subject = DidKey::from_verifying_key(daemon_key.public_key().clone());
    Delegation::issue(
        daemon_key,
        session_audience,
        subject,
        vec![
            Capability::AdminSession {
                scope: "session:*".into(),
            },
            Capability::AdminSession {
                scope: "telemetry:owner".into(),
            },
            Capability::AdminSession {
                scope: "support:*".into(),
            },
        ],
        lease,
        None,
    )
}
