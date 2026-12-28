// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Framed, mutually authenticated control protocol shared by local and remote
//! transports. Framing is deliberately independent of sockets.

use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::content::ObjectId;
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::resource::{ChangeOutcome, ChangeRequest, ResourceSnapshot, ResourceStore, WatchResult};
use crate::session::{SessionAuthority, SessionId};
use crate::transfer::{ObjectStore, ObjectSummary, TransferPurpose, TransferTicket};

/// Public control protocol major version.
pub const PROTOCOL_VERSION: u16 = 1;
/// Maximum encoded control frame. Bulk bytes never use this protocol.
pub const MAX_CONTROL_FRAME: usize = 1024 * 1024;

/// Domain separator for connection challenge signatures.
const CHALLENGE_DOMAIN: &[u8] = b"quantlinks.integration.challenge.v1\0";
/// Domain separator for client proof signatures.
const PROOF_DOMAIN: &[u8] = b"quantlinks.integration.proof.v1\0";
/// Domain separator for channel bindings.
const BINDING_DOMAIN: &[u8] = b"quantlinks.integration.binding.v1\0";

/// Stable public error category. It never contains internal details or secrets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorCode {
    /// Authentication failed.
    Authentication,
    /// Authorization expired.
    Expired,
    /// Authorization was revoked.
    Revoked,
    /// Operation is not granted.
    Denied,
    /// Connection binding mismatch.
    BindingMismatch,
    /// Request was invalid.
    Invalid,
    /// Revision conflict.
    Conflict,
    /// Internal cryptographic or storage failure.
    Internal,
}

impl From<&AccessError> for ErrorCode {
    fn from(error: &AccessError) -> Self {
        match error {
            AccessError::Authentication => Self::Authentication,
            AccessError::Expired => Self::Expired,
            AccessError::Revoked => Self::Revoked,
            AccessError::Denied => Self::Denied,
            AccessError::BindingMismatch => Self::BindingMismatch,
            AccessError::Invalid(_) => Self::Invalid,
            AccessError::Conflict => Self::Conflict,
            AccessError::Crypto(_) | AccessError::Encoding(_) => Self::Internal,
        }
    }
}

/// First message from an application on a new control connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientHello {
    /// Protocol major version.
    pub version: u16,
    /// Durable grant being presented.
    pub grant_id: GrantId,
    /// Application public key. It must match the grant subject.
    pub subject: PublicKey,
    /// Fresh client nonce for this connection.
    pub client_nonce: [u8; 24],
}

/// Server challenge proving control of the owner authority and supplying
/// freshness for the channel binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerChallenge {
    /// Owner/server access public key.
    pub server: PublicKey,
    /// Fresh server nonce.
    pub server_nonce: [u8; 24],
    /// Signature over the hello and server nonce.
    pub signature: SignatureBytes,
}

/// Client proof of possession of the application key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientProof {
    /// Signature over the complete handshake transcript.
    pub signature: SignatureBytes,
}

/// Established session notice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Welcome {
    /// Session identifier. The channel binding remains local to both ends.
    pub session_id: SessionId,
}

/// Authenticated control requests. Every operation is authorized again
/// against the live session and current revocation state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case")]
pub enum Request {
    /// List resources of one kind visible to the grant.
    ListResources {
        /// Resource kind.
        kind: ResourceKind,
    },
    /// Read one authorized resource.
    GetResource {
        /// Resource identifier.
        id: ResourceId,
    },
    /// Apply a typed change through the transport adapter.
    ApplyChange {
        /// Revisioned field changes.
        change: ChangeRequest,
        /// Optional idempotency key.
        idempotency_key: Option<String>,
    },
    /// Write a declared secret. The value is never echoed or projected.
    SetSecret {
        /// Owning resource.
        resource: ResourceId,
        /// Declared secret field.
        field: String,
        /// Write-only value.
        value: Vec<u8>,
    },
    /// Resume a bounded resource watch.
    Watch {
        /// Resource kind.
        kind: ResourceKind,
        /// Last event sequence.
        after: u64,
    },
    /// List encrypted object summaries in an authorized mailbox.
    ListObjects {
        /// Mailbox identifier.
        mailbox: String,
    },
    /// Request a one-use ticket for a bounded object read.
    RequestRead {
        /// Object being read.
        object_id: ObjectId,
        /// Mailbox whose grant is evaluated.
        mailbox: String,
        /// Inclusive offset in the sealed object encoding.
        offset: u64,
        /// Number of sealed bytes.
        length: u64,
    },
    /// Close the session without revoking its durable grant.
    Close,
}

