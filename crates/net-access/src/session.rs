// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Connection-bound sessions derived from durable grants.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::grant::{Grant, GrantId};
use crate::key::PublicKey;

/// Maximum lifetime of a connection session.
pub const MAX_SESSION_LIFETIME_SECS: u64 = 24 * 60 * 60;

/// Opaque session identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct SessionId(String);

impl SessionId {
    /// Borrows the identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

/// An active authorization bound to one authenticated connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    /// Session identifier.
    pub id: SessionId,
    /// Underlying durable grant.
    pub grant_id: GrantId,
    /// Paired application public key.
    pub subject: PublicKey,
    /// Digest of the authenticated connection transcript/exporter.
    pub channel_binding: [u8; 48],
    /// Exclusive expiry.
    pub expires_at: u64,
}

#[derive(Debug, Clone)]
struct StoredGrant {
    grant: Grant,
    revoked: bool,
}

/// Owns issued grants, revocation, and live sessions.
#[derive(Debug, Default)]
pub struct SessionAuthority {
    owner: Option<PublicKey>,
    grants: HashMap<String, StoredGrant>,
    sessions: HashMap<String, Session>,
}

impl SessionAuthority {
    /// Creates an authority pinned to one owner public key.
    #[must_use]
    pub fn new(owner: PublicKey) -> Self {
        Self {
            owner: Some(owner),
            grants: HashMap::new(),
            sessions: HashMap::new(),
        }
    }

    /// Registers an owner-signed grant after verifying it. Re-registering the
    /// same grant id is idempotent only when the signed value is identical.
    ///
    /// # Errors
    ///
    /// Returns an error for a missing owner, bad signature, expiry, or an id
    /// collision with different signed content.
    pub fn register_grant(&mut self, grant: Grant, now: u64) -> Result<GrantId, AccessError> {
        let owner = self.owner.as_ref().ok_or(AccessError::Authentication)?;
        grant.verify(owner, now)?;
        let id = grant.id()?;
        if let Some(existing) = self.grants.get(id.as_str()) {
            if existing.grant == grant {
                return Ok(id);
            }
            return Err(AccessError::Invalid("grant id collision".into()));
        }
        self.grants.insert(
            id.as_str().to_owned(),
            StoredGrant {
                grant,
                revoked: false,
            },
        );
        Ok(id)
    }

    /// Revokes a grant and every session derived from it. The revocation is
    /// idempotent and prevents registering the same signed grant again.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Invalid`] when the grant is unknown.
    pub fn revoke_grant(&mut self, grant_id: &GrantId) -> Result<(), AccessError> {
        let record = self
            .grants
            .get_mut(grant_id.as_str())
            .ok_or_else(|| AccessError::Invalid("unknown grant".into()))?;
        record.revoked = true;
        self.sessions
            .retain(|_, session| session.grant_id != *grant_id);
        Ok(())
    }

    /// Returns whether a grant exists and is currently revoked.
    #[must_use]
    pub fn is_revoked(&self, grant_id: &GrantId) -> bool {
        self.grants
            .get(grant_id.as_str())
            .is_some_and(|record| record.revoked)
    }

