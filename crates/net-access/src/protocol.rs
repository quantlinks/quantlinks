// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Framed, mutually authenticated control protocol shared by local and remote
//! transports. Framing is deliberately independent of sockets.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::content::{EncryptionKey, EncryptionKeyPair, ObjectId};
use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::resource::{
    ChangeOutcome, ChangeRequest, ResourceProvider, ResourceSnapshot, ResourceStore, WatchResult,
};
use crate::session::{SessionAuthority, SessionId};
use crate::stream::{
    ServiceDeliveryClass, ServiceStreamMode, ServiceTicket, StreamFrame, VerifiedServiceTicket,
};
use crate::transfer::{ObjectStore, ObjectSummary, OutboundObject, TransferTicket};

/// Public control protocol major version.
pub const PROTOCOL_VERSION: u16 = 2;
/// Streaming upload over a data channel, with resume.
pub const CAP_STREAMING_UPLOAD: &str = "streaming-upload";
/// Reliable cross-node delivery and delivery status queries.
pub const CAP_DELIVERY: &str = "delivery";
/// Capability for resolving personal identities hosted by linked nodes.
pub const CAP_IDENTITIES: &str = "identities";
/// Signed epoch notices on sessions and epoch watching. Clients opt in
/// through [`Handshake::guarded`].
pub const CAP_EPOCH: &str = "revocation-epoch";
/// Longest time a [`Request::WatchEpoch`] is held.
pub const MAX_EPOCH_WAIT_MILLIS: u64 = 20_000;
/// Every optional protocol capability this build supports.
pub const CAPABILITIES: &[&str] = &[
    CAP_DELIVERY,
    CAP_EPOCH,
    CAP_IDENTITIES,
    CAP_STREAMING_UPLOAD,
];
const MAX_OFFERED_CAPABILITIES: usize = 64;

mod epochs;
pub use epochs::EpochSignal;
mod identities;
pub use identities::{DirectoryEntry, IdentityRecord};
mod ingress;
mod persist;
pub use ingress::{DeliveryRecord, DeliveryReport, RouteLimit};
mod transfers;
pub use persist::{ChangeIntent, LegacyState, OutboxEntry, QuotaRecord};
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
    /// Owner-presence approval is required.
    ApprovalRequired,
    /// Internal cryptographic or storage failure.
    Internal,
    /// The request needs a protocol capability that was not negotiated.
    Unsupported,
}

impl From<ErrorCode> for AccessError {
    fn from(code: ErrorCode) -> Self {
        match code {
            ErrorCode::Authentication => Self::Authentication,
            ErrorCode::Expired => Self::Expired,
            ErrorCode::Revoked => Self::Revoked,
            ErrorCode::Denied => Self::Denied,
            ErrorCode::BindingMismatch => Self::BindingMismatch,
            ErrorCode::Invalid => Self::Invalid("request rejected".into()),
            ErrorCode::Conflict => Self::Conflict,
            ErrorCode::ApprovalRequired => Self::ApprovalRequired,
            ErrorCode::Internal => Self::Crypto("server failure".into()),
            ErrorCode::Unsupported => Self::Invalid("protocol capability not negotiated".into()),
        }
    }
}

impl From<&AccessError> for ErrorCode {
    fn from(error: &AccessError) -> Self {
        match error {
            AccessError::Authentication => Self::Authentication,
            AccessError::Expired => Self::Expired,
            AccessError::Revoked | AccessError::Rollback => Self::Revoked,
            AccessError::Denied => Self::Denied,
            AccessError::BindingMismatch => Self::BindingMismatch,
            AccessError::Invalid(_) => Self::Invalid,
            AccessError::Conflict => Self::Conflict,
            AccessError::ApprovalRequired => Self::ApprovalRequired,
            AccessError::Crypto(_)
            | AccessError::Encoding(_)
            | AccessError::Transport(_)
            | AccessError::Storage(_) => Self::Internal,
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
    /// Optional protocol capabilities the client offers.
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Server challenge proving control of the owner authority and supplying
/// freshness for the channel binding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerChallenge {
    /// Dedicated integration service public key presenting this challenge.
    pub server: PublicKey,
    /// Owner authority public key pinned by the client. Legacy services use
    /// the same key for both roles.
    pub owner: PublicKey,
    /// Fresh server nonce.
    pub server_nonce: [u8; 24],
    /// Offered capabilities the server accepted, in offered order.
    #[serde(default)]
    pub capabilities: Vec<String>,
    /// Service signature over the hello, owner, server key, and nonce.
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
    /// Signed revocation state when `revocation-epoch` was negotiated. A
    /// notice marked revoked refuses the handshake and carries no session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub epoch: Option<Box<crate::epoch::EpochNotice>>,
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
        #[serde(with = "crate::wire::bytes")]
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
    /// Register an interactive service endpoint.
    RegisterService {
        /// Public service identifier.
        service_id: String,
        /// Built-in service behavior.
        mode: ServiceStreamMode,
    },
    /// Open an interactive stream to a registered service.
    OpenService {
        /// Public service identifier.
        service_id: String,
    },
    /// Request an owner-signed approval for a sensitive typed change.
    RequestOperationApproval {
        /// Proposed change.
        change: ChangeRequest,
    },
    /// Read an owner-signed approval for a pending request.
    GetOperationApproval {
        /// Pending request identifier.
        id: [u8; 24],
    },
    /// Apply a typed change with an owner-signed approval.
    ApplyChangeApproved {
        /// Proposed change.
        change: ChangeRequest,
        /// Optional idempotency key.
        idempotency_key: Option<String>,
        /// Owner-signed approval bound to the exact change.
        approval: OperationApproval,
    },
    /// Publish a signed personal device directory for a mailbox. The sender
    /// signature is by the personal identity root; the daemon also requires a
    /// `DirectoryPublish` grant and rejects non-increasing versions.
    PublishDirectory {
        /// Personal identity mailbox.
        mailbox: String,
        /// Signed device directory.
        directory: crate::DeviceDirectory,
    },
    /// Resolve the latest signed device directory for a mailbox.
    ResolveDirectory {
        /// Personal identity mailbox.
        mailbox: String,
    },
    /// Read the latest owner-signed revocation epoch record.
    GetRevocationEpoch,
    /// Store an encrypted object locally and schedule idempotent delivery to
    /// a destination mesh endpoint. The node needs no content key.
    SendObject {
        /// Destination mesh endpoint text.
        destination: String,
        /// Signed sealed object.
        object: Box<crate::ObjectDocument>,
    },
    /// Request a one-use ticket to stream an encoded object over a data
    /// channel. Repeating the request for the same object resumes it.
    /// Requires the `streaming-upload` capability.
    RequestWrite {
        /// Identifier of the object about to be sent.
        object_id: ObjectId,
        /// Mailbox named inside the object.
        mailbox: String,
        /// Length of the complete encoded object.
        length: u64,
        /// Destination mesh endpoint, or none to store on this node only.
        destination: Option<String>,
    },
    /// Request a one-use ticket for a bounded object read. A zero `length`
    /// asks for the rest of the object.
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
    /// Reports progress of an object queued for another node.
    DeliveryStatus {
        /// Destination given when sending.
        destination: String,
        /// Object that was sent.
        object_id: ObjectId,
    },
    /// Wait until revocation state moves past `after`.
    WatchEpoch {
        /// Epoch the client already holds.
        after: u64,
        /// Longest wait in milliseconds, capped by [`MAX_EPOCH_WAIT_MILLIS`].
        wait_millis: u64,
    },
    /// Resolves a personal identity by key identifier across linked nodes.
    ResolveIdentity {
        /// Identifier of the identity root key.
        identity: String,
    },
    /// End this session.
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
    #[serde(rename = "secret-set")]
    WriteOnlySet {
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
    /// Owner approval is required for this change.
    ApprovalRequired {
        /// Pending approval record to show the owner.
        pending: PendingApproval,
    },
    /// Owner approval, when available.
    OperationApproval {
        /// Signed approval bound to the exact pending change.
        approval: Option<OperationApproval>,
    },
    /// Device directory accepted.
    DirectoryPublished {
        /// Published directory version.
        version: u64,
    },
    /// Latest signed device directory, if any.
    Directory {
        /// Published directory.
        directory: Option<crate::DeviceDirectory>,
    },
    /// Latest owner-signed revocation epoch record.
    RevocationEpoch {
        /// Signed record, if any revocation has been published.
        record: Option<crate::RevocationEpoch>,
    },
    /// Service endpoint registered.
    ServiceRegistered {
        /// Registered identifier.
        service_id: String,
    },
    /// Interactive service stream ticket.
    ServiceTicket {
        /// Authorized one-use ticket.
        ticket: ServiceTicket,
        /// Declared interaction class.
        delivery: ServiceDeliveryClass,
    },
    /// Stored object acknowledgement.
    ObjectStored {
        /// Relay-visible summary.
        summary: ObjectSummary,
    },
    /// One-use transfer ticket.
    Ticket {
        /// Authorized, signed ticket.
        ticket: TransferTicket,
    },
    /// Cross-node delivery progress.
    DeliveryStatus {
        /// Progress.
        status: crate::delivery::DeliveryStatus,
    },
    /// Answer to [`Request::ResolveIdentity`].
    Identity {
        /// Newest directory known and any newer advertised pointer.
        record: Box<IdentityRecord>,
    },
    /// Session closed.
    Closed,
    /// Signed revocation state. A revoked grant receives only this response.
    EpochNotice {
        /// Service-signed notice with the owner record.
        notice: Box<crate::epoch::EpochNotice>,
    },
    /// Request was refused. Messages carry a closed category only.
    Error {
        /// Stable public category.
        code: ErrorCode,
    },
}

impl Request {
    /// Optional protocol capability this request needs.
    #[must_use]
    pub const fn required_capability(&self) -> Option<&'static str> {
        match self {
            Self::RequestWrite { .. } => Some(CAP_STREAMING_UPLOAD),
            Self::DeliveryStatus { .. } => Some(CAP_DELIVERY),
            Self::ResolveIdentity { .. } => Some(CAP_IDENTITIES),
            Self::WatchEpoch { .. } => Some(CAP_EPOCH),
            _ => None,
        }
    }
}

impl Response {
    /// Whether this response grants a data channel.
    #[must_use]
    pub const fn needs_channel(&self) -> bool {
        matches!(self, Self::Ticket { .. } | Self::ServiceTicket { .. })
    }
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
    /// Highest owner-signed revocation epoch.
    #[serde(default)]
    pub revocation_epoch: u64,
    /// Public resource state and schemas.
    pub resources: Vec<crate::ResourceRecordState>,
    /// Immutable encrypted objects.
    pub objects: Vec<crate::ObjectDocument>,
    /// Objects awaiting durable mesh delivery.
    #[serde(default)]
    pub outbox: Vec<OutboundObject>,
    /// Registered interactive service endpoints.
    #[serde(default)]
    pub services: Vec<RegisteredService>,
    /// Published personal device directories keyed by mailbox.
    #[serde(default)]
    pub device_directories: Vec<PublishedDirectory>,
    /// Latest owner-signed revocation epoch record.
    #[serde(default)]
    pub revocation_record: Option<crate::RevocationEpoch>,
    /// Committed outcomes of idempotent operations, oldest first.
    #[serde(default)]
    pub operations: Vec<OperationRecord>,
}

/// Durable outcome of one idempotent operation, scoped to the calling grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationRecord {
    /// Grant that issued the operation.
    pub grant_id: GrantId,
    /// Caller-chosen idempotency key.
    pub key: String,
    /// SHA-384 digest of the exact change request.
    pub digest: Vec<u8>,
    /// Committed outcome returned on replay.
    pub outcome: ChangeOutcome,
}

/// Most idempotent outcomes retained; the oldest is evicted first.
const MAX_OPERATION_RECORDS: usize = 1024;

/// Public published personal device directory.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublishedDirectory {
    /// Personal identity mailbox.
    pub mailbox: String,
    /// Signed directory.
    pub directory: crate::DeviceDirectory,
}