/// Responses to authenticated requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Response {
    /// Resources visible to the caller.
    Resources {
        /// Filtered snapshots.
        resources: Vec<ResourceSnapshot>,
        /// Current projection sequence.
        sequence: u64,
    },
    /// One resource, or none when it is not visible.
    Resource {
        /// Snapshot when visible.
        snapshot: Option<ResourceSnapshot>,
    },
    /// Committed change outcome.
    Change {
        /// Outcome.
        outcome: ChangeOutcome,
    },
    /// Secret write metadata.
    SecretSet {
        /// Non-secret length acknowledgement.
        length: usize,
    },
    /// Projected watch result.
    Watch {
        /// Events or reset snapshot.
        result: WatchResult,
    },
    /// Encrypted object summaries.
    Objects {
        /// Summaries without private metadata.
        objects: Vec<ObjectSummary>,
    },
    /// One-use transfer ticket.
    Ticket {
        /// Authorized, signed ticket.
        ticket: TransferTicket,
    },
    /// Session closed.
    Closed,
    /// Request was refused. Messages carry a closed category only.
    Error {
        /// Stable public category.
        code: ErrorCode,
    },
}

/// Complete public durable access state. It contains no private keys, client
/// sessions, or transfer tickets.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccessSnapshot {
    /// Snapshot format version.
    pub version: u16,
    /// Pinned owner access public key.
    pub owner: PublicKey,
    /// Owner-signed durable grants.
    pub grants: Vec<crate::Grant>,
    /// Revoked grant identifiers.
    pub revoked: Vec<GrantId>,
    /// Public resource state and schemas.
    pub resources: Vec<crate::ResourceRecordState>,
    /// Immutable encrypted objects.
    pub objects: Vec<crate::ObjectDocument>,
}

/// Stateful server for one authenticated control connection.
#[derive(Debug)]
pub struct Connection {
    session_id: SessionId,
    binding: [u8; 48],
    closed: bool,
}

/// Owner-side access service composed from access state, resources, objects,
/// and signing keys. Transports own connection lifetime and serialization.
#[derive(Debug)]
pub struct AccessService {
    authority: SessionAuthority,
    server: KeyPair,
    resources: ResourceStore,
    objects: ObjectStore,
    ticket_replay: crate::transfer::TicketReplayCache,
    boot_epoch: [u8; 24],
}

impl AccessService {
    /// Creates a service pinned to the owner authority key. The server key
    /// signs grants, challenges, and transfer tickets.
    ///
    /// # Errors
    ///
    /// Returns an error when secure randomness for the boot generation fails.
    pub fn new(
        server: KeyPair,
        resources: ResourceStore,
        objects: ObjectStore,
    ) -> Result<Self, AccessError> {
        let owner = server.public_key();
        Ok(Self {
            authority: SessionAuthority::new(owner),
            server,
            resources,
            objects,
            ticket_replay: crate::transfer::TicketReplayCache::default(),
            boot_epoch: net_crypto::random_array::<24>()?,
        })
    }

    /// Exports durable public state for atomic storage.
    ///
    /// # Errors
    ///
    /// Returns an error if a grant identifier cannot be derived.
    pub fn snapshot(&self) -> Result<AccessSnapshot, AccessError> {
        let (grants, revoked) = self.authority.export_grants();
        Ok(AccessSnapshot {
            version: 1,
            owner: self.owner_key(),
            grants,
            revoked,
            resources: self.resources.export_state(),
            objects: self.objects.export_objects(),
        })
    }

    /// Rebuilds a service from durable state. Every grant, revocation,
    /// resource schema, and object is verified before the service is returned.
    ///
    /// # Errors
    ///
    /// Returns an authentication, corruption, or key mismatch error.
    pub fn restore(
        server: KeyPair,
        snapshot: AccessSnapshot,
        now: u64,
    ) -> Result<Self, AccessError> {
        if snapshot.version != 1 || snapshot.owner != server.public_key() {
            return Err(AccessError::Authentication);
        }
        let owner = server.public_key();
        let mut authority = SessionAuthority::new(owner);
        authority.restore_grants(snapshot.grants, &snapshot.revoked, now)?;
        let mut resources = ResourceStore::default();
        resources.import_state(snapshot.resources)?;
        let mut objects = ObjectStore::default();
        objects.restore_objects(snapshot.objects, now)?;
        Ok(Self {
            authority,
            server,
            resources,
            objects,
            ticket_replay: crate::transfer::TicketReplayCache::default(),
            boot_epoch: net_crypto::random_array::<24>()?,
        })
    }