    /// Opens a session for the application that owns the grant. The caller
    /// supplies a fresh channel binding from the authenticated transport.
    ///
    /// # Errors
    ///
    /// Returns an authentication, revocation, expiry, or validation error.
    pub fn open_session(
        &mut self,
        grant_id: &GrantId,
        subject: &PublicKey,
        channel_binding: [u8; 48],
        now: u64,
        requested_lifetime: u64,
    ) -> Result<Session, AccessError> {
        let record = self
            .grants
            .get(grant_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if record.grant.body.subject != *subject {
            return Err(AccessError::Authentication);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        if requested_lifetime == 0 || requested_lifetime > MAX_SESSION_LIFETIME_SECS {
            return Err(AccessError::Invalid(
                "session lifetime is outside its limits".into(),
            ));
        }
        let expires_at = now
            .saturating_add(requested_lifetime)
            .min(record.grant.body.expires_at);
        if expires_at <= now {
            return Err(AccessError::Expired);
        }
        let nonce = net_crypto::random_array::<24>()?;
        let session = Session {
            id: SessionId(crate::key::hex(&nonce)),
            grant_id: grant_id.clone(),
            subject: subject.clone(),
            channel_binding,
            expires_at,
        };
        self.sessions
            .insert(session.id.as_str().to_owned(), session.clone());
        Ok(session)
    }

    /// Revalidates a session for one operation. The binding is compared with
    /// the authenticated connection, and revocation is checked every time.
    ///
    /// # Errors
    ///
    /// Returns a binding, expiry, revocation, or capability denial error.
    pub fn authorize(
        &self,
        session_id: &SessionId,
        channel_binding: &[u8; 48],
        capability: IntegrationCapability,
        kind: ResourceKind,
        resource: &ResourceId,
        now: u64,
    ) -> Result<&Grant, AccessError> {
        let session = self
            .sessions
            .get(session_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if session.channel_binding != *channel_binding {
            return Err(AccessError::BindingMismatch);
        }
        if now >= session.expires_at {
            return Err(AccessError::Expired);
        }
        let record = self
            .grants
            .get(session.grant_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        if record.grant.body.subject != session.subject {
            return Err(AccessError::Authentication);
        }
        if !record.grant.allows(capability, kind, resource) {
            return Err(AccessError::Denied);
        }
        Ok(&record.grant)
    }

    /// Returns the grant behind a live, correctly bound session without
    /// checking a particular resource. Callers must still authorize every
    /// returned resource or derived value against the returned grant.
    ///
    /// # Errors
    ///
    /// Returns a binding, expiry, or revocation error.
    pub fn grant_for(
        &self,
        session_id: &SessionId,
        channel_binding: &[u8; 48],
        now: u64,
    ) -> Result<&Grant, AccessError> {
        let session = self
            .sessions
            .get(session_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if session.channel_binding != *channel_binding {
            return Err(AccessError::BindingMismatch);
        }
        if now >= session.expires_at {
            return Err(AccessError::Expired);
        }
        let record = self
            .grants
            .get(session.grant_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        Ok(&record.grant)
    }

    /// Revalidates a durable grant for a data-channel operation without a
    /// control session. Revocation and expiry are checked against current
    /// state, not against the time the ticket was issued.
    ///
    /// # Errors
    ///
    /// Returns a revocation, expiry, subject, or capability denial error.
    pub fn authorize_grant(
        &self,
        grant_id: &GrantId,
        subject: &PublicKey,
        capability: IntegrationCapability,
        kind: ResourceKind,
        resource: &ResourceId,
        now: u64,
    ) -> Result<&Grant, AccessError> {
        let record = self
            .grants
            .get(grant_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if record.grant.body.subject != *subject {
            return Err(AccessError::Authentication);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        if !record.grant.allows(capability, kind, resource) {
            return Err(AccessError::Denied);
        }
        Ok(&record.grant)
    }

    /// Returns durable grants and revocations for owner-signed persistence.
    #[must_use]
    pub fn export_grants(&self) -> (Vec<Grant>, Vec<GrantId>) {
        let grants = self
            .grants
            .values()
            .map(|record| record.grant.clone())
            .collect();
        let revoked = self
            .grants
            .iter()
            .filter(|(_, record)| record.revoked)
            .filter_map(|(id, _)| {
                self.grants
                    .get(id)
                    .and_then(|record| record.grant.id().ok())
            })
            .collect();
        (grants, revoked)
    }

    /// Restores verified grants and their revocations. Expired grants are
    /// retained only if they were revoked; expired usable grants are omitted.
    ///
    /// # Errors
    ///
    /// Returns an authentication or malformed-state error.
    pub fn restore_grants(
        &mut self,
        grants: Vec<Grant>,
        revoked: &[GrantId],
        now: u64,
    ) -> Result<(), AccessError> {
        for grant in grants {
            let id = grant.id()?;
            let is_revoked = revoked.contains(&id);
            if is_revoked {
                let owner = self.owner.as_ref().ok_or(AccessError::Authentication)?;
                if grant.body.issuer != *owner {
                    return Err(AccessError::Authentication);
                }
                crate::key::verify_signature(
                    owner,
                    &crate::grant::signing_bytes(&grant.body)?,
                    &grant.signature,
                )?;
            } else if grant
                .verify(self.owner.as_ref().ok_or(AccessError::Authentication)?, now)
                .is_err()
            {
                continue;
            }
            self.grants.insert(
                id.as_str().to_owned(),
                StoredGrant {
                    grant,
                    revoked: is_revoked,
                },
            );
        }
        for id in revoked {
            if let Some(record) = self.grants.get_mut(id.as_str()) {
                record.revoked = true;
            }
        }
        Ok(())
    }

    /// Closes one session without affecting its durable grant.
    pub fn close_session(&mut self, session_id: &SessionId) {
        self.sessions.remove(session_id.as_str());
    }

    /// Removes expired sessions.
    pub fn expire_sessions(&mut self, now: u64) {
        self.sessions.retain(|_, session| now < session.expires_at);
    }
}