/// Pending sensitive operation awaiting owner presence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingApproval {
    /// Random request identifier.
    pub id: [u8; 24],
    /// Target resource.
    pub resource: ResourceId,
    /// Revision the change was based on.
    pub expected_revision: crate::resource::ResourceRevision,
    /// The exact proposed change shown to the owner before signing.
    pub change: ChangeRequest,
    /// SHA-384 digest of the canonical change request.
    pub digest: Vec<u8>,
    /// Requesting application key.
    pub requested_by: PublicKey,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
}

/// Owner-signed approval bound to one pending operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OperationApproval {
    /// Pending request identifier.
    pub id: [u8; 24],
    /// Bound resource.
    pub resource: ResourceId,
    /// Bound revision.
    pub expected_revision: crate::resource::ResourceRevision,
    /// Bound request digest.
    pub digest: Vec<u8>,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
    /// Owner authority signature.
    pub signature: SignatureBytes,
}

impl PendingApproval {
    /// Checks that the digest and bound fields describe the displayed change.
    ///
    /// # Errors
    ///
    /// Returns authentication failure when they disagree.
    pub fn check(&self) -> Result<(), AccessError> {
        if self.change.resource != self.resource
            || self.change.expected_revision != self.expected_revision
            || change_digest(&self.change)? != self.digest
        {
            return Err(AccessError::Authentication);
        }
        Ok(())
    }
}

impl OperationApproval {
    /// Signs the exact pending operation with the owner authority key.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding failure.
    pub fn create(owner: &KeyPair, pending: &PendingApproval) -> Result<Self, AccessError> {
        pending.check()?;
        let mut approval = Self {
            id: pending.id,
            resource: pending.resource.clone(),
            expected_revision: pending.expected_revision,
            digest: pending.digest.clone(),
            expires_at: pending.expires_at,
            signature: owner.sign(b"")?,
        };
        approval.signature = owner.sign(&operation_approval_bytes(&approval)?)?;
        Ok(approval)
    }

    /// Verifies the owner signature and field integrity.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn verify(&self, owner: &PublicKey, now: u64) -> Result<(), AccessError> {
        if now >= self.expires_at {
            return Err(AccessError::Expired);
        }
        verify_signature(owner, &operation_approval_bytes(self)?, &self.signature)
    }
}

fn operation_approval_bytes(approval: &OperationApproval) -> Result<Vec<u8>, AccessError> {
    let encoded = serde_json::to_vec(&(
        approval.id,
        &approval.resource,
        approval.expected_revision,
        &approval.digest,
        approval.expires_at,
    ))?;
    let mut output = Vec::from(b"quantlinks.integration.operation-approval.v1\0");
    output.extend_from_slice(&encoded);
    Ok(output)
}

/// Durable public registration of one interactive service endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisteredService {
    /// Service identifier.
    pub service_id: String,
    /// Owning application public key.
    pub owner: PublicKey,
    /// Built-in service behavior.
    pub mode: ServiceStreamMode,
}

/// Stateful server for one authenticated control connection.
#[derive(Debug)]
pub struct Connection {
    session_id: SessionId,
    grant_id: GrantId,
    binding: [u8; 48],
    closed: bool,
    capabilities: Vec<String>,
    carrier: Option<crate::channel::Carrier>,
}