    /// Returns the owner public key applications pin during pairing.
    #[must_use]
    pub fn owner_key(&self) -> PublicKey {
        self.server.public_key()
    }

    /// Registers an owner-signed grant.
    ///
    /// # Errors
    ///
    /// Returns grant validation, replay, or collision failure.
    pub fn register_grant(
        &mut self,
        grant: crate::Grant,
        now: u64,
    ) -> Result<GrantId, AccessError> {
        self.authority.register_grant(grant, now)
    }

    /// Revokes a grant and its sessions.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown grant.
    pub fn revoke_grant(&mut self, grant_id: &GrantId) -> Result<(), AccessError> {
        self.authority.revoke_grant(grant_id)
    }

    /// Mutable resource store used by the daemon's typed operation adapter.
    pub fn resources_mut(&mut self) -> &mut ResourceStore {
        &mut self.resources
    }

    /// Mutable object store used by the daemon's delivery adapter.
    pub fn objects_mut(&mut self) -> &mut ObjectStore {
        &mut self.objects
    }

    pub(crate) fn objects_ref(&self) -> &ObjectStore {
        &self.objects
    }

    fn challenge(
        &self,
        hello: &ClientHello,
        server_nonce: [u8; 24],
    ) -> Result<ServerChallenge, AccessError> {
        if hello.version != PROTOCOL_VERSION {
            return Err(AccessError::Invalid("unsupported protocol version".into()));
        }
        let signature = self
            .server
            .sign(&transcript(CHALLENGE_DOMAIN, hello, server_nonce)?)?;
        Ok(ServerChallenge {
            server: self.server.public_key(),
            server_nonce,
            signature,
        })
    }

    fn open(
        &mut self,
        hello: &ClientHello,
        challenge: &ServerChallenge,
        proof: &ClientProof,
        now: u64,
        lifetime: u64,
    ) -> Result<(Connection, Welcome), AccessError> {
        if challenge.server != self.server.public_key() {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            &challenge.server,
            &transcript(CHALLENGE_DOMAIN, hello, challenge.server_nonce)?,
            &challenge.signature,
        )?;
        verify_signature(
            &hello.subject,
            &transcript(PROOF_DOMAIN, hello, challenge.server_nonce)?,
            &proof.signature,
        )?;
        let mut binding_input = Vec::from(BINDING_DOMAIN);
        binding_input.extend_from_slice(&transcript(PROOF_DOMAIN, hello, challenge.server_nonce)?);
        let binding = net_crypto::hash::sha384(&binding_input)?;
        let session =
            self.authority
                .open_session(&hello.grant_id, &hello.subject, binding, now, lifetime)?;
        Ok((
            Connection {
                session_id: session.id.clone(),
                binding,
                closed: false,
            },
            Welcome {
                session_id: session.id,
            },
        ))
    }

    fn dispatch(
        &mut self,
        connection: &mut Connection,
        request: Request,
        now: u64,
    ) -> Result<Response, AccessError> {
        if connection.closed {
            return Err(AccessError::Revoked);
        }
        let result = match request {
            Request::ListResources { kind } => self.list_resources(connection, kind, now),
            Request::GetResource { id } => self.get_resource(connection, &id, now),
            Request::ApplyChange {
                change,
                idempotency_key,
            } => self.apply_change(connection, &change, idempotency_key.as_deref(), now),
            Request::SetSecret {
                resource,
                field,
                value,
            } => self.set_secret(connection, &resource, &field, value, now),
            Request::Watch { kind, after } => self.watch(connection, kind, after, now),
            Request::ListObjects { mailbox } => self.list_objects(connection, &mailbox, now),
            Request::RequestRead {
                object_id,
                mailbox,
                offset,
                length,
            } => self.request_read(connection, &object_id, &mailbox, offset, length, now),
            Request::Close => {
                self.authority.close_session(&connection.session_id);
                connection.closed = true;
                Ok(Response::Closed)
            }
        }?;
        Ok(result)
    }

