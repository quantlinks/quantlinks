// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Object mailboxes and one-use, device-bound data transfer tickets.

use alloc::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::capability::ResourceId;
use crate::content::{ObjectDocument, ObjectId, Recipient};
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::store::{BlobStore, storage};

/// Domain separator for transfer tickets.
const TICKET_DOMAIN: &[u8] = b"quantlinks.integration.ticket.v1\0";

/// Maximum lifetime of one transfer ticket in seconds.
pub const MAX_TRANSFER_TICKET_LIFETIME_SECS: u64 = 300;

/// Maximum object size retained by a mailbox.
pub const MAX_STORED_OBJECT_BYTES: usize = crate::content::MAX_CONTAINER_BYTES;

/// One object waiting for durable mesh delivery to a destination endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OutboundObject {
    /// Destination mesh endpoint text.
    pub destination: String,
    /// Signed encrypted object.
    pub object: ObjectDocument,
}

/// Metadata a relay can expose without the object decryption key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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

/// Object mailbox index. Containers live in memory or in a [`BlobStore`].
#[derive(Debug, Clone)]
pub struct ObjectStore {
    objects: BTreeMap<Vec<u8>, Stored>,
    blobs: Option<BlobStore>,
    quota_bytes: u64,
    used_bytes: u64,
    active_ranges: BTreeMap<Vec<u8>, Vec<u64>>,
}

#[derive(Debug, Clone)]
struct Stored {
    source: TransferSource,
    header: Arc<crate::ObjectHeader>,
    origin: Option<String>,
}

/// Serves bytes of one container. Holding a source pins the object against
/// garbage collection.
#[derive(Debug, Clone)]
pub struct TransferSource(Arc<Source>);

#[derive(Debug)]
enum Source {
    Memory(Vec<u8>),
    Blob { path: PathBuf, length: u64 },
}

fn outside() -> AccessError {
    AccessError::Invalid("range is outside the object".into())
}

impl TransferSource {
    pub(crate) fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(Arc::new(Source::Memory(bytes)))
    }

    fn blob(path: PathBuf, length: u64) -> Self {
        Self(Arc::new(Source::Blob { path, length }))
    }

    /// Total length in bytes.
    #[must_use]
    pub fn len(&self) -> u64 {
        match self.0.as_ref() {
            Source::Memory(bytes) => u64::try_from(bytes.len()).unwrap_or(u64::MAX),
            Source::Blob { length, .. } => *length,
        }
    }

    /// Whether the source is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Copies one exact range.
    pub fn read(&self, offset: u64, length: usize) -> Result<Vec<u8>, AccessError> {
        use std::io::{Read as _, Seek as _};
        let end = u64::try_from(length)
            .ok()
            .and_then(|length| offset.checked_add(length))
            .ok_or_else(outside)?;
        if end > self.len() {
            return Err(outside());
        }
        match self.0.as_ref() {
            Source::Memory(bytes) => {
                let start = usize::try_from(offset).map_err(|_| outside())?;
                bytes
                    .get(start..start.saturating_add(length))
                    .map(<[u8]>::to_vec)
                    .ok_or_else(outside)
            }
            Source::Blob { path, .. } => {
                let mut file = fs::File::open(path).map_err(storage)?;
                file.seek(std::io::SeekFrom::Start(offset))
                    .map_err(storage)?;
                let mut bytes = vec![0_u8; length];
                file.read_exact(&mut bytes).map_err(storage)?;
                Ok(bytes)
            }
        }
    }

    /// Copies the whole container.
    pub fn bytes(&self) -> Result<Vec<u8>, AccessError> {
        self.read(0, usize::try_from(self.len()).map_err(|_| outside())?)
    }

    fn leased(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }
}

impl crate::ObjectHeader {
    /// Relay-visible summary of the object.
    #[must_use]
    pub fn summary(&self) -> ObjectSummary {
        ObjectSummary {
            id: self.id().clone(),
            recipient: self.body().recipient.clone(),
            sealed_size: self.layout().total_len(),
            created_at: self.body().created_at,
            expires_at: self.body().expires_at,
        }
    }
}

/// Upload being received on a data channel.
#[derive(Debug)]
pub(crate) struct Upload {
    pub(crate) key: (GrantId, Vec<u8>),
    pub(crate) bytes: Vec<u8>,
}

/// Upload bookkeeping kept between attempts.
#[derive(Debug, Clone)]
pub(crate) struct PendingUpload {
    pub(crate) mailbox: String,
    pub(crate) destination: Option<String>,
    pub(crate) length: u64,
    pub(crate) parked: Vec<u8>,
    pub(crate) active: bool,
    pub(crate) expires_at: u64,
}