impl Connection {
    /// Whether `capability` was negotiated for this connection.
    #[must_use]
    pub fn supports(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|known| known == capability)
    }

    /// Carrier that delivered this connection, when known.
    #[must_use]
    pub const fn carrier(&self) -> Option<&crate::channel::Carrier> {
        self.carrier.as_ref()
    }
}

/// Owner-side access service composed from access state, resources, objects,
/// and signing keys. Transports own connection lifetime and serialization.
pub struct AccessService {
    authority: SessionAuthority,
    owner: PublicKey,
    server: KeyPair,
    resources: ResourceStore,
    provider: Option<Box<dyn ResourceProvider>>,
    objects: ObjectStore,
    service_keys: BTreeMap<String, EncryptionKeyPair>,
    services: BTreeMap<String, RegisteredService>,
    directories: BTreeMap<String, crate::DeviceDirectory>,
    pending_approvals: BTreeMap<[u8; 24], PendingApproval>,
    approved_operations: BTreeMap<[u8; 24], OperationApproval>,
    relay_waiting: BTreeMap<
        String,
        (
            tokio::sync::mpsc::Sender<tokio::sync::mpsc::Sender<StreamFrame>>,
            tokio::sync::mpsc::Sender<StreamFrame>,
        ),
    >,
    ticket_replay: crate::transfer::TicketReplayCache,
    boot_epoch: [u8; 24],
    state_file: Option<crate::StateFile>,
    outbox: Vec<OutboxEntry>,
    operations: Vec<OperationRecord>,
    transfers: transfers::Transfers,
    supported: Vec<String>,
    persist: Option<persist::Persist>,
    extra: persist::Extra,
    routes: ingress::Routes,
    epochs: epochs::Epochs,
    remote_directories: identities::Remote,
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
        Self::with_authority(owner, server, resources, objects)
    }

    /// Creates a service whose owner authority key is separate from the
    /// daemon-held integration service key. The daemon verifies owner-signed
    /// grants and revocations but never needs the owner private key.
    ///
    /// # Errors
    ///
    /// Returns an error when secure randomness fails.
    pub fn with_authority(
        owner: PublicKey,
        server: KeyPair,
        resources: ResourceStore,
        objects: ObjectStore,
    ) -> Result<Self, AccessError> {
        Self::with_authority_and_store(owner, server, resources, objects)
    }

    /// Creates a service with separate owner authority, service signing key,
    /// and a daemon-configured object store (for example disk-backed).
    ///
    /// # Errors
    ///
    /// Returns an error when secure randomness fails.
    pub fn with_authority_and_store(
        owner: PublicKey,
        server: KeyPair,
        resources: ResourceStore,
        objects: ObjectStore,
    ) -> Result<Self, AccessError> {
        Ok(Self {
            authority: SessionAuthority::new(owner.clone()),
            owner,
            server,
            resources,
            provider: None,
            objects,
            service_keys: BTreeMap::new(),
            services: BTreeMap::new(),
            directories: BTreeMap::new(),
            pending_approvals: BTreeMap::new(),
            approved_operations: BTreeMap::new(),
            relay_waiting: BTreeMap::new(),
            ticket_replay: crate::transfer::TicketReplayCache::default(),
            boot_epoch: net_crypto::random_array::<24>()?,
            state_file: None,
            outbox: Vec::new(),
            operations: Vec::new(),
            transfers: transfers::Transfers::default(),
            supported: supported_capabilities(),
            persist: None,
            extra: persist::Extra::default(),
            routes: ingress::Routes::default(),
            epochs: epochs::Epochs::default(),
            remote_directories: identities::Remote::default(),
        })
    }

    /// Exports durable public state for atomic storage.
    ///
    /// # Errors
    ///
    /// Returns an error if a grant identifier cannot be derived.
    pub fn snapshot(&self) -> Result<AccessSnapshot, AccessError> {
        Ok(AccessSnapshot {
            objects: self.objects.export_objects(),
            outbox: self.legacy_outbox(),
            ..self.public_snapshot()?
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
        let owner = server.public_key();
        Self::restore_with_authority(owner, server, snapshot, now)
    }

    /// Rebuilds a service with separate owner authority and service signing
    /// keys from durable state.
    ///
    /// # Errors
    ///
    /// Returns an authentication, corruption, or key mismatch error.
    pub fn restore_with_authority(
        owner: PublicKey,
        server: KeyPair,
        snapshot: AccessSnapshot,
        now: u64,
    ) -> Result<Self, AccessError> {
        if snapshot.version != 1 || snapshot.owner != owner {
            return Err(AccessError::Authentication);
        }
        let mut authority = SessionAuthority::new(owner.clone());
        authority.restore_grants(snapshot.grants, &snapshot.revoked, now)?;
        authority.restore_revocation_epoch(snapshot.revocation_epoch)?;
        authority.restore_revocation_record(snapshot.revocation_record, &owner)?;
        let mut resources = ResourceStore::default();
        resources.import_state(snapshot.resources)?;
        let mut objects = ObjectStore::default();
        objects.restore_objects(snapshot.objects, now)?;
        let outbox: Vec<OutboxEntry> = snapshot
            .outbox
            .into_iter()
            .map(|entry| OutboxEntry {
                destination: entry.destination,
                object_id: entry.object.id,
                expires_at: entry.object.body.expires_at,
            })
            .collect();
        let operations = snapshot.operations;
        if operations.len() > MAX_OPERATION_RECORDS {
            return Err(AccessError::Invalid(
                "operation record limit exceeded".into(),
            ));
        }
        if outbox.len() > 256 {
            return Err(AccessError::Invalid("outbox limit exceeded".into()));
        }
        let services = snapshot.services;
        if services.len() > 256 {
            return Err(AccessError::Invalid(
                "service registry limit exceeded".into(),
            ));
        }
        let mut service_map = BTreeMap::new();
        for service in services {
            crate::stream::validate_service_id(&service.service_id)?;
            service_map.insert(service.service_id.clone(), service);
        }
        let mut directories = BTreeMap::new();
        for published in snapshot.device_directories {
            crate::DeviceDirectory::verify(&published.directory)?;
            directories.insert(published.mailbox, published.directory);
        }
        Ok(Self {
            authority,
            owner,
            server,
            resources,
            provider: None,
            objects,
            service_keys: BTreeMap::new(),
            services: service_map,
            directories,
            pending_approvals: BTreeMap::new(),
            approved_operations: BTreeMap::new(),
            relay_waiting: BTreeMap::new(),
            ticket_replay: crate::transfer::TicketReplayCache::default(),
            boot_epoch: net_crypto::random_array::<24>()?,
            state_file: None,
            outbox,
            operations,
            transfers: transfers::Transfers::default(),
            supported: supported_capabilities(),
            persist: None,
            extra: persist::Extra::default(),
            routes: ingress::Routes::default(),
            epochs: epochs::Epochs::default(),
            remote_directories: identities::Remote::default(),
        })
    }

    /// Returns the owner public key applications pin during pairing.
    #[must_use]
    pub fn owner_key(&self) -> PublicKey {
        self.owner.clone()
    }

    /// Returns the integration service signing key applications pin alongside
    /// the owner authority key.
    #[must_use]
    pub fn server_key(&self) -> PublicKey {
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
        self.transact(|service| service.authority.register_grant(grant, now))
    }

    /// Revokes a grant and its sessions.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown grant.
    pub fn revoke_grant(&mut self, grant_id: &GrantId) -> Result<(), AccessError> {
        if self.server.public_key() == self.owner && !self.authority.is_revoked(grant_id) {
            let owner = self.server.duplicate()?;
            let now = crate::channel::unix_now();
            return self
                .publish_revocation_epoch(&owner, vec![grant_id.clone()], now)
                .map(drop);
        }
        self.change_epochs(|service| service.authority.revoke_grant(grant_id))
    }

    /// Returns the highest revocation epoch published by this service.
    #[must_use]
    pub const fn revocation_epoch(&self) -> u64 {
        self.authority.revocation_epoch()
    }

    /// Applies an owner-signed revocation epoch. Daemons that do not hold the
    /// private owner authority use this path after verifying the submission.
    ///
    /// # Errors
    ///
    /// Returns signature, stale-epoch, or unknown-grant failure.
    pub fn apply_revocation_epoch(
        &mut self,
        record: &crate::RevocationEpoch,
        now: u64,
    ) -> Result<u64, AccessError> {
        let owner = self.owner_key();
        self.change_epochs(|service| {
            service
                .authority
                .apply_revocation_epoch(record, &owner, now)
        })
    }

    /// Publishes and applies a new owner-signed revocation epoch. Available
    /// when the process holds the owner authority key (local legacy/tests).
    ///
    /// # Errors
    ///
    /// Returns signing, unknown-grant, or overflow failure.
    pub fn publish_revocation_epoch(
        &mut self,
        owner: &KeyPair,
        revoked: Vec<GrantId>,
        now: u64,
    ) -> Result<crate::RevocationEpoch, AccessError> {
        self.change_epochs(|service| {
            service
                .authority
                .publish_revocation_epoch(owner, revoked, now)
        })
    }

    /// Attaches a signed durable state file. Mutating protocol operations
    /// persist before their response is returned.
    pub fn attach_state_file(&mut self, state_file: crate::StateFile) {
        self.state_file = Some(state_file);
    }

    /// Installs a daemon-owned resource provider. The built-in store remains
    /// available to tests and as a compatibility projection, while protocol
    /// reads and mutations go through the provider.
    #[must_use]
    pub fn with_resource_provider(mut self, provider: Box<dyn ResourceProvider>) -> Self {
        self.provider = Some(provider);
        self
    }

    /// Exports committed public resource records. Used when a daemon adapter
    /// is installed after restoring a service from disk.
    #[must_use]
    pub fn resource_records(&self) -> Vec<crate::ResourceRecordState> {
        self.resources.export_state()
    }

    /// Mutable resource store used by tests and the compatibility projection.
    pub fn resources_mut(&mut self) -> &mut ResourceStore {
        &mut self.resources
    }

    /// Mutable access to the installed daemon-owned resource provider.
    #[must_use]
    pub fn provider_mut(&mut self) -> Option<&mut (dyn ResourceProvider + 'static)> {
        self.provider.as_deref_mut()
    }

    /// Mutable object store used by the daemon's delivery adapter.
    pub fn objects_mut(&mut self) -> &mut ObjectStore {
        &mut self.objects
    }

    /// Publishes a signed device directory submitted to the owner endpoint.
    /// The first binding of a mailbox to an identity needs an owner-signed
    /// [`crate::DirectoryBinding`]; later versions of the same identity do not.
    ///
    /// # Errors
    ///
    /// Returns signature, mailbox, stale-version, identity, or persistence error.
    pub fn publish_device_directory_owner(
        &mut self,
        mailbox: &str,
        directory: &crate::DeviceDirectory,
        binding: Option<&crate::DirectoryBinding>,
    ) -> Result<u64, AccessError> {
        let _mailbox_id = ResourceId::new(mailbox.to_owned())?;
        directory.verify()?;
        directory.check_fresh(crate::channel::unix_now())?;
        self.check_host(mailbox, directory)?;
        if let Some(existing) = self.directories.get(mailbox) {
            if existing.body.identity != directory.body.identity {
                return Err(AccessError::Authentication);
            }
            if directory.body.version <= existing.body.version {
                return Err(AccessError::Conflict);
            }
        } else {
            binding
                .ok_or(AccessError::Denied)?
                .verify(&self.owner, mailbox, directory)?;
        }
        self.transact(|service| {
            service
                .directories
                .insert(mailbox.to_owned(), directory.clone());
            Ok(directory.body.version)
        })
    }

    /// Installs a node-held service encryption key for a service mailbox. The
    /// private key never appears in public snapshots or transfer responses.
    ///
    /// # Errors
    ///
    /// Returns an invalid-mailbox failure.
    pub fn install_service_key(
        &mut self,
        mailbox: impl Into<String>,
        key: EncryptionKeyPair,
    ) -> Result<(), AccessError> {
        let mailbox = mailbox.into();
        if mailbox.is_empty() || mailbox.len() > 256 || mailbox.chars().any(char::is_control) {
            return Err(AccessError::Invalid("invalid service mailbox".into()));
        }
        self.transact(|service| {
            service.service_keys.insert(mailbox, key);
            Ok(())
        })
    }

    /// Lists enrolled service mailboxes and their public encryption keys.
    #[must_use]
    pub fn service_public_keys(&self) -> Vec<(String, EncryptionKey)> {
        self.service_keys
            .iter()
            .filter_map(|(mailbox, key)| {
                key.public_key()
                    .ok()
                    .map(|public| (mailbox.clone(), public))
            })
            .collect()
    }

    /// Returns the registered mode for a service identifier.
    #[must_use]
    pub fn service_mode(&self, service_id: &str) -> Option<ServiceStreamMode> {
        self.services.get(service_id).map(|service| service.mode)
    }

    /// Joins a relay service. The first caller waits for a peer; the second
    /// connects the two bounded frame queues.
    ///
    /// # Errors
    ///
    /// Returns denial for an unregistered/non-relay service or duplicate wait.
    pub(crate) fn join_relay(
        &mut self,
        service_id: &str,
        own_tx: tokio::sync::mpsc::Sender<StreamFrame>,
        own_rx: tokio::sync::mpsc::Receiver<StreamFrame>,
    ) -> Result<crate::stream::RelayJoin, AccessError> {
        if self.service_mode(service_id) != Some(ServiceStreamMode::Relay) {
            return Err(AccessError::Denied);
        }
        if let Some((pair_tx, first_tx)) = self.relay_waiting.remove(service_id)
            && pair_tx.try_send(own_tx.clone()).is_ok()
        {
            return Ok(crate::stream::RelayJoin::Paired(
                crate::stream::RelayPaired {
                    incoming: own_rx,
                    outgoing: first_tx,
                },
            ));
        }
        if self.relay_waiting.len() >= 128 {
            return Err(AccessError::Invalid("relay wait queue is full".into()));
        }
        let (pair_tx, pair_rx) = tokio::sync::mpsc::channel(1);
        self.relay_waiting
            .insert(service_id.to_owned(), (pair_tx, own_tx));
        Ok(crate::stream::RelayJoin::Waiting(
            crate::stream::RelayWaiting {
                incoming: own_rx,
                pair: pair_rx,
            },
        ))
    }

    /// Forgets a waiter that gave up, unless another participant now waits.
    pub(crate) fn cancel_relay(
        &mut self,
        service_id: &str,
        inbound: &tokio::sync::mpsc::Sender<StreamFrame>,
    ) {
        if self
            .relay_waiting
            .get(service_id)
            .is_some_and(|(_, waiting)| waiting.same_channel(inbound))
        {
            self.relay_waiting.remove(service_id);
        }
    }

    fn resource_snapshot(&self, id: &ResourceId) -> Option<ResourceSnapshot> {
        match self.provider.as_deref() {
            Some(provider) => provider.snapshot(id),
            None => self.resources.snapshot(id).cloned(),
        }
    }

    fn resource_list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot> {
        match self.provider.as_deref() {
            Some(provider) => provider.list(kind),
            None => self.resources.list(kind),
        }
    }

    fn resource_sequence(&self) -> u64 {
        match self.provider.as_deref() {
            Some(provider) => provider.sequence(),
            None => self.resources.sequence(),
        }
    }

    fn challenge(
        &self,
        hello: &ClientHello,
        server_nonce: [u8; 24],
    ) -> Result<ServerChallenge, AccessError> {
        if hello.version != PROTOCOL_VERSION {
            return Err(AccessError::Invalid("unsupported protocol version".into()));
        }
        let capabilities = negotiate(&hello.capabilities, &self.supported)?;
        let server = self.server.public_key();
        let signature = self.server.sign(&transcript_between(
            CHALLENGE_DOMAIN,
            hello,
            &self.owner,
            &server,
            (server_nonce, &capabilities),
        )?)?;
        Ok(ServerChallenge {
            server,
            owner: self.owner.clone(),
            server_nonce,
            capabilities,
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
        exporter: Option<&[u8; 48]>,
    ) -> Result<(Connection, Welcome), AccessError> {
        if challenge.server != self.server.public_key() || challenge.owner != self.owner {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            &challenge.server,
            &transcript_between(
                CHALLENGE_DOMAIN,
                hello,
                &challenge.owner,
                &challenge.server,
                (challenge.server_nonce, &challenge.capabilities),
            )?,
            &challenge.signature,
        )?;
        let proof_message = proof_transcript(hello, challenge, exporter)?;
        verify_signature(&hello.subject, &proof_message, &proof.signature)?;
        let binding = session_binding(proof_message, exporter)?;
        self.verify_grant_server(&hello.grant_id)?;
        let session =
            self.authority
                .open_session(&hello.grant_id, &hello.subject, binding, now, lifetime)?;
        let epoch = match self.welcome_epoch(&challenge.capabilities, &hello.grant_id, &binding) {
            Ok(epoch) => epoch,
            Err(error) => {
                self.authority.close_session(&session.id);
                return Err(error);
            }
        };
        Ok((
            Connection {
                session_id: session.id.clone(),
                grant_id: session.grant_id,
                binding,
                closed: false,
                capabilities: challenge.capabilities.clone(),
                carrier: None,
            },
            Welcome {
                session_id: session.id,
                epoch,
            },
        ))
    }

    fn verify_grant_server(&self, grant_id: &GrantId) -> Result<(), AccessError> {
        let (grants, _revoked) = self.authority.export_grants();
        let grant = grants
            .iter()
            .find(|grant| grant.id().ok().as_ref() == Some(grant_id))
            .ok_or(AccessError::Authentication)?;
        match &grant.body.server {
            Some(expected) if *expected != self.server.public_key() => {
                Err(AccessError::Authentication)
            }
            Some(_) => Ok(()),
            None if self.owner == self.server.public_key() => Ok(()),
            None => Err(AccessError::Authentication),
        }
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
        if connection.supports(CAP_EPOCH) && self.authority.is_revoked(&connection.grant_id) {
            connection.closed = true;
            return self.connection_notice(connection);
        }
        if let Some(required) = request.required_capability()
            && !connection.supports(required)
        {
            return Ok(Response::Error {
                code: ErrorCode::Unsupported,
            });
        }
        let change = matches!(
            request,
            Request::ApplyChange { .. } | Request::ApplyChangeApproved { .. }
        ) && self.provider.is_some();
        let persist = !change
            && matches!(
                request,
                Request::ApplyChange { .. }
                    | Request::ApplyChangeApproved { .. }
                    | Request::SetSecret { .. }
                    | Request::SendObject { .. }
                    | Request::RegisterService { .. }
                    | Request::PublishDirectory { .. }
            );
        if persist {
            return self.transact(|service| service.route(connection, request, now));
        }
        let result = self.route(connection, request, now)?;
        if change {
            self.persist_state()?;
        }
        Ok(result)
    }

    fn route(
        &mut self,
        connection: &mut Connection,
        request: Request,
        now: u64,
    ) -> Result<Response, AccessError> {
        match request {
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
            } => self.store_write_only(connection, &resource, &field, value, now),
            Request::Watch { kind, after } => self.watch(connection, kind, after, now),
            Request::ListObjects { mailbox } => self.list_objects(connection, &mailbox, now),
            Request::RequestOperationApproval { change } => {
                self.request_operation_approval(connection, &change, now)
            }
            Request::GetOperationApproval { id } => {
                self.get_operation_approval(connection, &id, now)
            }
            Request::ApplyChangeApproved {
                change,
                idempotency_key,
                approval,
            } => self.apply_change_approved(
                connection,
                &change,
                idempotency_key.as_deref(),
                &approval,
                now,
            ),
            Request::PublishDirectory { mailbox, directory } => {
                self.publish_directory(connection, &mailbox, &directory, now)
            }
            Request::ResolveDirectory { mailbox } => {
                self.resolve_directory(connection, &mailbox, now)
            }
            Request::ResolveIdentity { identity } => {
                self.resolve_identity(connection, &identity, now)
            }
            Request::GetRevocationEpoch => self.get_revocation_epoch(connection, now),
            Request::RegisterService { service_id, mode } => {
                self.register_service(connection, &service_id, mode, now)
            }
            Request::OpenService { service_id } => self.open_service(connection, &service_id, now),
            Request::SendObject {
                destination,
                object,
            } => self.send_object(connection, &destination, &object, now),
            Request::RequestWrite {
                object_id,
                mailbox,
                length,
                destination,
            } => self.request_write(connection, object_id, mailbox, length, destination, now),
            Request::RequestRead {
                object_id,
                mailbox,
                offset,
                length,
            } => self.request_read(connection, &object_id, &mailbox, offset, length, now),
            Request::DeliveryStatus {
                destination,
                object_id,
            } => self.delivery_status(connection, &destination, &object_id, now),
            Request::WatchEpoch { .. } => {
                self.authority
                    .grant_for(&connection.session_id, &connection.binding, now)?;
                self.connection_notice(connection)
            }
            Request::Close => {
                self.authority.close_session(&connection.session_id);
                connection.closed = true;
                Ok(Response::Closed)
            }
        }
    }

    fn publish_directory(
        &mut self,
        connection: &Connection,
        mailbox: &str,
        directory: &crate::DeviceDirectory,
        now: u64,
    ) -> Result<Response, AccessError> {
        let resource = ResourceId::new(mailbox)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::DirectoryPublish,
            ResourceKind::Mailbox,
            &resource,
            now,
        )?;
        directory.verify()?;
        directory.check_fresh(now)?;
        self.check_host(mailbox, directory)?;
        // Only the owner can create the first identity binding of a mailbox.
        if !self.directories.contains_key(mailbox) {
            return Err(AccessError::Denied);
        }
        if let Some(existing) = self.directories.get(mailbox) {
            if directory.body.version <= existing.body.version {
                return Err(if directory.body.version < existing.body.version {
                    AccessError::Revoked
                } else {
                    AccessError::Conflict
                });
            }
            if existing.body.identity != directory.body.identity {
                return Err(AccessError::Authentication);
            }
        }
        self.directories
            .insert(mailbox.to_owned(), directory.clone());
        Ok(Response::DirectoryPublished {
            version: directory.body.version,
        })
    }

    fn resolve_directory(
        &self,
        connection: &Connection,
        mailbox: &str,
        now: u64,
    ) -> Result<Response, AccessError> {
        let resource = ResourceId::new(mailbox)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::DirectoryResolve,
            ResourceKind::Mailbox,
            &resource,
            now,
        )?;
        Ok(Response::Directory {
            directory: self.directories.get(mailbox).cloned(),
        })
    }

    fn request_operation_approval(
        &mut self,
        connection: &Connection,
        change: &ChangeRequest,
        now: u64,
    ) -> Result<Response, AccessError> {
        self.authorize_change(connection, change, now)?;
        let digest = change_digest(change)?;
        let pending = PendingApproval {
            id: net_crypto::random_array::<24>()?,
            resource: change.resource.clone(),
            expected_revision: change.expected_revision,
            change: change.clone(),
            digest,
            requested_by: connection_subject(&self.authority, connection, now)?,
            expires_at: now.saturating_add(300),
        };
        self.pending_approvals.insert(pending.id, pending.clone());
        if self.pending_approvals.len() > 256 {
            let oldest = self.pending_approvals.keys().next().copied();
            if let Some(id) = oldest {
                self.pending_approvals.remove(&id);
            }
        }
        Ok(Response::ApprovalRequired { pending })
    }

    fn get_operation_approval(
        &self,
        connection: &Connection,
        id: &[u8; 24],
        now: u64,
    ) -> Result<Response, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        let pending = self.pending_approvals.get(id);
        if let Some(pending) = pending
            && pending.requested_by != grant.body.subject
        {
            return Err(AccessError::Denied);
        }
        Ok(Response::OperationApproval {
            approval: self.approved_operations.get(id).cloned(),
        })
    }

    fn apply_change_approved(
        &mut self,
        connection: &Connection,
        change: &ChangeRequest,
        idempotency_key: Option<&str>,
        approval: &OperationApproval,
        now: u64,
    ) -> Result<Response, AccessError> {
        self.authorize_change(connection, change, now)?;
        approval.verify(&self.owner, now)?;
        let digest = change_digest(change)?;
        if approval.resource != change.resource
            || approval.expected_revision != change.expected_revision
            || approval.digest != digest
        {
            return Err(AccessError::Authentication);
        }
        let pending = self
            .pending_approvals
            .get(&approval.id)
            .cloned()
            .ok_or(AccessError::Denied)?;
        let subject = connection_subject(&self.authority, connection, now)?;
        if pending.requested_by != subject {
            return Err(AccessError::Denied);
        }
        let stored = self
            .approved_operations
            .remove(&approval.id)
            .ok_or(AccessError::ApprovalRequired)?;
        if stored.signature.as_bytes() != approval.signature.as_bytes() {
            return Err(AccessError::Authentication);
        }
        self.pending_approvals.remove(&approval.id);
        let outcome = self.apply_once(connection, change, idempotency_key, now)?;
        Ok(Response::Change { outcome })
    }

    fn authorize_change(
        &self,
        connection: &Connection,
        change: &ChangeRequest,
        now: u64,
    ) -> Result<(), AccessError> {
        let snapshot = self
            .resource_snapshot(&change.resource)
            .ok_or(AccessError::Denied)?;
        let capability = write_capability(snapshot.kind).ok_or(AccessError::Denied)?;
        self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            capability,
            snapshot.kind,
            &change.resource,
            now,
        )?;
        Ok(())
    }

    /// Lists pending owner-presence operations for the owner CLI/UI.
    #[must_use]
    pub fn pending_approvals(&self, now: u64) -> Vec<PendingApproval> {
        self.pending_approvals
            .values()
            .filter(|pending| now < pending.expires_at)
            .cloned()
            .collect()
    }

    /// Installs an owner-signed approval bound to a pending operation.
    ///
    /// # Errors
    ///
    /// Returns signature, missing request, field mismatch, or expiry failure.
    pub fn install_operation_approval(
        &mut self,
        approval: OperationApproval,
        now: u64,
    ) -> Result<(), AccessError> {
        approval.verify(&self.owner, now)?;
        let pending = self
            .pending_approvals
            .get(&approval.id)
            .ok_or(AccessError::Denied)?;
        if pending.resource != approval.resource
            || pending.expected_revision != approval.expected_revision
            || pending.digest != approval.digest
        {
            return Err(AccessError::Authentication);
        }
        self.approved_operations.insert(approval.id, approval);
        Ok(())
    }

    fn register_service(
        &mut self,
        connection: &Connection,
        service_id: &str,
        mode: ServiceStreamMode,
        now: u64,
    ) -> Result<Response, AccessError> {
        let resource = crate::stream::service_resource_id(service_id)?;
        let grant = self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::ServiceRegister,
            ResourceKind::Service,
            &resource,
            now,
        )?;
        let owner = grant.body.subject.clone();
        if let Some(existing) = self.services.get(service_id) {
            if existing.owner != owner || existing.mode != mode {
                return Err(AccessError::Conflict);
            }
        } else {
            if self.services.len() >= 256 {
                return Err(AccessError::Invalid(
                    "service registry limit reached".into(),
                ));
            }
            self.services.insert(
                service_id.to_owned(),
                RegisteredService {
                    service_id: service_id.to_owned(),
                    owner,
                    mode,
                },
            );
        }
        Ok(Response::ServiceRegistered {
            service_id: service_id.to_owned(),
        })
    }

    fn open_service(
        &mut self,
        connection: &Connection,
        service_id: &str,
        now: u64,
    ) -> Result<Response, AccessError> {
        let resource = crate::stream::service_resource_id(service_id)?;
        let grant = self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            IntegrationCapability::ServiceRead,
            ResourceKind::Service,
            &resource,
            now,
        )?;
        if !self.services.contains_key(service_id) {
            return Err(AccessError::Denied);
        }
        let subject = grant.body.subject.clone();
        let ticket = ServiceTicket::issue(
            &self.server,
            self.boot_epoch,
            grant.id()?,
            subject,
            service_id.to_owned(),
            ServiceDeliveryClass::Interactive,
            now,
            60,
        )?;
        Ok(Response::ServiceTicket {
            ticket,
            delivery: ServiceDeliveryClass::Interactive,
        })
    }

    /// Verifies and consumes an interactive service ticket, rejecting replay,
    /// restart epochs, expiry, wrong subject, or revoked grants.
    ///
    /// # Errors
    ///
    /// Returns signature, expiry, replay, revocation, or service failure.
    pub fn consume_stream_ticket(
        &mut self,
        ticket: &ServiceTicket,
        now: u64,
    ) -> Result<VerifiedServiceTicket, AccessError> {
        let verified = ticket.verify(&self.server.public_key(), now)?;
        if verified.server_epoch != self.boot_epoch {
            return Err(AccessError::Expired);
        }
        let resource = crate::stream::service_resource_id(&verified.service_id)?;
        self.authority.authorize_grant(
            &verified.grant_id,
            &verified.subject,
            IntegrationCapability::ServiceRead,
            ResourceKind::Service,
            &resource,
            now,
        )?;
        if !self.services.contains_key(&verified.service_id) {
            return Err(AccessError::Denied);
        }
        self.ticket_replay
            .consume_id(verified.ticket_id, verified.expires_at, now)?;
        Ok(verified)
    }

    /// Revalidates a live stream ticket before each bounded frame so revocation
    /// stops subsequent frames without retracting bytes already delivered.
    ///
    /// # Errors
    ///
    /// Returns revocation, expiry, or denial once the grant is no longer live.
    pub fn authorize_stream(
        &self,
        verified: &VerifiedServiceTicket,
        now: u64,
    ) -> Result<(), AccessError> {
        let resource = crate::stream::service_resource_id(&verified.service_id)?;
        self.authority.authorize_grant(
            &verified.grant_id,
            &verified.subject,
            IntegrationCapability::ServiceRead,
            ResourceKind::Service,
            &resource,
            now,
        )?;
        if !self.services.contains_key(&verified.service_id) {
            return Err(AccessError::Denied);
        }
        Ok(())
    }

    /// Echoes one validated interactive frame. Tests and transports use the
    /// same check; the node never interprets the opaque payload.
    ///
    /// # Errors
    ///
    /// Returns frame bound or authorization failure.
    pub fn echo_stream_frame(
        &self,
        verified: &VerifiedServiceTicket,
        frame: StreamFrame,
        now: u64,
    ) -> Result<StreamFrame, AccessError> {
        self.authorize_stream(verified, now)?;
        frame.validate()?;
        Ok(frame)
    }

    /// Reads every pending outbound object.
    #[must_use]
    pub fn outbound_objects(&self) -> Vec<OutboundObject> {
        self.legacy_outbox()
    }

    /// Accepts a verified encrypted object and stores it durably in its
    /// mailbox without requiring any decryption key.
    pub fn receive_object(
        &mut self,
        object: crate::ObjectDocument,
        now: u64,
    ) -> Result<ObjectSummary, AccessError> {
        self.transact(|service| service.objects.put(object, now))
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
        let mut resources: Vec<ResourceSnapshot> = self
            .resource_list(kind)
            .into_iter()
            .filter(|resource| grant.allows(capability, kind, &resource.id))
            .collect();
        if kind == ResourceKind::Service {
            for service in self.services.values() {
                if let Ok(id) = crate::stream::service_resource_id(&service.service_id)
                    && grant.allows(capability, kind, &id)
                {
                    resources.push(ResourceSnapshot {
                        id,
                        kind,
                        revision: crate::ResourceRevision::default(),
                        desired: BTreeMap::from([
                            ("service_id".into(), serde_json::json!(service.service_id)),
                            ("mode".into(), serde_json::json!(service.mode)),
                        ]),
                        observed: BTreeMap::from([(
                            "owner".into(),
                            serde_json::json!(service.owner),
                        )]),
                    });
                }
            }
        } else if kind == ResourceKind::Mailbox {
            for mailbox in self.service_keys.keys() {
                if let Ok(id) = ResourceId::new(mailbox.clone())
                    && grant.allows(capability, kind, &id)
                {
                    resources.push(ResourceSnapshot {
                        id,
                        kind,
                        revision: crate::ResourceRevision::default(),
                        desired: BTreeMap::new(),
                        observed: BTreeMap::from([(
                            "protection".into(),
                            serde_json::json!("service-terminated"),
                        )]),
                    });
                }
            }
        }
        Ok(Response::Resources {
            resources,
            sequence: self.resource_sequence(),
        })
    }

    fn get_resource(
        &self,
        connection: &Connection,
        id: &ResourceId,
        now: u64,
    ) -> Result<Response, AccessError> {
        let maybe_snapshot = self.resource_snapshot(id);
        let kind = maybe_snapshot.as_ref().map(|resource| resource.kind);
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
            snapshot: Some(visible_snapshot),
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
            .resource_snapshot(&change.resource)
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
        if requires_owner_approval(kind, change) {
            return Err(AccessError::ApprovalRequired);
        }
        let outcome = self.apply_once(connection, change, idempotency_key, now)?;
        Ok(Response::Change { outcome })
    }

    /// Applies a change at most once per grant and idempotency key. The
    /// outcome is recorded in the same signed snapshot as the new revision.
    fn apply_once(
        &mut self,
        connection: &Connection,
        change: &ChangeRequest,
        idempotency_key: Option<&str>,
        now: u64,
    ) -> Result<ChangeOutcome, AccessError> {
        let scope = if let Some(key) = idempotency_key {
            if key.is_empty() || key.len() > 128 {
                return Err(AccessError::Invalid(
                    "idempotency key must be 1..=128 characters".into(),
                ));
            }
            let grant_id = self
                .authority
                .grant_for(&connection.session_id, &connection.binding, now)?
                .id()?;
            let digest = change_digest(change)?;
            if let Some(record) = self
                .operations
                .iter()
                .find(|record| record.grant_id == grant_id && record.key == key)
            {
                if record.digest != digest {
                    return Err(AccessError::Invalid(
                        "idempotency key was used for another change".into(),
                    ));
                }
                return Ok(ChangeOutcome {
                    replayed: true,
                    ..record.outcome.clone()
                });
            }
            Some((grant_id, key.to_owned(), digest))
        } else {
            None
        };
        self.apply_with_intent(connection, change, scope)
    }

    fn store_write_only(
        &mut self,
        connection: &Connection,
        resource: &ResourceId,
        field: &str,
        value: Vec<u8>,
        now: u64,
    ) -> Result<Response, AccessError> {
        let kind = self
            .resource_snapshot(resource)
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
        let length = match self.provider.as_mut() {
            Some(provider) => provider.store_write_only(resource, field, value)?,
            None => self.resources.store_write_only(resource, field, value)?,
        };
        Ok(Response::WriteOnlySet { length })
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
        let result = match self.provider.as_ref() {
            Some(provider) => provider.filtered_changes(after, &|event_kind, id| {
                event_kind == kind && grant.allows(capability, event_kind, id)
            }),
            None => self.resources.changes_since(after, |event_kind, id| {
                event_kind == kind && grant.allows(capability, event_kind, id)
            }),
        };
        Ok(Response::Watch { result })
    }

    fn get_revocation_epoch(
        &self,
        connection: &Connection,
        now: u64,
    ) -> Result<Response, AccessError> {
        self.authority
            .grant_for(&connection.session_id, &connection.binding, now)?;
        Ok(Response::RevocationEpoch {
            record: self.authority.revocation_record().cloned(),
        })
    }

    fn list_objects(
        &mut self,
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
        let objects = self
            .objects
            .list(mailbox)
            .into_iter()
            .filter(|summary| now < summary.expires_at)
            .map(|mut summary| {
                if summary.recipient.mode == crate::ContentMode::ServiceTerminated
                    && let Ok(source) = self.source_for(&summary.id, now)
                {
                    summary.sealed_size = source.len();
                }
                summary
            })
            .collect();
        Ok(Response::Objects { objects })
    }

    /// Removes expired, unpinned objects from the object store.
    pub fn collect_objects(&mut self, now: u64) -> Vec<ObjectId> {
        self.collect_garbage(now).unwrap_or_default()
    }

    /// Returns the random generation identifying this process's transfer
    /// tickets. It changes on every construction and restore.
    #[must_use]
    pub const fn boot_epoch(&self) -> [u8; 24] {
        self.boot_epoch
    }
}

