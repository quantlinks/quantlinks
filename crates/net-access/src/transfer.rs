// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Object mailboxes and one-use, device-bound data transfer tickets.

use alloc::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::capability::ResourceId;
use crate::content::{ObjectDocument, ObjectId, Recipient};
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

/// Domain separator for transfer tickets.
const TICKET_DOMAIN: &[u8] = b"quantlinks.integration.ticket.v1\0";

/// Maximum object size retained by a mailbox.
pub const MAX_STORED_OBJECT_BYTES: usize = 64 * 1024 * 1024;

/// Metadata a relay can expose without the object decryption key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectSummary {
    /// Content identifier.
    pub id: ObjectId,
    /// Protection boundary and recipient mailbox.
    pub recipient: Recipient,
    /// Encrypted object size in bytes.
    pub sealed_size: u64,
    /// Creation time in Unix seconds.
    pub created_at: u64,
    /// Expiry time in Unix seconds.
    pub expires_at: u64,
}

/// In-memory object mailbox storage. Production composition replaces this
/// with the persistent object store while keeping the same authority checks.
#[derive(Debug, Default)]
pub struct ObjectStore {
    objects: BTreeMap<Vec<u8>, ObjectDocument>,
}

impl ObjectStore {
    /// Maximum objects retained.
    pub const MAX_OBJECTS: usize = 1024;

    /// Stores an object idempotently by content identifier. A different object
    /// claiming an existing identifier is rejected as an authentication error.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid object, changed duplicate, or quota.
    pub fn put(&mut self, object: ObjectDocument, now: u64) -> Result<ObjectSummary, AccessError> {
        object.verify(now)?;
        let sealed_size = u64::try_from(serde_json::to_vec(&object)?.len())
            .map_err(|_| AccessError::Invalid("object is too large".into()))?;
        if usize::try_from(sealed_size).unwrap_or(usize::MAX) > MAX_STORED_OBJECT_BYTES {
            return Err(AccessError::Invalid("object exceeds storage quota".into()));
        }
        let id = object.id.as_bytes().to_vec();
        if let Some(existing) = self.objects.get(&id) {
            if existing != &object {
                return Err(AccessError::Authentication);
            }
            return Ok(summary(existing, sealed_size));
        }
        if self.objects.len() >= Self::MAX_OBJECTS {
            return Err(AccessError::Invalid("object quota reached".into()));
        }
        let result = summary(&object, sealed_size);
        self.objects.insert(id, object);
        Ok(result)
    }

    /// Lists object summaries for a mailbox. Encrypted metadata is unavailable
    /// to the relay, so listings never contain a filename.
    #[must_use]
    pub fn list(&self, mailbox: &str) -> Vec<ObjectSummary> {
        self.objects
            .values()
            .filter(|object| object.body.recipient.mailbox == mailbox)
            .filter_map(|object| {
                let size = u64::try_from(serde_json::to_vec(object).ok()?.len()).ok()?;
                Some(summary(object, size))
            })
            .collect()
    }

    /// Returns a stored object for a previously authorized range transfer.
    #[must_use]
    pub fn get(&self, id: &ObjectId) -> Option<&ObjectDocument> {
        self.objects.get(id.as_bytes())
    }

    /// Exports immutable stored objects for durable persistence.
    #[must_use]
    pub fn export_objects(&self) -> Vec<ObjectDocument> {
        self.objects.values().cloned().collect()
    }

    /// Restores stored objects and verifies each signed value.
    ///
    /// # Errors
    ///
    /// Returns an authentication or validity error for any object.
    pub fn restore_objects(
        &mut self,
        objects: Vec<ObjectDocument>,
        now: u64,
    ) -> Result<(), AccessError> {
        self.objects.clear();
        if objects.len() > Self::MAX_OBJECTS {
            return Err(AccessError::Invalid("object quota reached".into()));
        }
        for object in objects {
            object.verify(now)?;
            let id = object.id.as_bytes().to_vec();
            if self.objects.insert(id, object).is_some() {
                return Err(AccessError::Invalid("duplicate object identifier".into()));
            }
        }
        Ok(())
    }

    /// Removes expired objects and returns their identifiers.
    pub fn remove_expired(&mut self, now: u64) -> Vec<ObjectId> {
        let expired: Vec<Vec<u8>> = self
            .objects
            .iter()
            .filter(|(_, object)| now >= object.body.expires_at)
            .map(|(id, _)| id.clone())
            .collect();
        let mut removed = Vec::with_capacity(expired.len());
        for id in expired {
            if let Some(object) = self.objects.remove(&id) {
                removed.push(object.id);
            }
        }
        removed
    }
}

fn summary(object: &ObjectDocument, sealed_size: u64) -> ObjectSummary {
    ObjectSummary {
        id: object.id.clone(),
        recipient: object.body.recipient.clone(),
        sealed_size,
        created_at: object.body.created_at,
        expires_at: object.body.expires_at,
    }
}

/// Kind of authorized byte access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TransferPurpose {
    /// Download bytes in the named range.
    Read,
    /// Upload bytes in the named range.
    Write,
}

/// Signed authorization for a data connection. It is not sufficient by itself:
/// the data connection must also prove possession of `subject` and present a
/// live grant to the server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferTicket {
    /// Single-use random ticket identifier.
    pub ticket_id: [u8; 24],
    /// Daemon boot generation that issued this ticket. Tickets from an earlier
    /// process are rejected even if their signature and lifetime are still valid.
    pub server_epoch: [u8; 24],
    /// Grant authorizing the transfer.
    pub grant_id: GrantId,
    /// Device or application public key that must authenticate the data channel.
    pub subject: PublicKey,
    /// Object being transferred.
    pub object_id: ObjectId,
    /// Mailbox whose grant permits the object.
    pub mailbox: String,
    /// Inclusive start offset in the sealed object representation.
    pub offset: u64,
    /// Number of bytes permitted.
    pub length: u64,
    /// Direction of transfer.
    pub purpose: TransferPurpose,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
    /// Server signature over all ticket fields.
    pub signature: SignatureBytes,
}