impl Upload {
    pub(crate) fn received(&self) -> u64 {
        u64::try_from(self.bytes.len()).unwrap_or(u64::MAX)
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }
}

/// Durable index entry of one stored object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ObjectIndexEntry {
    /// Object identifier, which names the blob.
    pub id: ObjectId,
    /// Encoded size.
    pub size: u64,
    /// Mesh peer charged for the object, when it arrived from another node.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}

impl Default for ObjectStore {
    fn default() -> Self {
        Self {
            objects: BTreeMap::new(),
            blobs: None,
            quota_bytes: Self::DEFAULT_QUOTA_BYTES,
            used_bytes: 0,
            active_ranges: BTreeMap::new(),
        }
    }
}

impl ObjectStore {
    /// Hard upper bound on retained objects.
    pub const MAX_OBJECTS: usize = 4096;
    /// Hard upper bound on retained bytes.
    pub const DEFAULT_QUOTA_BYTES: u64 = 512 * 1024 * 1024;

    /// Lowers the storage quota.
    pub fn set_quota(&mut self, quota_bytes: u64) {
        self.quota_bytes = quota_bytes.min(Self::DEFAULT_QUOTA_BYTES);
    }

    /// Configured quota.
    #[must_use]
    pub const fn quota_bytes(&self) -> u64 {
        self.quota_bytes
    }

    /// Bytes currently charged.
    #[must_use]
    pub const fn used_bytes(&self) -> u64 {
        self.used_bytes
    }

    /// Keeps an object from collection until `expires_at`.
    pub fn pin_range(&mut self, id: &ObjectId, expires_at: u64) {
        self.active_ranges
            .entry(id.as_bytes().to_vec())
            .or_default()
            .push(expires_at);
    }

    fn prune_pins(&mut self, now: u64) {
        for pins in self.active_ranges.values_mut() {
            pins.retain(|expiry| now < *expiry);
        }
        self.active_ranges.retain(|_, pins| !pins.is_empty());
    }

    /// Fails when `size` more bytes would exceed the quota.
    pub fn check_capacity(&self, size: u64) -> Result<(), AccessError> {
        if self.objects.len() >= Self::MAX_OBJECTS {
            return Err(AccessError::Invalid("object quota reached".into()));
        }
        if self.used_bytes.saturating_add(size) > self.quota_bytes {
            return Err(AccessError::Invalid("object storage quota reached".into()));
        }
        Ok(())
    }

    /// Verifies and stores an object.
    pub fn put(&mut self, object: ObjectDocument, now: u64) -> Result<ObjectSummary, AccessError> {
        let header = object.checked(now)?;
        self.insert(&object, header, None)
    }

    pub(crate) fn insert(
        &mut self,
        object: &ObjectDocument,
        header: crate::ObjectHeader,
        origin: Option<String>,
    ) -> Result<ObjectSummary, AccessError> {
        let id = header.id().clone();
        if let Some(existing) = self.objects.get(id.as_bytes()) {
            return Ok(existing.header.summary());
        }
        let size = header.layout().total_len();
        self.check_capacity(size)?;
        let mut bytes = header.encoded().to_vec();
        for chunk in &object.chunks {
            bytes.extend_from_slice(chunk);
        }
        let source = match &self.blobs {
            Some(blobs) => TransferSource::blob(blobs.install(&id, &bytes)?, size),
            None => TransferSource::from_bytes(bytes),
        };
        let summary = header.summary();
        self.used_bytes = self.used_bytes.saturating_add(size);
        self.objects.insert(
            id.as_bytes().to_vec(),
            Stored {
                source,
                header: Arc::new(header),
                origin,
            },
        );
        Ok(summary)
    }

    /// Lists objects in one mailbox.
    #[must_use]
    pub fn list(&self, mailbox: &str) -> Vec<ObjectSummary> {
        self.objects
            .values()
            .filter(|stored| stored.header.body().recipient.mailbox == mailbox)
            .map(|stored| stored.header.summary())
            .collect()
    }

    /// Lists every stored object.
    #[must_use]
    pub fn summaries(&self) -> Vec<ObjectSummary> {
        self.objects
            .values()
            .map(|stored| stored.header.summary())
            .collect()
    }

    /// Bytes charged to one origin.
    #[must_use]
    pub fn used_by(&self, origin: &str) -> u64 {
        self.objects
            .values()
            .filter(|stored| stored.origin.as_deref() == Some(origin))
            .fold(0, |sum, stored| sum.saturating_add(stored.source.len()))
    }

    /// Verified header of a stored object.
    #[must_use]
    pub fn header(&self, id: &ObjectId) -> Option<Arc<crate::ObjectHeader>> {
        self.objects
            .get(id.as_bytes())
            .map(|stored| Arc::clone(&stored.header))
    }

