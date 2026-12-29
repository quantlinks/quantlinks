// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sender-side resolution of personal device directories.

use std::collections::BTreeMap;

use net_access::channel::unix_now;
use net_access::identity::{DirectoryHost, DirectoryMark};
use net_access::protocol::IdentityRecord;
use net_access::{
    AccessError, ContentMode, DeviceDirectory, KeyPair, ObjectDocument, ObjectMetadata, Recipient,
    Request, Response,
};
use serde::{Deserialize, Serialize};

use crate::{AccessClient, AccessClientState};

/// A verified, current directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirectory {
    /// Verified signed directory.
    pub directory: DeviceDirectory,
    /// Monotonic version used for wrapping.
    pub version: u64,
    /// Node to deliver to, or `None` when the connected node hosts it.
    pub destination: Option<String>,
    host: Option<DirectoryHost>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DirectoryMemory {
    /// Newest mark per identity.
    marks: BTreeMap<String, DirectoryMark>,
    /// Identity first seen for each mailbox name on each node.
    pins: BTreeMap<String, String>,
}

impl DirectoryMemory {
    fn record(&mut self, pin: Option<&str>, mark: DirectoryMark) -> Result<bool, AccessError> {
        let mut changed = match self.marks.get(&mark.identity) {
            Some(seen) => seen.succeeds(&mark)?,
            None => true,
        };
        if let Some(pin) = pin {
            match self.pins.get(pin) {
                Some(identity) if *identity != mark.identity => {
                    return Err(AccessError::Authentication);
                }
                Some(_) => {}
                None => {
                    self.pins.insert(pin.to_owned(), mark.identity.clone());
                    changed = true;
                }
            }
        }
        self.marks.insert(mark.identity.clone(), mark);
        Ok(changed)
    }
}

/// Durable resolver for personal directories. Every sighting is recorded in
/// the client state before use, so an older or conflicting directory fails
/// closed across restarts.
#[derive(Debug, Clone)]
pub struct DirectoryResolver {
    state: AccessClientState,
}

impl DirectoryResolver {
    /// Uses the directory memory inside `state`.
    #[must_use]
    pub fn new(state: &AccessClientState) -> Self {
        Self {
            state: state.clone(),
        }
    }

    /// Uses the state the client connected with.
    #[must_use]
    pub fn of(client: &AccessClient) -> Self {
        Self::new(&client.revocations().state())
    }

    /// Resolves a personal identity by its key identifier, wherever in the
    /// mesh its directory is hosted.
    pub fn resolve_identity(
        &self,
        client: &mut AccessClient,
        identity: &str,
    ) -> Result<ResolvedDirectory, AccessError> {
        let record = client.lookup_identity(identity)?;
        let local = record.local;
        let directory = record.usable(identity)?;
        let mut resolved = self.accept(None, directory, unix_now())?;
        if !local {
            resolved.destination = resolved.host.as_ref().map(|host| host.endpoint.clone());
        }
        Ok(resolved)
    }

    /// Resolves a mailbox hosted by the connected node. The first identity
    /// seen for that mailbox on that node is pinned.
    pub fn resolve(
        &self,
        client: &mut AccessClient,
        mailbox: &str,
    ) -> Result<ResolvedDirectory, AccessError> {
        let directory = client
            .resolve_directory(mailbox)?
            .ok_or_else(|| AccessError::Invalid("mailbox has no published directory".into()))?;
        let pin = format!("{}/{mailbox}", client.revocations().scope());
        self.accept(Some(&pin), directory, unix_now())
    }

    /// Verifies and durably records a directory obtained elsewhere.
    pub fn observe(
        &self,
        directory: DeviceDirectory,
        now: u64,
    ) -> Result<ResolvedDirectory, AccessError> {
        self.accept(None, directory, now)
    }

    fn accept(
        &self,
        pin: Option<&str>,
        directory: DeviceDirectory,
        now: u64,
    ) -> Result<ResolvedDirectory, AccessError> {
        directory.verify()?;
        let mark = directory.mark()?;
        let fresh = directory.check_fresh(now);
        if let Err(AccessError::Invalid(reason)) = fresh {
            return Err(AccessError::Invalid(reason));
        }
        // An authentic but expired successor still retires older versions.
        self.state
            .update_directories(|memory| Ok(((), memory.record(pin, mark)?)))?;
        fresh?;
        Ok(ResolvedDirectory {
            version: directory.body.version,
            host: directory.body.host.clone(),
            directory,
            destination: None,
        })
    }

    /// Newest version accepted for an identity.
    pub fn greatest_version(&self, identity: &str) -> Result<Option<u64>, AccessError> {
        self.state.update_directories(|memory| {
            Ok((memory.marks.get(identity).map(|mark| mark.version), false))
        })
    }
}

/// An object sealed to every device of a personal identity.
#[derive(Debug, Clone)]
pub struct SealedPersonalObject {
    /// Signed and encrypted object.
    pub document: ObjectDocument,
    /// Version of the directory used for wrapping.
    pub directory_version: u64,
    /// Node that hosts the recipient, or `None` for the connected node.
    pub destination: Option<String>,
}

impl ResolvedDirectory {
    /// Seals content to the devices listed here. `mailbox` is used only when
    /// the directory names none.
    pub fn seal(
        &self,
        sender: &KeyPair,
        mailbox: &str,
        metadata: ObjectMetadata,
        plaintext: &[u8],
        created_at: u64,
        expires_at: u64,
    ) -> Result<SealedPersonalObject, AccessError> {
        let mailbox = self
            .host
            .as_ref()
            .map_or(mailbox, |host| host.mailbox.as_str());
        let document = ObjectDocument::seal(
            sender,
            Recipient {
                mode: ContentMode::PersonalEndpoint,
                mailbox: mailbox.to_owned(),
            },
            &self.directory.recipient_keys()?,
            metadata,
            plaintext,
            created_at,
            expires_at,
        )?;
        Ok(SealedPersonalObject {
            document,
            directory_version: self.version,
            destination: self.destination.clone(),
        })
    }
}

impl SealedPersonalObject {
    /// Uploads the object and queues it for its host.
    pub fn send(
        &self,
        client: &mut AccessClient,
    ) -> Result<net_access::ObjectSummary, AccessError> {
        client.upload(&self.document, self.destination.as_deref(), |_| true)
    }
}

/// Resolves a mailbox on the connected node and seals an object to every
/// currently enrolled device.
pub fn seal_personal_object(
    client: &mut AccessClient,
    resolver: &DirectoryResolver,
    sender: &KeyPair,
    mailbox: &str,
    metadata: ObjectMetadata,
    plaintext: &[u8],
    created_at: u64,
    expires_at: u64,
) -> Result<SealedPersonalObject, AccessError> {
    resolver
        .resolve(client, mailbox)?
        .seal(sender, mailbox, metadata, plaintext, created_at, expires_at)
}

impl AccessClient {
    /// Raw lookup of an identity. Prefer [`DirectoryResolver::resolve_identity`],
    /// which enforces freshness and rollback rules.
    pub fn lookup_identity(&mut self, identity: &str) -> Result<IdentityRecord, AccessError> {
        match self.call(Request::ResolveIdentity {
            identity: identity.to_owned(),
        })? {
            Response::Identity { record } => Ok(*record),
            _ => Err(crate::unexpected()),
        }
    }
}