/// A verified ticket plus its untransmitted random identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedTicket {
    /// Ticket identifier returned for single-use tracking by the data service.
    pub ticket_id: [u8; 24],
    /// Boot generation bound into the signed ticket.
    pub server_epoch: [u8; 24],
    /// Authenticated device key.
    pub subject: PublicKey,
    /// Authorized grant.
    pub grant_id: GrantId,
    /// Object identifier.
    pub object_id: ObjectId,
    /// Inclusive start offset.
    pub offset: u64,
    /// Authorized byte count.
    pub length: u64,
    /// Direction.
    pub purpose: TransferPurpose,
    /// Expiry.
    pub expires_at: u64,
}

impl TransferTicket {
    /// Issues a bounded, short-lived ticket. A caller must authorize the
    /// grant, mailbox, object, capability, and range before invoking this.
    ///
    /// # Errors
    ///
    /// Returns an error for impossible range, expiry, or signing failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "ticket fields are explicit authorization inputs"
    )]
    pub fn issue(
        server: &KeyPair,
        server_epoch: [u8; 24],
        grant_id: GrantId,
        subject: PublicKey,
        object_id: ObjectId,
        mailbox: String,
        offset: u64,
        length: u64,
        purpose: TransferPurpose,
        now: u64,
        lifetime: u64,
    ) -> Result<Self, AccessError> {
        if length == 0 || length > u64::try_from(MAX_STORED_OBJECT_BYTES).unwrap_or(u64::MAX) {
            return Err(AccessError::Invalid(
                "transfer length is outside limits".into(),
            ));
        }
        if offset.checked_add(length).is_none() {
            return Err(AccessError::Invalid("transfer range overflows".into()));
        }
        if lifetime == 0 || lifetime > 300 {
            return Err(AccessError::Invalid(
                "transfer tickets last between 1 and 300 seconds".into(),
            ));
        }
        let mut ticket = Self {
            ticket_id: net_crypto::random_array::<24>()?,
            server_epoch,
            grant_id,
            subject,
            object_id,
            mailbox,
            offset,
            length,
            purpose,
            expires_at: now.saturating_add(lifetime),
            signature: server.sign(b"")?,
        };
        ticket.signature = server.sign(&ticket_bytes(&ticket)?)?;
        Ok(ticket)
    }

    /// Verifies the server signature and expiry. Single-use consumption and
    /// live grant checks belong to the data service, not this value.
    ///
    /// # Errors
    ///
    /// Returns an error for bad validity, signature, expiry, or range.
    pub fn verify(&self, server: &PublicKey, now: u64) -> Result<VerifiedTicket, AccessError> {
        if self.expires_at <= now {
            return Err(AccessError::Expired);
        }
        if self.length == 0
            || self.offset.checked_add(self.length).is_none()
            || self.length > u64::try_from(MAX_STORED_OBJECT_BYTES).unwrap_or(u64::MAX)
        {
            return Err(AccessError::Invalid("invalid transfer range".into()));
        }
        verify_signature(server, &ticket_bytes(self)?, &self.signature)?;
        Ok(VerifiedTicket {
            ticket_id: self.ticket_id,
            server_epoch: self.server_epoch,
            subject: self.subject.clone(),
            grant_id: self.grant_id.clone(),
            object_id: self.object_id.clone(),
            offset: self.offset,
            length: self.length,
            purpose: self.purpose,
            expires_at: self.expires_at,
        })
    }
}

fn ticket_bytes(ticket: &TransferTicket) -> Result<Vec<u8>, AccessError> {
    let unsigned = (
        ticket.ticket_id,
        ticket.server_epoch,
        &ticket.grant_id,
        &ticket.subject,
        &ticket.object_id,
        &ticket.mailbox,
        ticket.offset,
        ticket.length,
        ticket.purpose,
        ticket.expires_at,
    );
    let encoded = serde_json::to_vec(&unsigned)?;
    let mut output = Vec::with_capacity(TICKET_DOMAIN.len().saturating_add(encoded.len()));
    output.extend_from_slice(TICKET_DOMAIN);
    output.extend_from_slice(&encoded);
    Ok(output)
}

/// Tracks single-use ticket identifiers for one data service.
#[derive(Debug, Default)]
pub struct TicketReplayCache {
    consumed: BTreeMap<[u8; 24], u64>,
}

impl TicketReplayCache {
    /// Consumes a verified ticket identifier. The caller must consume only
    /// after checking the subject proof, grant, and range.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Authentication`] when the ticket was already used.
    pub fn consume(&mut self, ticket: &VerifiedTicket, now: u64) -> Result<(), AccessError> {
        self.prune(now);
        if self
            .consumed
            .insert(ticket.ticket_id, ticket.expires_at)
            .is_some()
        {
            return Err(AccessError::Authentication);
        }
        Ok(())
    }

    /// Removes expired identifiers. A ticket cannot be accepted after expiry,
    /// so forgetting it cannot permit reuse.
    pub fn prune(&mut self, now: u64) {
        self.consumed.retain(|_, expiry| now < *expiry);
    }
}

/// Maps an object identifier to the resource identifier used by the policy.
///
/// # Errors
///
/// Returns an error for an invalid object identifier length.
pub fn object_resource_id(id: &ObjectId) -> Result<ResourceId, AccessError> {
    ResourceId::new(format!("object:{}", crate::key::hex(id.as_bytes())))
}