impl core::fmt::Debug for AccessService {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("AccessService")
            .field("owner", &self.owner)
            .field("has_provider", &self.provider.is_some())
            .finish_non_exhaustive()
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

fn requires_owner_approval(kind: ResourceKind, change: &ChangeRequest) -> bool {
    let sensitive_fields: &[&str] = match kind {
        ResourceKind::Peer => &["verified", "blocked"],
        ResourceKind::Radio => &["region_preset", "frequency_hz", "bandwidth_khz"],
        _ => &[],
    };
    change
        .set
        .keys()
        .any(|field| sensitive_fields.contains(&field.as_str()))
}

fn change_digest(change: &ChangeRequest) -> Result<Vec<u8>, AccessError> {
    let encoded = serde_json::to_vec(change)?;
    Ok(net_crypto::hash::sha384(&encoded)?.to_vec())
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

/// Selects the offered capabilities the server supports, in offered order.
pub(crate) fn negotiate(
    offered: &[String],
    supported: &[String],
) -> Result<Vec<String>, AccessError> {
    if offered.len() > MAX_OFFERED_CAPABILITIES || offered.iter().any(|name| name.len() > 64) {
        return Err(AccessError::Invalid("too many capabilities offered".into()));
    }
    let mut agreed: Vec<String> = Vec::new();
    for name in offered {
        if supported.contains(name) && !agreed.contains(name) {
            agreed.push(name.clone());
        }
    }
    Ok(agreed)
}

fn supported_capabilities() -> Vec<String> {
    CAPABILITIES.iter().map(|name| (*name).to_owned()).collect()
}

fn proof_transcript(
    hello: &ClientHello,
    challenge: &ServerChallenge,
    exporter: Option<&[u8; 48]>,
) -> Result<Vec<u8>, AccessError> {
    let mut message = crate::wire::domain_bytes(
        PROOF_DOMAIN,
        &(hello, challenge.server_nonce, &challenge.capabilities),
    )?;
    if let Some(exporter) = exporter {
        message.extend_from_slice(b"\0exporter\0");
        message.extend_from_slice(exporter);
    }
    Ok(message)
}

fn session_binding(proof: Vec<u8>, exporter: Option<&[u8; 48]>) -> Result<[u8; 48], AccessError> {
    let mut input = Vec::from(BINDING_DOMAIN);
    input.extend_from_slice(&proof);
    if let Some(exporter) = exporter {
        input.extend_from_slice(b"\0exporter\0");
        input.extend_from_slice(exporter);
    }
    Ok(net_crypto::hash::sha384(&input)?)
}

fn transcript_between(
    domain: &[u8],
    hello: &ClientHello,
    owner: &PublicKey,
    server: &PublicKey,
    negotiated: ([u8; 24], &[String]),
) -> Result<Vec<u8>, AccessError> {
    crate::wire::domain_bytes(domain, &(hello, owner, server, negotiated))
}

/// Client-side handshake input values for a real transport.
#[derive(Debug)]
pub struct Handshake {
    hello: ClientHello,
    guard: Option<crate::epoch::Guard>,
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
                capabilities: supported_capabilities()
                    .into_iter()
                    .filter(|name| name != CAP_EPOCH)
                    .collect(),
            },
            guard: None,
        })
    }

    /// Requires signed epoch notices and enforces them with `guard`.
    #[must_use]
    pub fn guarded(mut self, guard: crate::epoch::Guard) -> Self {
        if !self.hello.capabilities.iter().any(|name| name == CAP_EPOCH) {
            self.hello.capabilities.push(CAP_EPOCH.to_owned());
        }
        self.guard = Some(guard);
        self
    }

    pub(crate) fn guard(&self) -> Option<crate::epoch::Guard> {
        self.guard.clone()
    }

    pub(crate) fn binding_for(
        &self,
        challenge: &ServerChallenge,
        exporter: Option<&[u8; 48]>,
    ) -> Result<[u8; 48], AccessError> {
        session_binding(
            proof_transcript(&self.hello, challenge, exporter)?,
            exporter,
        )
    }

    /// Replaces the offered protocol capabilities.
    #[must_use]
    pub fn offering(mut self, capabilities: &[&str]) -> Self {
        self.hello.capabilities = capabilities.iter().map(|name| (*name).to_owned()).collect();
        self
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
        self.answer_for_service(pinned_owner, pinned_owner, challenge, client)
    }

    /// Verifies a challenge from a dedicated service key bound into an
    /// owner-signed grant and returns the client proof.
    ///
    /// # Errors
    ///
    /// Returns authentication, encoding, or signing failure.
    pub fn answer_for_service(
        &self,
        pinned_owner: &PublicKey,
        pinned_server: &PublicKey,
        challenge: &ServerChallenge,
        client: &KeyPair,
    ) -> Result<ClientProof, AccessError> {
        self.answer_for_service_with_exporter(pinned_owner, pinned_server, challenge, client, None)
    }

    /// Verifies a dedicated service challenge and binds the proof to a remote
    /// transport exporter when supplied.
    ///
    /// # Errors
    ///
    /// Returns authentication, encoding, or signing failure.
    pub fn answer_for_service_with_exporter(
        &self,
        pinned_owner: &PublicKey,
        pinned_server: &PublicKey,
        challenge: &ServerChallenge,
        client: &KeyPair,
        exporter: Option<&[u8; 48]>,
    ) -> Result<ClientProof, AccessError> {
        if challenge.owner != *pinned_owner || challenge.server != *pinned_server {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            &challenge.server,
            &transcript_between(
                CHALLENGE_DOMAIN,
                &self.hello,
                &challenge.owner,
                &challenge.server,
                (challenge.server_nonce, &challenge.capabilities),
            )?,
            &challenge.signature,
        )?;
        Ok(ClientProof {
            signature: client.sign(&proof_transcript(&self.hello, challenge, exporter)?)?,
        })
    }

    /// Computes the session channel binding for a remote exporter.
    ///
    /// # Errors
    ///
    /// Returns an encoding or cryptographic failure.
    pub fn binding_with_exporter(
        &self,
        challenge: &ServerChallenge,
        exporter: &[u8; 48],
    ) -> Result<[u8; 48], AccessError> {
        session_binding(
            proof_transcript(&self.hello, challenge, Some(exporter))?,
            Some(exporter),
        )
    }

    /// Computes the private channel binding for the client after challenge
    /// verification. The binding is not sent on the wire.
    ///
    /// # Errors
    ///
    /// Returns an encoding or cryptographic failure.
    pub fn binding(&self, challenge: &ServerChallenge) -> Result<[u8; 48], AccessError> {
        session_binding(proof_transcript(&self.hello, challenge, None)?, None)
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
    writer.write_all(&length.to_be_bytes())?;
    writer.write_all(&encoded)?;
    Ok(writer.flush()?)
}

