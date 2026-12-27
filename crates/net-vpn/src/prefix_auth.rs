// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Prefix ownership via pq-ucan delegation to a group root, local verification,
//! and short-lived revocation-list gossip interface.

use alloc::vec::Vec;

use net_auth::capability::Capability;
use net_auth::{
    Delegation, DidKey, RevocationBundle, RevocationState, TimeConfidence, TokenId, verify_chain,
};

use crate::error::VpnError;
use crate::prefix::VpnPrefix;

/// Prefix authorization result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrefixAuthorization {
    /// Authorized route prefix.
    pub route: VpnPrefix,
    /// Group root principal (chain subject).
    pub group_root: DidKey,
    /// Leaf delegate audience.
    pub leaf_audience: DidKey,
    /// Matched granted prefix from the leaf UCAN.
    pub granted_prefix: VpnPrefix,
    /// Verified token ids in root-to-leaf order.
    pub token_ids: Vec<TokenId>,
}

/// Verifies a prefix ownership UCAN chain against a group root and revocations.
///
/// # Errors
///
/// Returns [`VpnError::PrefixUnauthorized`] when the chain subject is not the
/// group root or no `vpn/forward` capability covers the route prefix, or
/// [`VpnError::RevocationRejected`] when chain verification fails (including
/// revoked/expired tokens).
pub fn authorize_prefix_chain(
    chain: &[Delegation],
    group_root: &DidKey,
    route: &VpnPrefix,
    time: &TimeConfidence,
    revocations: &RevocationState,
) -> Result<PrefixAuthorization, VpnError> {
    let verified = verify_chain(chain, time, revocations)
        .map_err(|_| VpnError::RevocationRejected("UCAN chain verification failed"))?;
    if verified.subject() != group_root {
        return Err(VpnError::PrefixUnauthorized(
            "delegation chain subject is not the group root",
        ));
    }
    let mut matched = None;
    for capability in verified.capabilities() {
        if let Capability::VpnForward { prefix } = capability
            && let Ok(granted) = VpnPrefix::parse(prefix)
            && granted.covers(*route)
        {
            matched = Some(granted);
            break;
        }
    }
    let granted_prefix = matched.ok_or(VpnError::PrefixUnauthorized(
        "no vpn/forward capability covers route prefix",
    ))?;
    Ok(PrefixAuthorization {
        route: *route,
        group_root: verified.subject().clone(),
        leaf_audience: verified.leaf_audience().clone(),
        granted_prefix,
        token_ids: verified.token_ids().to_vec(),
    })
}

/// Revocation-list gossip interface for short-lived offline revocation lists.
pub trait RevocationGossip {
    /// Publishes a signed revocation bundle to the gossip layer.
    fn publish(&mut self, bundle: RevocationBundle);

    /// Returns the latest published bundle, if any.
    fn latest(&self) -> Option<&RevocationBundle>;
}

/// Deterministic in-memory revocation gossip implementation for tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InMemoryRevocationGossip {
    /// Latest bundle.
    latest: Option<RevocationBundle>,
}

impl InMemoryRevocationGossip {
    /// Creates an empty gossip store.
    #[must_use]
    pub const fn new() -> Self {
        Self { latest: None }
    }

    /// Applies the latest bundle to revocation state for a trusted issuer.
    ///
    /// # Errors
    ///
    /// Returns [`VpnError::RevocationRejected`] if no bundle exists or it fails
    /// issuer/signature/time/epoch validation.
    pub fn apply_latest(
        &self,
        state: &mut RevocationState,
        trusted_issuer: &DidKey,
        time: &TimeConfidence,
    ) -> Result<(), VpnError> {
        let bundle = self.latest.as_ref().ok_or(VpnError::RevocationRejected(
            "no revocation bundle available",
        ))?;
        state
            .apply_bundle(bundle, trusted_issuer, time)
            .map_err(|_| VpnError::RevocationRejected("revocation gossip bundle rejected"))
    }
}

impl RevocationGossip for InMemoryRevocationGossip {
    fn publish(&mut self, bundle: RevocationBundle) {
        self.latest = Some(bundle);
    }

    fn latest(&self) -> Option<&RevocationBundle> {
        self.latest.as_ref()
    }
}
