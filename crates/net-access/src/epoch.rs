// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Service-signed revocation notices and the client rules that judge them.
//!
//! The owner-signed [`RevocationEpoch`] is the authority. The service wraps it
//! in a statement bound to one grant and one channel, so a client also learns
//! epoch zero and cannot be shown a stale answer from an earlier exchange.

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::channel::ChannelWatch;
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, hex, verify_signature};
use crate::session::RevocationEpoch;

const NOTICE_DOMAIN: &[u8] = b"quantlinks.integration.epoch-notice.v2\0";
const MAX_NOTICE_BODY: usize = 4096;

/// Signed content of an [`EpochNotice`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct EpochBody {
    /// Identifier of the owner authority key.
    pub owner: String,
    /// Grant this statement is about.
    pub grant_id: GrantId,
    /// Current revocation epoch of the service.
    pub epoch: u64,
    /// Digest of the accompanying owner record, or empty before the first.
    pub record: String,
    /// Whether `grant_id` is revoked.
    pub revoked: bool,
    /// Channel this statement was issued on.
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub binding: Vec<u8>,
}

/// Service-signed revocation state for one grant on one channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct EpochNotice {
    /// Exact signed bytes of an [`EpochBody`].
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub body: Vec<u8>,
    /// Service signature over the domain and `body`.
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub signature: Vec<u8>,
    /// Latest owner-signed record.
    pub record: Option<Box<RecordEvidence>>,
}

/// Compact carriage of an owner-signed [`RevocationEpoch`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RecordEvidence {
    /// Epoch number.
    pub epoch: u64,
    /// Every revoked grant.
    pub revoked: Vec<GrantId>,
    /// Creation time in Unix seconds.
    pub issued_at: u64,
    /// Owner signature.
    #[serde(with = "crate::wire::bytes")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::bytes"))]
    pub signature: Vec<u8>,
}

fn signed_bytes(body: &[u8]) -> Vec<u8> {
    [NOTICE_DOMAIN, body].concat()
}

impl EpochNotice {
    /// Signs a notice for one grant and channel.
    pub fn create(
        service: &KeyPair,
        owner: &PublicKey,
        grant_id: &GrantId,
        epoch: u64,
        record: Option<&RevocationEpoch>,
        revoked: bool,
        binding: &[u8],
    ) -> Result<Self, AccessError> {
        let body = serde_json::to_vec(&EpochBody {
            owner: owner.identifier(),
            grant_id: grant_id.clone(),
            epoch,
            record: record
                .map(RevocationEpoch::digest)
                .transpose()?
                .unwrap_or_default(),
            revoked,
            binding: binding.to_vec(),
        })?;
        Ok(Self {
            signature: service.sign(&signed_bytes(&body))?.as_bytes().to_vec(),
            body,
            record: record.map(|record| {
                Box::new(RecordEvidence {
                    epoch: record.epoch,
                    revoked: record.revoked.clone(),
                    issued_at: record.issued_at,
                    signature: record.signature.as_bytes().to_vec(),
                })
            }),
        })
    }

    /// The accompanying owner record, not yet verified.
    #[must_use]
    pub fn record(&self) -> Option<RevocationEpoch> {
        self.record.as_ref().map(|record| RevocationEpoch {
            epoch: record.epoch,
            revoked: record.revoked.clone(),
            issued_at: record.issued_at,
            signature: SignatureBytes::from_bytes(record.signature.clone()),
        })
    }

    /// Decodes the body without authenticating it.
    pub fn inspect(&self) -> Result<EpochBody, AccessError> {
        if self.body.len() > MAX_NOTICE_BODY {
            return Err(AccessError::Invalid("epoch notice is too large".into()));
        }
        crate::wire::decode_canonical(&self.body)
    }

