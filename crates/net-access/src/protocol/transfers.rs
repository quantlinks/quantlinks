// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authorization and bookkeeping for object transfers.

use std::collections::BTreeMap;

use super::{AccessService, Connection, Response};
use crate::capability::{IntegrationCapability, ResourceKind};
use crate::content::ObjectId;
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::transfer::{
    MAX_STORED_OBJECT_BYTES, ObjectSummary, PendingUpload, TransferPurpose, TransferSource,
    TransferTicket, Upload, VerifiedTicket,
};
use crate::{ContentMode, ObjectDocument, ServiceObjectDelivery};

const TICKET_LIFETIME: u64 = 60;
const UPLOAD_RETENTION: u64 = 600;
const MAX_UPLOADS: usize = 8;
const MAX_UPLOADS_PER_GRANT: usize = 2;
const MAX_OUTBOX: usize = 256;
const DELIVERY_CACHE_BYTES: u64 = 128 * 1024 * 1024;

#[derive(Default)]
pub(super) struct Transfers {
    uploads: BTreeMap<(GrantId, Vec<u8>), PendingUpload>,
    deliveries: BTreeMap<Vec<u8>, (String, TransferSource)>,
}

fn upload_key(ticket: &VerifiedTicket) -> (GrantId, Vec<u8>) {
    (
        ticket.grant_id.clone(),
        ticket.object_id.as_bytes().to_vec(),
    )
}

fn validate_destination(destination: &str) -> Result<(), AccessError> {
    if destination.is_empty()
        || destination.len() > 256
        || destination.chars().any(char::is_control)
    {
        return Err(AccessError::Invalid("invalid destination".into()));
    }
    Ok(())
}

/// Whether a grant covers an object directly or through its mailbox.
fn covers(
    grant: &crate::Grant,
    capability: IntegrationCapability,
    object_id: &ObjectId,
    mailbox: &str,
) -> Result<bool, AccessError> {
    Ok(grant.allows(
        capability,
        ResourceKind::Object,
        &crate::transfer::object_resource_id(object_id)?,
    ) || crate::ResourceId::new(mailbox)
        .is_ok_and(|mailbox| grant.allows(capability, ResourceKind::Mailbox, &mailbox)))
}

impl AccessService {
    pub(super) fn forget_uploads(&mut self, revoked: &[GrantId]) {
        self.transfers
            .uploads
            .retain(|(grant, _), _| !revoked.contains(grant));
    }

    pub(super) fn prune_transfers(&mut self, now: u64) {
        self.transfers
            .uploads
            .retain(|_, upload| upload.active || now < upload.expires_at);
        let objects = &self.objects;
        self.transfers.deliveries.retain(|id, _| {
            ObjectId::from_bytes(id.clone()).is_ok_and(|id| objects.header(&id).is_some())
        });
    }

    /// Restricts the optional protocol capabilities this service accepts.
    pub fn set_supported_capabilities(&mut self, capabilities: &[&str]) {
        self.supported = capabilities.iter().map(|name| (*name).to_owned()).collect();
    }