/// Reads one bounded, length-prefixed JSON control frame.
///
/// # Errors
///
/// Returns an I/O, encoding, length, or trailing-data error.
pub fn read_frame<T: for<'de> Deserialize<'de>, R: Read>(reader: &mut R) -> Result<T, AccessError> {
    let mut length_bytes = [0_u8; 4];
    reader.read_exact(&mut length_bytes)?;
    let length = usize::try_from(u32::from_be_bytes(length_bytes))
        .map_err(|_| AccessError::Invalid("control frame length is invalid".into()))?;
    if length == 0 || length > MAX_CONTROL_FRAME {
        return Err(AccessError::Invalid("control frame exceeds limit".into()));
    }
    let mut encoded = vec![0_u8; length];
    reader.read_exact(&mut encoded)?;
    serde_json::from_slice(&encoded).map_err(AccessError::from)
}

/// Server side of an already established transport connection.
#[derive(Debug)]
pub struct ServerConnection {
    pub(crate) service: Arc<Mutex<AccessService>>,
    connection: Option<Connection>,
    carrier: Option<crate::channel::Carrier>,
}

impl Drop for ServerConnection {
    fn drop(&mut self) {
        if let Some(connection) = self.connection.take()
            && !connection.closed
            && let Ok(mut service) = self.service.lock()
        {
            service.authority.close_session(&connection.session_id);
        }
    }
}