    /// Leased byte source of a stored object.
    #[must_use]
    pub fn source(&self, id: &ObjectId) -> Option<TransferSource> {
        self.objects
            .get(id.as_bytes())
            .map(|stored| stored.source.clone())
    }

    /// Reads and verifies a whole stored object.
    #[must_use]
    pub fn get(&self, id: &ObjectId) -> Option<ObjectDocument> {
        let stored = self.objects.get(id.as_bytes())?;
        ObjectDocument::decode(&stored.source.bytes().ok()?).ok()
    }

    /// Returns every stored object.
    #[must_use]
    pub fn export_objects(&self) -> Vec<ObjectDocument> {
        self.objects
            .values()
            .filter_map(|stored| self.get(stored.header.id()))
            .collect()
    }

    /// Restores stored objects and verifies each signed value. Objects that
    /// expired while the service was stopped are dropped.
    pub fn restore_objects(
        &mut self,
        objects: Vec<ObjectDocument>,
        now: u64,
    ) -> Result<(), AccessError> {
        self.objects.clear();
        self.used_bytes = 0;
        for object in objects {
            let header = object.checked(object.body.created_at)?;
            if self.objects.contains_key(object.id.as_bytes()) {
                return Err(AccessError::Invalid("duplicate object identifier".into()));
            }
            if now < object.body.expires_at {
                self.insert(&object, header, None)?;
            }
        }
        Ok(())
    }

    pub(crate) fn attach(
        blobs: BlobStore,
        entries: Vec<ObjectIndexEntry>,
        quota: u64,
    ) -> Result<Self, AccessError> {
        let mut store = Self {
            quota_bytes: quota,
            ..Self::default()
        };
        for entry in entries {
            let (header, path) = blobs.header(entry.id.as_bytes())?;
            if header.layout().total_len() != entry.size {
                return Err(storage("stored blob size does not match its index"));
            }
            store.used_bytes = store.used_bytes.saturating_add(entry.size);
            store.objects.insert(
                entry.id.as_bytes().to_vec(),
                Stored {
                    source: TransferSource::blob(path, entry.size),
                    header: Arc::new(header),
                    origin: entry.origin,
                },
            );
        }
        store.blobs = Some(blobs);
        Ok(store)
    }

    pub(crate) fn index(&self) -> Vec<ObjectIndexEntry> {
        self.objects
            .values()
            .map(|stored| ObjectIndexEntry {
                id: stored.header.id().clone(),
                size: stored.source.len(),
                origin: stored.origin.clone(),
            })
            .collect()
    }

    /// Deletes blobs no longer indexed. Call only after the index committed.
    pub(crate) fn sweep(&self) -> Result<usize, AccessError> {
        match &self.blobs {
            Some(blobs) => blobs.sweep(&self.objects.keys().cloned().collect()),
            None => Ok(0),
        }
    }

    pub(crate) fn collectable(&mut self, now: u64) -> Vec<Vec<u8>> {
        self.prune_pins(now);
        self.objects
            .iter()
            .filter(|(id, stored)| {
                now >= stored.header.body().expires_at
                    && !self.active_ranges.contains_key(*id)
                    && !stored.source.leased()
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(crate) fn remove(&mut self, ids: &[Vec<u8>]) -> Vec<ObjectId> {
        let mut removed = Vec::new();
        for id in ids {
            if let Some(stored) = self.objects.remove(id) {
                self.used_bytes = self.used_bytes.saturating_sub(stored.source.len());
                removed.push(stored.header.id().clone());
            }
        }
        removed
    }

    /// Removes expired, unpinned objects from the index.
    pub fn remove_expired(&mut self, now: u64) -> Vec<ObjectId> {
        let ids = self.collectable(now);
        self.remove(&ids)
    }
}

/// Kind of authorized byte access.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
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
    /// Mailbox bound into the ticket.
    pub mailbox: String,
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
        if lifetime == 0 || lifetime > MAX_TRANSFER_TICKET_LIFETIME_SECS {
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
            signature: SignatureBytes::from_bytes(Vec::new()),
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
            mailbox: self.mailbox.clone(),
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
        self.consume_id(ticket.ticket_id, ticket.expires_at, now)
    }

    /// Consumes a raw single-use ticket identifier for another signed ticket
    /// family such as interactive service streams.
    ///
    /// # Errors
    ///
    /// Returns authentication failure when the identifier was already used.
    pub fn consume_id(
        &mut self,
        ticket_id: [u8; 24],
        expires_at: u64,
        now: u64,
    ) -> Result<(), AccessError> {
        self.prune(now);
        if self.consumed.insert(ticket_id, expires_at).is_some() {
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