    fn list_resources(
        &self,
        connection: &Connection,
        kind: ResourceKind,
        now: u64,
    ) -> Result<Response, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        let capability = read_capability(kind);
        let resources = self
            .resources
            .list(kind)
            .into_iter()
            .filter(|resource| grant.allows(capability, kind, &resource.id))
            .collect();
        Ok(Response::Resources {
            resources,
            sequence: self.resources.sequence(),
        })
    }

    fn get_resource(
        &self,
        connection: &Connection,
        id: &ResourceId,
        now: u64,
    ) -> Result<Response, AccessError> {
        let maybe_snapshot = self.resources.snapshot(id);
        let kind = maybe_snapshot.map(|resource| resource.kind);
        let maybe_capability = kind.map(read_capability);
        let Some((visible_snapshot, visible_capability)) = maybe_snapshot.zip(maybe_capability)
        else {
            self.authority
                .grant_for(&connection.session_id, &connection.binding, now)?;
            return Ok(Response::Resource { snapshot: None });
        };
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            visible_capability,
            kind.unwrap_or(ResourceKind::Node),
            id,
            now,
        )?;
        Ok(Response::Resource {
            snapshot: Some(visible_snapshot.clone()),
        })
    }

    fn apply_change(
        &mut self,
        connection: &Connection,
        change: &ChangeRequest,
        idempotency_key: Option<&str>,
        now: u64,
    ) -> Result<Response, AccessError> {
        let kind = self
            .resources
            .snapshot(&change.resource)
            .map(|resource| resource.kind)
            .ok_or(AccessError::Denied)?;
        let capability = write_capability(kind).ok_or(AccessError::Denied)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            capability,
            kind,
            &change.resource,
            now,
        )?;
        let outcome = self.resources.apply(change, idempotency_key)?;
        Ok(Response::Change { outcome })
    }

    fn set_secret(
        &mut self,
        connection: &Connection,
        resource: &ResourceId,
        field: &str,
        value: Vec<u8>,
        now: u64,
    ) -> Result<Response, AccessError> {
        let kind = self
            .resources
            .snapshot(resource)
            .map(|snapshot| snapshot.kind)
            .ok_or(AccessError::Denied)?;
        let capability = write_capability(kind).ok_or(AccessError::Denied)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            capability,
            kind,
            resource,
            now,
        )?;
        let length = self.resources.set_secret(resource, field, value)?;
        Ok(Response::SecretSet { length })
    }

    fn watch(
        &self,
        connection: &Connection,
        kind: ResourceKind,
        after: u64,
        now: u64,
    ) -> Result<Response, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        let capability = read_capability(kind);
        let result = self.resources.changes_since(after, |event_kind, id| {
            event_kind == kind && grant.allows(capability, event_kind, id)
        });
        Ok(Response::Watch { result })
    }

    fn list_objects(
        &self,
        connection: &Connection,
        mailbox: &str,
        now: u64,
    ) -> Result<Response, AccessError> {
        let mailbox_id = ResourceId::new(mailbox)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::ObjectList,
            ResourceKind::Mailbox,
            &mailbox_id,
            now,
        )?;
        Ok(Response::Objects {
            objects: self.objects.list(mailbox),
        })
    }

    fn request_read(
        &self,
        connection: &Connection,
        object_id: &ObjectId,
        mailbox: &str,
        offset: u64,
        length: u64,
        now: u64,
    ) -> Result<Response, AccessError> {
        let resource = crate::transfer::object_resource_id(object_id)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::ObjectTransfer,
            ResourceKind::Object,
            &resource,
            now,
        )?;
        let object = self.objects.get(object_id).ok_or(AccessError::Denied)?;
        if object.body.recipient.mailbox != mailbox {
            return Err(AccessError::Denied);
        }
        let sealed_len = u64::try_from(serde_json::to_vec(object)?.len())
            .map_err(|_| AccessError::Invalid("object is too large".into()))?;
        if offset
            .checked_add(length)
            .is_none_or(|end| end > sealed_len)
        {
            return Err(AccessError::Invalid("range is outside the object".into()));
        }
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        let ticket = TransferTicket::issue(
            &self.server,
            self.boot_epoch,
            grant.id()?,
            connection_subject(&self.authority, connection, now)?,
            object_id.clone(),
            mailbox.to_owned(),
            offset,
            length,
            TransferPurpose::Read,
            now,
            60,
        )?;
        Ok(Response::Ticket { ticket })
    }

    /// Returns the random generation identifying this process's transfer
    /// tickets. It changes on every construction and restore.
    #[must_use]
    pub const fn boot_epoch(&self) -> [u8; 24] {
        self.boot_epoch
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
    ) -> Result<crate::VerifiedTicket, AccessError> {
        let verified = ticket.verify(&self.server.public_key(), now)?;
        if verified.server_epoch != self.boot_epoch {
            return Err(AccessError::Expired);
        }
        if verified.purpose != TransferPurpose::Read {
            return Err(AccessError::Denied);
        }
        let resource = crate::transfer::object_resource_id(&verified.object_id)?;
        let grant = self.authority.authorize_grant(
            &verified.grant_id,
            &verified.subject,
            IntegrationCapability::ObjectTransfer,
            ResourceKind::Object,
            &resource,
            now,
        )?;
        if grant.body.subject != verified.subject {
            return Err(AccessError::Authentication);
        }
        self.ticket_replay.consume(&verified, now)?;
        Ok(verified)
    }
}