    /// Authorizes access to one object. Returns the caller-independent check
    /// shared by control requests and live data channels.
    pub(super) fn authorize_object<'a>(
        &'a self,
        connection: &Connection,
        capability: IntegrationCapability,
        object_id: &ObjectId,
        mailbox: &str,
        now: u64,
    ) -> Result<&'a crate::Grant, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        if covers(grant, capability, object_id, mailbox)? {
            Ok(grant)
        } else {
            Err(AccessError::Denied)
        }
    }

    fn store_object(
        &mut self,
        object: ObjectDocument,
        destination: Option<&str>,
        now: u64,
    ) -> Result<ObjectSummary, AccessError> {
        if let Some(destination) = destination
            && self.outbox.len() >= MAX_OUTBOX
            && !self
                .outbox
                .iter()
                .any(|entry| entry.object_id == object.id && entry.destination == destination)
        {
            return Err(AccessError::Invalid("outbox limit reached".into()));
        }
        if let Some(destination) = destination {
            self.check_route(destination, object.layout()?.total_len())?;
        }
        let summary = self.objects.put(object, now)?;
        let queued = destination.map(|destination| super::OutboxEntry {
            destination: destination.to_owned(),
            object_id: summary.id.clone(),
            expires_at: summary.expires_at,
        });
        if let Some(entry) = queued
            && !self.outbox.iter().any(|known| {
                known.object_id == entry.object_id && known.destination == entry.destination
            })
        {
            self.outbox.push(entry);
        }
        Ok(summary)
    }

    pub(super) fn send_object(
        &mut self,
        connection: &Connection,
        destination: &str,
        object: &ObjectDocument,
        now: u64,
    ) -> Result<Response, AccessError> {
        validate_destination(destination)?;
        self.authorize_object(
            connection,
            IntegrationCapability::ObjectSend,
            &object.id,
            &object.body.recipient.mailbox,
            now,
        )?;
        let summary = self.store_object(object.clone(), Some(destination), now)?;
        Ok(Response::ObjectStored { summary })
    }

    /// Returns the exact bytes served for an authorized object transfer.
    ///
    /// # Errors
    ///
    /// Returns missing service key, authentication, expiry, or crypto failure.
    pub fn object_transfer_bytes(
        &mut self,
        id: &ObjectId,
        now: u64,
    ) -> Result<Vec<u8>, AccessError> {
        self.source_for(id, now)?.bytes()
    }

    /// Personal objects stay sealed. Service-terminated objects are opened
    /// with the node-held key and served as a cached node-signed delivery.
    pub(super) fn source_for(
        &mut self,
        id: &ObjectId,
        now: u64,
    ) -> Result<TransferSource, AccessError> {
        let header = self.objects.header(id).ok_or(AccessError::Denied)?;
        header.body().check_time(now)?;
        let source = self.objects.source(id).ok_or(AccessError::Denied)?;
        let recipient = &header.body().recipient;
        if recipient.mode == ContentMode::PersonalEndpoint {
            return Ok(source);
        }
        let key = self
            .service_keys
            .get(&recipient.mailbox)
            .ok_or_else(|| AccessError::Invalid("service mailbox key is not enrolled".into()))?;
        if let Some((key_id, cached)) = self.transfers.deliveries.get(id.as_bytes())
            && key_id == key.key_id()
        {
            return Ok(cached.clone());
        }
        let opened = ObjectDocument::decode(&source.bytes()?)?.open(key, now)?;
        let delivery =
            ServiceObjectDelivery::create(&self.server, id.clone(), recipient.clone(), opened)?;
        let served = TransferSource::from_bytes(delivery.as_bytes().to_vec());
        let cache = &mut self.transfers.deliveries;
        let used = cache.values().fold(served.len(), |sum, (_, entry)| {
            sum.saturating_add(entry.len())
        });
        if used > DELIVERY_CACHE_BYTES {
            cache.clear();
        }
        cache.insert(
            id.as_bytes().to_vec(),
            (key.key_id().to_owned(), served.clone()),
        );
        Ok(served)
    }

    pub(super) fn request_read(
        &mut self,
        connection: &Connection,
        object_id: &ObjectId,
        mailbox: &str,
        offset: u64,
        length: u64,
        now: u64,
    ) -> Result<Response, AccessError> {
        let grant = self.authorize_object(
            connection,
            IntegrationCapability::ObjectTransfer,
            object_id,
            mailbox,
            now,
        )?;
        let (grant_id, subject) = (grant.id()?, grant.body.subject.clone());
        let header = self.objects.header(object_id).ok_or(AccessError::Denied)?;
        if header.body().recipient.mailbox != mailbox {
            return Err(AccessError::Denied);
        }
        let total = self.source_for(object_id, now)?.len();
        let length = if length == 0 {
            total.saturating_sub(offset)
        } else {
            length
        };
        if offset.checked_add(length).is_none_or(|end| end > total) {
            return Err(AccessError::Invalid("range is outside the object".into()));
        }
        let ticket = TransferTicket::issue(
            &self.server,
            self.boot_epoch,
            grant_id,
            subject,
            object_id.clone(),
            mailbox.to_owned(),
            offset,
            length,
            TransferPurpose::Read,
            now,
            TICKET_LIFETIME,
        )?;
        self.objects.pin_range(object_id, ticket.expires_at);
        Ok(Response::Ticket { ticket })
    }

    pub(super) fn request_write(
        &mut self,
        connection: &Connection,
        object_id: ObjectId,
        mailbox: String,
        length: u64,
        destination: Option<String>,
        now: u64,
    ) -> Result<Response, AccessError> {
        crate::content::validate_mailbox(&mailbox)?;
        ObjectId::from_bytes(object_id.as_bytes().to_vec())?;
        if let Some(destination) = &destination {
            validate_destination(destination)?;
        }
        if length == 0
            || usize::try_from(length).map_or(true, |size| size > MAX_STORED_OBJECT_BYTES)
        {
            return Err(AccessError::Invalid(
                "upload length is outside limits".into(),
            ));
        }
        let grant = self.authorize_object(
            connection,
            IntegrationCapability::ObjectSend,
            &object_id,
            &mailbox,
            now,
        )?;
        let (grant_id, subject) = (grant.id()?, grant.body.subject.clone());
        if let Some(destination) = &destination {
            self.check_route(destination, length)?;
        }
        let ticket = TransferTicket::issue(
            &self.server,
            self.boot_epoch,
            grant_id.clone(),
            subject,
            object_id.clone(),
            mailbox.clone(),
            0,
            length,
            TransferPurpose::Write,
            now,
            TICKET_LIFETIME,
        )?;
        let uploads = &mut self.transfers.uploads;
        uploads.retain(|_, upload| upload.active || now < upload.expires_at);
        let key = (grant_id, object_id.as_bytes().to_vec());
        let expires_at = now.saturating_add(UPLOAD_RETENTION);
        if let Some(known) = uploads.get_mut(&key) {
            if known.active {
                return Err(AccessError::Conflict);
            }
            if known.length != length
                || known.destination != destination
                || known.mailbox != mailbox
            {
                known.parked.clear();
            }
            known.mailbox = mailbox;
            known.destination = destination;
            known.length = length;
            known.expires_at = expires_at;
        } else {
            let mine = uploads.keys().filter(|(grant, _)| *grant == key.0).count();
            if uploads.len() >= MAX_UPLOADS || mine >= MAX_UPLOADS_PER_GRANT {
                let abandoned = uploads
                    .iter()
                    .filter(|((grant, _), upload)| {
                        !upload.active && (mine < MAX_UPLOADS_PER_GRANT || *grant == key.0)
                    })
                    .min_by_key(|(_, upload)| upload.expires_at)
                    .map(|(known, _)| known.clone())
                    .ok_or_else(|| AccessError::Invalid("too many uploads in progress".into()))?;
                uploads.remove(&abandoned);
            }
            uploads.insert(
                key,
                PendingUpload {
                    mailbox,
                    destination,
                    length,
                    parked: Vec::new(),
                    active: false,
                    expires_at,
                },
            );
        }
        Ok(Response::Ticket { ticket })
    }

    /// Verifies and consumes a data ticket against live authority. Data
    /// transports call this after proving the device key named by the ticket.
    ///
    /// # Errors
    ///
    /// Returns signature, expiry, restart generation, replay, revocation, or
    /// capability failure.
    pub fn consume_ticket(
        &mut self,
        ticket: &TransferTicket,
        now: u64,
    ) -> Result<VerifiedTicket, AccessError> {
        let verified = ticket.verify(&self.server.public_key(), now)?;
        if verified.server_epoch != self.boot_epoch {
            return Err(AccessError::Expired);
        }
        self.authorize_transfer(&verified, now)?;
        self.ticket_replay.consume(&verified, now)?;
        Ok(verified)
    }

    /// Re-checks a live transfer against current authority.
    ///
    /// # Errors
    ///
    /// Returns revocation, expiry, or denial.
    pub fn authorize_transfer(&self, ticket: &VerifiedTicket, now: u64) -> Result<(), AccessError> {
        let capability = match ticket.purpose {
            TransferPurpose::Read => IntegrationCapability::ObjectTransfer,
            TransferPurpose::Write => IntegrationCapability::ObjectSend,
        };
        let grant = self
            .authority
            .grant_by_id(&ticket.grant_id, &ticket.subject, now)?;
        if covers(grant, capability, &ticket.object_id, &ticket.mailbox)? {
            Ok(())
        } else {
            Err(AccessError::Denied)
        }
    }

    pub(crate) fn transfer_source(
        &mut self,
        ticket: &VerifiedTicket,
        now: u64,
    ) -> Result<TransferSource, AccessError> {
        // A ticket issued before expiry may still be redeemed.
        if let Some(header) = self.objects.header(&ticket.object_id) {
            return self.source_for(
                &ticket.object_id,
                now.min(header.body().expires_at.saturating_sub(1)),
            );
        }
        Err(AccessError::Denied)
    }

    pub(crate) fn begin_upload(
        &mut self,
        ticket: &VerifiedTicket,
        now: u64,
    ) -> Result<Upload, AccessError> {
        let key = upload_key(ticket);
        let upload = self
            .transfers
            .uploads
            .get_mut(&key)
            .ok_or(AccessError::Expired)?;
        if now >= upload.expires_at
            || upload.length != ticket.length
            || upload.mailbox != ticket.mailbox
        {
            return Err(AccessError::Expired);
        }
        if upload.active {
            return Err(AccessError::Conflict);
        }
        upload.active = true;
        Ok(Upload {
            key,
            bytes: core::mem::take(&mut upload.parked),
        })
    }

    pub(crate) fn park_upload(&mut self, upload: Upload) {
        if let Some(pending) = self.transfers.uploads.get_mut(&upload.key) {
            pending.parked = upload.bytes;
            pending.active = false;
        }
    }

    pub(crate) fn commit_upload(
        &mut self,
        ticket: &VerifiedTicket,
        upload: &Upload,
        decoded: Result<ObjectDocument, AccessError>,
        now: u64,
    ) -> Result<ObjectSummary, AccessError> {
        let pending = self
            .transfers
            .uploads
            .remove(&upload.key)
            .ok_or(AccessError::Expired)?;
        self.authorize_transfer(ticket, now)?;
        let object = decoded?;
        if object.id != ticket.object_id || object.body.recipient.mailbox != pending.mailbox {
            return Err(AccessError::Authentication);
        }
        self.transact(|service| service.store_object(object, pending.destination.as_deref(), now))
    }
}
