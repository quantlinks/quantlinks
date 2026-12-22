//! Delegation chain verification and attenuation enforcement.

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
    chain: Vec<Delegation>,
    /// Token IDs in root-to-leaf order.
    token_ids: Vec<TokenId>,
    /// Subject/resource owner at the root.
    subject: DidKey,
    /// Leaf audience/delegate.
    leaf_audience: DidKey,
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
    pub const fn subject(&self) -> &DidKey {
        &self.subject
    }

    /// Returns the leaf delegate/audience.
    #[must_use]
    pub const fn leaf_audience(&self) -> &DidKey {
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
    if chain.is_empty() {
        return Err(AuthError::EmptyChain);
    }
    if chain.len() > MAX_CHAIN_LEN {
        return Err(AuthError::ChainTooDeep);
    }
    let mut token_ids = Vec::with_capacity(chain.len());
    for token in chain {
        token.verify_signature()?;
        token.lease().check_time(time)?;
        let id = token.id()?;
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
    for token in chain.iter().skip(1) {
        let previous_id = previous.id()?;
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
    }
    let leaf = chain.last().ok_or(AuthError::EmptyChain)?;
    Ok(VerifiedChain {
        chain: chain.to_vec(),
        token_ids,
        subject,
        leaf_audience: leaf.audience().clone(),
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
        ],
        lease,
        None,
    )
}