fn connection_subject(
    authority: &SessionAuthority,
    connection: &Connection,
    now: u64,
) -> Result<PublicKey, AccessError> {
    Ok(authority
        .grant_for(&connection.session_id, &connection.binding, now)?
        .body
        .subject
        .clone())
}

fn read_capability(kind: ResourceKind) -> IntegrationCapability {
    match kind {
        ResourceKind::Node | ResourceKind::Link => IntegrationCapability::NetworkObserve,
        ResourceKind::Interface => IntegrationCapability::InterfaceRead,
        ResourceKind::Radio => IntegrationCapability::RadioRead,
        ResourceKind::Peer => IntegrationCapability::PeerRead,
        ResourceKind::Path => IntegrationCapability::PathRead,
        ResourceKind::Service => IntegrationCapability::ServiceRead,
        ResourceKind::Mailbox | ResourceKind::Object => IntegrationCapability::ObjectList,
    }
}

fn write_capability(kind: ResourceKind) -> Option<IntegrationCapability> {
    Some(match kind {
        ResourceKind::Interface => IntegrationCapability::InterfaceConfigure,
        ResourceKind::Radio => IntegrationCapability::RadioConfigure,
        ResourceKind::Peer => IntegrationCapability::ContactManage,
        _ => return None,
    })
}

fn transcript(
    domain: &[u8],
    hello: &ClientHello,
    server_nonce: [u8; 24],
) -> Result<Vec<u8>, AccessError> {
    let encoded = serde_json::to_vec(&(hello, server_nonce))?;
    let mut output = Vec::with_capacity(domain.len().saturating_add(encoded.len()));
    output.extend_from_slice(domain);
    output.extend_from_slice(&encoded);
    Ok(output)
}

/// Client-side handshake input values for a real transport.
#[derive(Debug)]
pub struct Handshake {
    hello: ClientHello,
}

impl Handshake {
    /// Creates a hello for a grant and client key.
    ///
    /// # Errors
    ///
    /// Returns randomness, encoding, or version failure.
    pub fn new(grant_id: GrantId, subject: &PublicKey) -> Result<Self, AccessError> {
        Ok(Self {
            hello: ClientHello {
                version: PROTOCOL_VERSION,
                grant_id,
                subject: subject.clone(),
                client_nonce: net_crypto::random_array::<24>()?,
            },
        })
    }

    /// Returns the hello message to send.
    #[must_use]
    pub const fn hello(&self) -> &ClientHello {
        &self.hello
    }

    /// Verifies the server challenge against the pinned owner key and returns
    /// the proof to send. The caller derives the same binding privately.
    ///
    /// # Errors
    ///
    /// Returns authentication, encoding, or signing failure.
    pub fn answer(
        &self,
        pinned_owner: &PublicKey,
        challenge: &ServerChallenge,
        client: &KeyPair,
    ) -> Result<ClientProof, AccessError> {
        if challenge.server != *pinned_owner {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            pinned_owner,
            &transcript(CHALLENGE_DOMAIN, &self.hello, challenge.server_nonce)?,
            &challenge.signature,
        )?;
        Ok(ClientProof {
            signature: client.sign(&transcript(
                PROOF_DOMAIN,
                &self.hello,
                challenge.server_nonce,
            )?)?,
        })
    }