impl ServerConnection {
    /// Creates a connection handler around shared service state so concurrent
    /// connections, revocation, and resource changes observe one authority.
    #[must_use]
    pub fn new(service: Arc<Mutex<AccessService>>) -> Self {
        Self {
            service,
            connection: None,
            carrier: None,
        }
    }

    pub(crate) fn set_carrier(&mut self, carrier: crate::channel::Carrier) {
        self.carrier = Some(carrier);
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
        let (mut connection, welcome) =
            lock_service(&self.service)?.open(hello, challenge, proof, now, lifetime, None)?;
        connection.carrier.clone_from(&self.carrier);
        self.connection = Some(connection);
        Ok(welcome)
    }

    /// Completes a handshake bound to an authenticated remote transport
    /// exporter. Replaying the client proof on another connection fails.
    ///
    /// # Errors
    ///
    /// Returns authentication or session failure.
    pub fn complete_with_exporter(
        &mut self,
        hello: &ClientHello,
        challenge: &ServerChallenge,
        proof: &ClientProof,
        now: u64,
        lifetime: u64,
        exporter: &[u8; 48],
    ) -> Result<Welcome, AccessError> {
        let (mut connection, welcome) = lock_service(&self.service)?.open(
            hello,
            challenge,
            proof,
            now,
            lifetime,
            Some(exporter),
        )?;
        connection.carrier.clone_from(&self.carrier);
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
