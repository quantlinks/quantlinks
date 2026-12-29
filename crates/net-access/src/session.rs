// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Connection-bound sessions derived from durable grants.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::grant::{Grant, GrantId};
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

/// Maximum lifetime of a connection session.
pub const MAX_SESSION_LIFETIME_SECS: u64 = 24 * 60 * 60;

/// Opaque session identifier.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SessionId(String);

impl SessionId {
    /// Placeholder carried by a refused handshake.
    pub(crate) const fn none() -> Self {
        Self(String::new())
    }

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
#[derive(Debug, Default, Clone)]
pub struct SessionAuthority {
    owner: Option<PublicKey>,
    grants: HashMap<String, StoredGrant>,
    sessions: HashMap<String, Session>,
    scopes: HashMap<String, Grant>,
    revocation_epoch: u64,
    revocation_record: Option<RevocationEpoch>,
}

impl SessionAuthority {
    /// Creates an authority pinned to one owner public key.
    #[must_use]
    pub fn new(owner: PublicKey) -> Self {
        Self {
            owner: Some(owner),
            grants: HashMap::new(),
            sessions: HashMap::new(),
            scopes: HashMap::new(),
            revocation_epoch: 0,
            revocation_record: None,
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
        if !record.revoked {
            record.revoked = true;
            self.revocation_epoch = self.revocation_epoch.saturating_add(1);
        }
        self.sessions
            .retain(|_, session| session.grant_id != *grant_id);
        self.drop_scopes();
        Ok(())
    }

    /// Returns the highest published revocation epoch.
    #[must_use]
    pub const fn revocation_epoch(&self) -> u64 {
        self.revocation_epoch
    }

    /// Applies an owner-signed monotonic revocation epoch. A lower epoch is
    /// rejected so restoring older server state cannot resurrect a grant that
    /// a client has already observed revoked.
    ///
    /// # Errors
    ///
    /// Returns an authentication, stale-epoch, unknown-grant, or signing error.
    pub fn apply_revocation_epoch(
        &mut self,
        record: &RevocationEpoch,
        owner: &PublicKey,
        now: u64,
    ) -> Result<u64, AccessError> {
        record.verify(owner, now)?;
        if record.epoch < self.revocation_epoch {
            return Err(AccessError::Revoked);
        }
        if record.epoch == self.revocation_epoch {
            return match &self.revocation_record {
                Some(current) if current.epoch == record.epoch => {
                    record.follows(current).map(|()| self.revocation_epoch)
                }
                _ => Err(AccessError::Conflict),
            };
        }
        if let Some(current) = &self.revocation_record {
            record.follows(current)?;
        }
        if record
            .revoked
            .iter()
            .any(|id| !self.grants.contains_key(id.as_str()))
        {
            return Err(AccessError::Invalid("unknown grant".into()));
        }
        let listed: std::collections::BTreeSet<&str> =
            record.revoked.iter().map(GrantId::as_str).collect();
        if self
            .grants
            .iter()
            .any(|(id, stored)| stored.revoked && !listed.contains(id.as_str()))
        {
            return Err(AccessError::Rollback);
        }
        for (id, stored) in &mut self.grants {
            stored.revoked = listed.contains(id.as_str());
        }
        self.revocation_epoch = record.epoch;
        self.revocation_record = Some(record.clone());
        self.sessions.retain(|_, session| {
            self.grants
                .get(session.grant_id.as_str())
                .is_some_and(|grant| !grant.revoked)
        });
        self.drop_scopes();
        Ok(self.revocation_epoch)
    }

    /// Publishes and applies a signed revocation epoch using the legacy
    /// combined owner/server key.
    ///
    /// # Errors
    ///
    /// Returns signing or validation failure.
    pub fn publish_revocation_epoch(
        &mut self,
        owner: &KeyPair,
        mut revoked: Vec<GrantId>,
        now: u64,
    ) -> Result<RevocationEpoch, AccessError> {
        if self.owner.as_ref() != Some(&owner.public_key()) {
            return Err(AccessError::Authentication);
        }
        let epoch = self
            .revocation_epoch
            .checked_add(1)
            .ok_or_else(|| AccessError::Invalid("revocation epoch overflow".into()))?;
        revoked.extend(self.export_grants().1);
        let record = RevocationEpoch::create(owner, epoch, revoked, now)?;
        self.apply_revocation_epoch(&record, &owner.public_key(), now)?;
        Ok(record)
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
        if record.grant.body.subject != *subject {
            return Err(AccessError::Authentication);
        }
        if record.revoked {
            return Err(AccessError::Revoked);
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
        let grant = self
            .scopes
            .get(session_id.as_str())
            .unwrap_or(&record.grant);
        if !grant.allows(capability, kind, resource) {
            return Err(AccessError::Denied);
        }
        Ok(grant)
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
        Ok(self
            .scopes
            .get(session_id.as_str())
            .unwrap_or(&record.grant))
    }

    /// Narrows one session for the rest of its life.
    pub fn narrow_session(
        &mut self,
        session_id: &SessionId,
        channel_binding: &[u8; 48],
        rules: &[crate::CapabilityRule],
        now: u64,
    ) -> Result<&Grant, AccessError> {
        let granted = self
            .grant_for(session_id, channel_binding, now)?
            .narrowed(rules)?;
        Ok(self
            .scopes
            .entry(session_id.as_str().to_owned())
            .insert_entry(granted)
            .into_mut())
    }

    fn drop_scopes(&mut self) {
        let sessions = &self.sessions;
        self.scopes.retain(|id, _| sessions.contains_key(id));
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
        if record.grant.body.subject != *subject {
            return Err(AccessError::Authentication);
        }
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        if !record.grant.allows(capability, kind, resource) {
            return Err(AccessError::Denied);
        }
        Ok(&record.grant)
    }

    /// Returns a live grant held by `subject` without checking a capability.
    pub(crate) fn grant_by_id(
        &self,
        grant_id: &GrantId,
        subject: &PublicKey,
        now: u64,
    ) -> Result<&Grant, AccessError> {
        let record = self
            .grants
            .get(grant_id.as_str())
            .ok_or(AccessError::Authentication)?;
        if record.grant.body.subject != *subject {
            return Err(AccessError::Authentication);
        }
        if record.revoked {
            return Err(AccessError::Revoked);
        }
        if now >= record.grant.body.expires_at {
            return Err(AccessError::Expired);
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
                verify_signature(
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

    /// Returns the latest owner-signed revocation record, when present.
    #[must_use]
    pub const fn revocation_record(&self) -> Option<&RevocationEpoch> {
        self.revocation_record.as_ref()
    }

    /// Restores the signed revocation record after snapshot verification.
    ///
    /// # Errors
    ///
    /// Returns authentication or epoch mismatch failure.
    pub fn restore_revocation_record(
        &mut self,
        record: Option<RevocationEpoch>,
        owner: &PublicKey,
    ) -> Result<(), AccessError> {
        let Some(record) = record else {
            return Ok(());
        };
        record.verify(owner, 0)?;
        // A local revocation without the owner key may have advanced past it.
        if record.epoch > self.revocation_epoch {
            return Err(AccessError::Authentication);
        }
        self.revocation_record = Some(record);
        Ok(())
    }

    /// Restores the persisted epoch only after the enclosing signed snapshot
    /// has been authenticated. It may never lower the live value.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Revoked`] when the supplied epoch would lower
    /// the current live value.
    pub fn restore_revocation_epoch(&mut self, epoch: u64) -> Result<(), AccessError> {
        if epoch < self.revocation_epoch {
            return Err(AccessError::Revoked);
        }
        self.revocation_epoch = epoch;
        Ok(())
    }

    /// Closes one session without affecting its durable grant.
    pub fn close_session(&mut self, session_id: &SessionId) {
        self.sessions.remove(session_id.as_str());
        self.scopes.remove(session_id.as_str());
    }

    pub(crate) fn session_count(&self) -> usize {
        self.sessions.len()
    }

    /// Removes expired sessions.
    pub fn expire_sessions(&mut self, now: u64) {
        self.sessions.retain(|_, session| now < session.expires_at);
        self.drop_scopes();
    }
}

/// Owner-signed statement that every grant in `revoked` is no longer usable
/// at or after this epoch. Clients persist the greatest accepted epoch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RevocationEpoch {
    /// Strictly monotonic epoch number.
    pub epoch: u64,
    /// Revoked grant identifiers at this epoch.
    pub revoked: Vec<GrantId>,
    /// Creation time in Unix seconds.
    pub issued_at: u64,
    /// Owner authority signature.
    pub signature: SignatureBytes,
}

impl RevocationEpoch {
    /// Signs a revocation epoch with the owner authority key.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding failure.
    pub fn create(
        owner: &KeyPair,
        epoch: u64,
        mut revoked: Vec<GrantId>,
        issued_at: u64,
    ) -> Result<Self, AccessError> {
        if epoch == 0 {
            return Err(AccessError::Invalid(
                "revocation epoch must be non-zero".into(),
            ));
        }
        revoked.sort_by(|left, right| left.as_str().cmp(right.as_str()));
        revoked.dedup();
        if revoked.len() > 4096 {
            return Err(AccessError::Invalid(
                "too many revocations in one epoch".into(),
            ));
        }
        let mut record = Self {
            epoch,
            revoked,
            issued_at,
            signature: owner.sign(b"")?,
        };
        record.signature = owner.sign(&revocation_epoch_bytes(&record)?)?;
        Ok(record)
    }

    /// Verifies the owner signature and monotonic epoch basics.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn verify(&self, owner: &PublicKey, _now: u64) -> Result<(), AccessError> {
        if self.epoch == 0 || self.revoked.len() > 4096 {
            return Err(AccessError::Invalid("invalid revocation epoch".into()));
        }
        verify_signature(owner, &revocation_epoch_bytes(self)?, &self.signature)
    }

    /// Digest of the signed content, independent of signature randomness.
    pub fn digest(&self) -> Result<String, AccessError> {
        crate::epoch::digest_hex(&revocation_epoch_bytes(self)?)
    }

    /// Whether this record revokes `grant_id`.
    #[must_use]
    pub fn revokes(&self, grant_id: &GrantId) -> bool {
        self.revoked.contains(grant_id)
    }

    /// Checks that this record may succeed `previous`. Records are
    /// cumulative, and one epoch has one content.
    pub fn follows(&self, previous: &Self) -> Result<(), AccessError> {
        if self.epoch < previous.epoch {
            return Err(AccessError::Rollback);
        }
        if self.epoch == previous.epoch {
            return if self.digest()? == previous.digest()? {
                Ok(())
            } else {
                Err(AccessError::Conflict)
            };
        }
        let listed: std::collections::BTreeSet<&GrantId> = self.revoked.iter().collect();
        if previous.revoked.iter().all(|id| listed.contains(id)) {
            Ok(())
        } else {
            Err(AccessError::Rollback)
        }
    }
}

fn revocation_epoch_bytes(record: &RevocationEpoch) -> Result<Vec<u8>, AccessError> {
    const DOMAIN: &[u8] = b"quantlinks.integration.revocation.v1\0";
    let encoded = serde_json::to_vec(&(record.epoch, &record.revoked, record.issued_at))?;
    let mut output = Vec::with_capacity(DOMAIN.len().saturating_add(encoded.len()));
    output.extend_from_slice(DOMAIN);
    output.extend_from_slice(&encoded);
    Ok(output)
}