    /// Authenticates the notice and checks that its owner record agrees.
    pub fn verify(
        &self,
        owner: &PublicKey,
        service: &PublicKey,
        grant_id: &GrantId,
        binding: &[u8],
    ) -> Result<EpochBody, AccessError> {
        if self.body.len() > MAX_NOTICE_BODY {
            return Err(AccessError::Invalid("epoch notice is too large".into()));
        }
        verify_signature(
            service,
            &signed_bytes(&self.body),
            &SignatureBytes::from_bytes(self.signature.clone()),
        )?;
        let body = self.inspect()?;
        if body.owner != owner.identifier() || body.grant_id != *grant_id {
            return Err(AccessError::Authentication);
        }
        if body.binding != binding {
            return Err(AccessError::BindingMismatch);
        }
        match &self.record() {
            Some(record) => {
                record.verify(owner, 0)?;
                if record.digest()? != body.record || record.epoch > body.epoch {
                    return Err(AccessError::Authentication);
                }
                let listed = record.revokes(grant_id);
                if (listed && !body.revoked)
                    || (record.epoch == body.epoch && listed != body.revoked)
                {
                    return Err(AccessError::Authentication);
                }
            }
            None if !body.record.is_empty() => return Err(AccessError::Authentication),
            None => {}
        }
        Ok(body)
    }
}

/// Greatest revocation state a client has accepted from one service.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct EpochMark {
    /// Greatest accepted epoch.
    pub epoch: u64,
    /// Latest accepted owner record.
    pub record: Option<RevocationEpoch>,
    /// Grants a service statement declared revoked without an owner record.
    pub unsigned: Vec<GrantId>,
}

impl EpochMark {
    /// Whether this state records `grant_id` as revoked.
    #[must_use]
    pub fn revokes(&self, grant_id: &GrantId) -> bool {
        self.unsigned.contains(grant_id)
            || self
                .record
                .as_ref()
                .is_some_and(|record| record.revokes(grant_id))
    }

    /// Applies already authenticated evidence and returns whether the mark
    /// changed. `floor` is the epoch this client held when it sent the
    /// request. A reply between `floor` and the current mark raced another
    /// channel and is ignored; anything below `floor` is a rollback.
    pub fn advance(
        &mut self,
        epoch: u64,
        record: Option<&RevocationEpoch>,
        revoked: Option<&GrantId>,
        floor: u64,
    ) -> Result<bool, AccessError> {
        if epoch < floor.min(self.epoch) {
            return Err(AccessError::Rollback);
        }
        let offered = record.map_or(0, |record| record.epoch);
        if offered > epoch {
            return Err(AccessError::Authentication);
        }
        let raced = epoch < self.epoch;
        let mut next = self.clone();
        if let Some(previous) = &self.record {
            if offered < previous.epoch {
                return if raced {
                    Ok(false)
                } else {
                    Err(AccessError::Rollback)
                };
            }
            if let Some(record) = record {
                record.follows(previous)?;
            }
        }
        if raced {
            return Ok(false);
        }
        if let Some(record) = record
            && self
                .record
                .as_ref()
                .is_none_or(|known| known.epoch < offered)
        {
            if !self.unsigned.iter().all(|grant| record.revokes(grant)) {
                return Err(AccessError::Rollback);
            }
            next.unsigned.clear();
            next.record = Some(record.clone());
        }
        next.epoch = epoch;
        if let Some(grant) = revoked
            && !next.revokes(grant)
        {
            next.unsigned.push(grant.clone());
            next.unsigned.sort();
        }
        let changed = next != *self;
        *self = next;
        Ok(changed)
    }
}

/// Client-side enforcement attached to sessions and data channels.
pub trait EpochGuard: Send + Sync {
    /// Stored epoch, captured before an exchange begins.
    fn floor(&self) -> u64;
    /// Authenticates and durably applies a notice. Returns
    /// [`AccessError::Revoked`] when the grant is revoked.
    fn observe(&self, notice: &EpochNotice, binding: &[u8], floor: u64) -> Result<(), AccessError>;
    /// Registers a channel that ends when this grant is cancelled.
    fn attach(&self, channel: ChannelWatch) -> Result<(), AccessError>;
    /// Fails once this grant has been cancelled.
    fn check(&self) -> Result<(), AccessError>;
}

/// Shared handle to an [`EpochGuard`].
#[derive(Clone)]
pub struct Guard(
    /// The enforcement implementation.
    pub Arc<dyn EpochGuard>,
);

impl core::fmt::Debug for Guard {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("Guard")
    }
}

impl core::ops::Deref for Guard {
    type Target = dyn EpochGuard;
    fn deref(&self) -> &Self::Target {
        self.0.as_ref()
    }
}

pub(crate) fn digest_hex(bytes: &[u8]) -> Result<String, AccessError> {
    Ok(hex(&net_crypto::hash::sha384(bytes)?))
}