    /// Computes the private channel binding for the client after challenge
    /// verification. The binding is not sent on the wire.
    ///
    /// # Errors
    ///
    /// Returns an encoding or cryptographic failure.
    pub fn binding(&self, challenge: &ServerChallenge) -> Result<[u8; 48], AccessError> {
        let mut input = Vec::from(BINDING_DOMAIN);
        input.extend_from_slice(&transcript(
            PROOF_DOMAIN,
            &self.hello,
            challenge.server_nonce,
        )?);
        Ok(net_crypto::hash::sha384(&input)?)
    }
}

/// Writes one bounded, length-prefixed JSON control frame.
///
/// # Errors
///
/// Returns an I/O or encoding error, including oversized frames.
pub fn write_frame<T: Serialize, W: Write>(writer: &mut W, value: &T) -> Result<(), AccessError> {
    let encoded = serde_json::to_vec(value)?;
    if encoded.is_empty() || encoded.len() > MAX_CONTROL_FRAME {
        return Err(AccessError::Invalid("control frame exceeds limit".into()));
    }
    let length = u32::try_from(encoded.len())
        .map_err(|_| AccessError::Invalid("control frame exceeds limit".into()))?;
    writer
        .write_all(&length.to_be_bytes())
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    writer
        .write_all(&encoded)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    writer
        .flush()
        .map_err(|error| AccessError::Invalid(error.to_string()))
}

/// Reads one bounded, length-prefixed JSON control frame.
///
/// # Errors
///
/// Returns an I/O, encoding, length, or trailing-data error.
pub fn read_frame<T: for<'de> Deserialize<'de>, R: Read>(reader: &mut R) -> Result<T, AccessError> {
    let mut length_bytes = [0_u8; 4];
    reader
        .read_exact(&mut length_bytes)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let length = usize::try_from(u32::from_be_bytes(length_bytes))
        .map_err(|_| AccessError::Invalid("control frame length is invalid".into()))?;
    if length == 0 || length > MAX_CONTROL_FRAME {
        return Err(AccessError::Invalid("control frame exceeds limit".into()));
    }
    let mut encoded = vec![0_u8; length];
    reader
        .read_exact(&mut encoded)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    serde_json::from_slice(&encoded).map_err(AccessError::from)
}

/// Server side of an already established transport connection.
#[derive(Debug)]
pub struct ServerConnection {
    service: Arc<Mutex<AccessService>>,
    connection: Option<Connection>,
}

impl ServerConnection {
    /// Creates a connection handler around shared service state so concurrent
    /// connections, revocation, and resource changes observe one authority.
    #[must_use]
    pub fn new(service: Arc<Mutex<AccessService>>) -> Self {
        Self {
            service,
            connection: None,
        }
    }

    /// Produces the server challenge after checking the client hello
    /// version. The returned challenge is sent to the client before proof.
    ///
    /// # Errors
    ///
    /// Returns protocol version, randomness, or signing failure.
    pub fn challenge(&mut self, hello: &ClientHello) -> Result<ServerChallenge, AccessError> {
        lock_service(&self.service)?.challenge(hello, net_crypto::random_array::<24>()?)
    }

    /// Completes the handshake after the client returns its proof.
    ///
    /// # Errors
    ///
    /// Returns authentication or session failure.
    pub fn complete(
        &mut self,
        hello: &ClientHello,
        challenge: &ServerChallenge,
        proof: &ClientProof,
        now: u64,
        lifetime: u64,
    ) -> Result<Welcome, AccessError> {
        let (connection, welcome) =
            lock_service(&self.service)?.open(hello, challenge, proof, now, lifetime)?;
        self.connection = Some(connection);
        Ok(welcome)
    }

    /// Executes one request on the established session.
    ///
    /// # Errors
    ///
    /// Returns authentication, authorization, validation, or storage failure.
    pub fn request(&mut self, request: Request, now: u64) -> Result<Response, AccessError> {
        let connection = self
            .connection
            .as_mut()
            .ok_or(AccessError::Authentication)?;
        lock_service(&self.service)?.dispatch(connection, request, now)
    }

    /// Consumes a verified read ticket at the data service boundary.
    ///
    /// # Errors
    ///
    /// Returns signature, expiry, replay, or range failure.
    pub fn consume_ticket(
        &mut self,
        ticket: &TransferTicket,
        now: u64,
    ) -> Result<crate::VerifiedTicket, AccessError> {
        lock_service(&self.service)?.consume_ticket(ticket, now)
    }
}

fn lock_service(
    service: &Arc<Mutex<AccessService>>,
) -> Result<std::sync::MutexGuard<'_, AccessService>, AccessError> {
    service
        .lock()
        .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))
}
