// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner-signed durable grants to application access keys.

use serde::{Deserialize, Serialize};

use crate::capability::{CapabilityRule, IntegrationCapability, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, hex, verify_signature};

const GRANT_DOMAIN: &[u8] = b"quantlinks.integration.grant.v1\0";
/// Maximum validity of one durable grant.
pub const MAX_GRANT_LIFETIME_SECS: u64 = 366 * 24 * 60 * 60;

/// Stable identifier of a signed grant.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GrantId(String);

impl GrantId {
    /// Parses a stored grant identifier and checks its textual bounds.
    ///
    /// # Errors
    ///
    /// Returns an error when the identifier is empty, oversized, or not
    /// lowercase hexadecimal.
    pub fn from_stored(value: impl Into<String>) -> Result<Self, AccessError> {
        let stored = value.into();
        if stored.is_empty()
            || stored.len() > 128
            || !stored
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(AccessError::Invalid("invalid grant identifier".into()));
        }
        Ok(Self(stored))
    }

    /// Borrows the identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// Signed fields of a grant. The grant is not delegable.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct GrantBody {
    /// Unique cryptographic nonce so renewing a grant does not reuse an id.
    pub nonce: [u8; 24],
    /// Public key of the paired application.
    pub subject: PublicKey,
    /// Public key of the owner authority that issued the grant.
    pub issuer: PublicKey,
    /// Capabilities and their exact resource selectors.
    pub rules: Vec<CapabilityRule>,
    /// Issue time in Unix seconds supplied by the caller.
    pub issued_at: u64,
    /// Exclusive expiry time in Unix seconds.
    pub expires_at: u64,
    /// Pinned integration service key that presents challenges and signs
    /// tickets for this grant. `None` is the legacy combined owner/service key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<PublicKey>,
    /// Pairing request completed by this grant, when it was issued through the
    /// owner pairing workflow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pairing_id: Option<[u8; 24]>,
}

/// A signed grant. The signature covers a domain-separated canonical encoding
/// of [`GrantBody`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Grant {
    /// Signed fields.
    pub body: GrantBody,
    /// Owner signature over the body.
    pub signature: SignatureBytes,
    /// Narrower rules of one session. Never serialized.
    #[serde(skip)]
    scope: Option<Vec<CapabilityRule>>,
}

impl Grant {
    /// Issues a grant. Rule validation and time bounds are enforced here so a
    /// malformed grant cannot be signed accidentally.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid rules, expiry, bounds, or signing failure.
    pub fn issue(
        owner: &KeyPair,
        subject: PublicKey,
        rules: Vec<CapabilityRule>,
        issued_at: u64,
        expires_at: u64,
    ) -> Result<Self, AccessError> {
        Self::issue_with_binding(owner, subject, rules, issued_at, expires_at, None, None)
    }

    /// Issues a grant bound to a dedicated integration service key and,
    /// optionally, an owner pairing request.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid rules, expiry, bounds, or signing failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "issuance names the owner, service binding, pairing, subject, policy, and lifetime"
    )]
    pub fn issue_with_binding(
        owner: &KeyPair,
        subject: PublicKey,
        rules: Vec<CapabilityRule>,
        issued_at: u64,
        expires_at: u64,
        server: Option<PublicKey>,
        pairing_id: Option<[u8; 24]>,
    ) -> Result<Self, AccessError> {
        if expires_at <= issued_at {
            return Err(AccessError::Expired);
        }
        if expires_at.saturating_sub(issued_at) > MAX_GRANT_LIFETIME_SECS {
            return Err(AccessError::Invalid(
                "grant lifetime exceeds the maximum".into(),
            ));
        }
        if rules.is_empty() {
            return Err(AccessError::Invalid(
                "a grant requires at least one capability".into(),
            ));
        }
        for rule in &rules {
            rule.validate()?;
        }
        let nonce = net_crypto::random_array::<24>()?;
        let body = GrantBody {
            nonce,
            subject,
            issuer: owner.public_key(),
            rules,
            issued_at,
            expires_at,
            server,
            pairing_id,
        };
        let signature = owner.sign(&signing_bytes(&body)?)?;
        Ok(Self {
            body,
            signature,
            scope: None,
        })
    }

    /// Returns the grant identifier derived from the signed body.
    ///
    /// # Errors
    ///
    /// Returns an encoding or cryptographic error.
    pub fn id(&self) -> Result<GrantId, AccessError> {
        let digest = net_crypto::hash::sha384(&signing_bytes(&self.body)?)?;
        Ok(GrantId(hex(&digest[..24])))
    }

    /// Verifies the signature, issuer binding, time bounds, and rules.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Expired`] or [`AccessError::Authentication`].
    pub fn verify(&self, owner: &PublicKey, now: u64) -> Result<(), AccessError> {
        if self.body.issuer != *owner {
            return Err(AccessError::Authentication);
        }
        verify_signature(owner, &signing_bytes(&self.body)?, &self.signature)?;
        if now >= self.body.expires_at {
            return Err(AccessError::Expired);
        }
        if self.body.issued_at >= self.body.expires_at {
            return Err(AccessError::Invalid(
                "grant has no validity interval".into(),
            ));
        }
        if self.body.rules.is_empty() {
            return Err(AccessError::Invalid("grant has no capabilities".into()));
        }
        for rule in &self.body.rules {
            rule.validate()?;
        }
        Ok(())
    }

    /// Returns whether the grant permits an action on a resource.
    #[must_use]
    pub fn allows(
        &self,
        capability: IntegrationCapability,
        kind: ResourceKind,
        id: &ResourceId,
    ) -> bool {
        self.rules()
            .iter()
            .any(|rule| rule.allows(capability, kind, id))
    }

    /// Rules in force: the narrowed ones of a derived session, or the signed
    /// ones.
    #[must_use]
    pub fn rules(&self) -> &[CapabilityRule] {
        self.scope.as_deref().unwrap_or(&self.body.rules)
    }

    /// A view of this grant whose authority is `requested`. The signed body
    /// and the identifier stay the same.
    pub fn narrowed(&self, requested: &[CapabilityRule]) -> Result<Self, AccessError> {
        Ok(Self {
            body: self.body.clone(),
            signature: self.signature.clone(),
            scope: Some(crate::capability::narrow(self.rules(), requested)?),
        })
    }

    pub(crate) const fn is_narrowed(&self) -> bool {
        self.scope.is_some()
    }
}

pub(crate) fn signing_bytes(body: &GrantBody) -> Result<Vec<u8>, AccessError> {
    let encoded = serde_json::to_vec(body)?;
    let mut message = Vec::with_capacity(GRANT_DOMAIN.len().saturating_add(encoded.len()));
    message.extend_from_slice(GRANT_DOMAIN);
    message.extend_from_slice(&encoded);
    Ok(message)
}
