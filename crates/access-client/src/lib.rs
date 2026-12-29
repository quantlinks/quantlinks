// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Public client SDK for mesh-client and other third-party applications.
//! It contains no daemon, resource, networking, or owner code.

#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::missing_const_for_fn,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::option_if_let_else,
    clippy::must_use_candidate,
    clippy::used_underscore_binding,
    clippy::needless_pass_by_value,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::large_enum_variant,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::too_long_first_doc_paragraph,
    clippy::doc_markdown,
    clippy::too_many_arguments,
    clippy::needless_pass_by_ref_mut,
    clippy::significant_drop_tightening,
    clippy::redundant_closure_for_method_calls,
    clippy::type_complexity,
    clippy::items_after_statements,
    clippy::manual_let_else,
    variant_size_differences,
    reason = "client/CLI facade mirrors protocol fields and groups by API surface; parsing bounds are checked explicitly; safety lints remain enabled"
)]

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};

use net_access::channel::{Channel, ControlSession};
use net_access::local::LocalControlClient;
use net_access::remote::{RemoteControlClient, RemotePairingClient};
use net_access::{
    AccessError, ChangeOutcome, ChangeRequest, ContentMode, DeviceDirectory, EncryptionKeyPair,
    Grant, Handshake, KeyPair, ObjectDocument, ObjectId, ObjectMetadata, OpenedObject,
    PairingClientRequest, PairingClientResponse, PairingInvitation, PairingRequest, PendingPairing,
    PublicKey, Recipient, Request, ResourceId, ResourceKind, ResourceRevision, ResourceSnapshot,
    Response, RevocationEpoch, ServiceObjectDelivery, TransferTicket,
};
use net_local_ipc::{LocalConnection, LocalEndpoint};
use serde_json::Value;

mod objects;
pub use objects::{CANCELLED, DownloadProgress, ObjectReader};

/// Public client connection to a quantlinks integration service.
///
/// Local and remote variants expose the same typed operations.
#[derive(Debug)]
pub enum AccessClient {
    /// Local user-scoped control channel with private data handoff.
    Local(LocalAccessClient),
    /// Remote mutually authenticated QUIC control and data carrier.
    Remote(RemoteAccessClient),
}

/// Identity and pending data channel shared by both carriers.
struct Link {
    application: KeyPair,
    server: PublicKey,
    /// Local data channel received with the latest ticket response.
    pending: Option<([u8; 24], Channel)>,
}

impl Link {
    fn new(grant: &Grant, application: KeyPair) -> Self {
        Self {
            server: grant
                .body
                .server
                .clone()
                .unwrap_or_else(|| grant.body.issuer.clone()),
            application,
            pending: None,
        }
    }
}

impl AccessClient {
    /// Sends one authenticated protocol request.
    pub fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        match self {
            Self::Local(client) => client.request(request),
            Self::Remote(client) => client.request(request),
        }
    }

    fn call(&mut self, request: Request) -> Result<Response, AccessError> {
        expect_ok(self.request(request)?)
    }

    fn session(&self) -> &ControlSession {
        match self {
            Self::Local(client) => client.inner.session(),
            Self::Remote(client) => client.inner.session(),
        }
    }

    fn link(&self) -> &Link {
        match self {
            Self::Local(client) => &client.link,
            Self::Remote(client) => &client.link,
        }
    }

    /// Optional protocol capabilities agreed with the server.
    #[must_use]
    pub fn capabilities(&self) -> &[String] {
        self.session().capabilities()
    }

    /// Pinned service key that signs tickets and service deliveries.
    #[must_use]
    pub fn server_key(&self) -> &PublicKey {
        &self.link().server
    }

    fn channel(&mut self, ticket_id: [u8; 24]) -> Result<Channel, AccessError> {
        match self {
            Self::Local(client) => client.take_channel(ticket_id),
            Self::Remote(client) => client.inner.dialer().data(),
        }
    }

    /// Lists authorized resources of one kind.
    pub fn list_resources(
        &mut self,
        kind: ResourceKind,
    ) -> Result<Vec<ResourceSnapshot>, AccessError> {
        match self.request(Request::ListResources { kind })? {
            Response::Resources { resources, .. } => Ok(resources),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Reads one authorized resource.
    pub fn get_resource(
        &mut self,
        id: ResourceId,
    ) -> Result<Option<ResourceSnapshot>, AccessError> {
        match self.request(Request::GetResource { id })? {
            Response::Resource { snapshot } => Ok(snapshot),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Applies a typed revisioned change and returns the committed outcome.
    pub fn apply_change(
        &mut self,
        resource: ResourceId,
        expected_revision: ResourceRevision,
        set: BTreeMap<String, Value>,
        idempotency_key: Option<String>,
    ) -> Result<ChangeOutcome, AccessError> {
        match self.request(Request::ApplyChange {
            change: ChangeRequest {
                resource,
                expected_revision,
                set,
            },
            idempotency_key,
        })? {
            Response::Change { outcome } => Ok(outcome),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Reads the latest owner-signed revocation epoch record.
    pub fn revocation_epoch(&mut self) -> Result<Option<RevocationEpoch>, AccessError> {
        match self.request(Request::GetRevocationEpoch)? {
            Response::RevocationEpoch { record } => Ok(record),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Publishes a signed personal device directory.
    pub fn publish_directory(
        &mut self,
        mailbox: &str,
        directory: &DeviceDirectory,
    ) -> Result<u64, AccessError> {
        match self.request(Request::PublishDirectory {
            mailbox: mailbox.to_owned(),
            directory: directory.clone(),
        })? {
            Response::DirectoryPublished { version } => Ok(version),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Resolves the latest signed personal device directory.
    pub fn resolve_directory(
        &mut self,
        mailbox: &str,
    ) -> Result<Option<DeviceDirectory>, AccessError> {
        match self.request(Request::ResolveDirectory {
            mailbox: mailbox.to_owned(),
        })? {
            Response::Directory { directory } => Ok(directory),
            Response::Error { code } => Err(error_for_code(code)),
            _ => Err(AccessError::Invalid("unexpected response".into())),
        }
    }

    /// Opens a registered interactive service over a separately authenticated
    /// data channel. The returned stream carries opaque bounded frames.
    pub fn open_service(&mut self, service_id: &str) -> Result<ServiceStream, AccessError> {
        let Response::ServiceTicket { ticket, .. } = self.call(Request::OpenService {
            service_id: service_id.to_owned(),
        })?
        else {
            return Err(unexpected());
        };
        ServiceStream::open(
            self.channel(ticket.ticket_id)?,
            &ticket,
            &self.link().application,
        )
    }

    fn ticket(&mut self, request: Request) -> Result<(TransferTicket, Channel), AccessError> {
        let Response::Ticket { ticket } = self.call(request)? else {
            return Err(unexpected());
        };
        let channel = self.channel(ticket.ticket_id)?;
        Ok((ticket, channel))
    }

    /// Requests and downloads exactly one authorized byte range of an object's
    /// encoding. Use [`AccessClient::open_object`] for verified reads.
    pub fn download_range(
        &mut self,
        object_id: &ObjectId,
        mailbox: &str,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, AccessError> {
        self.fetch(object_id, mailbox, offset, length, |_| Ok(()))
    }

    fn fetch(
        &mut self,
        object_id: &ObjectId,
        mailbox: &str,
        offset: u64,
        length: u64,
        progress: impl FnMut(&[u8]) -> Result<(), AccessError>,
    ) -> Result<Vec<u8>, AccessError> {
        let (ticket, channel) = self.ticket(Request::RequestRead {
            object_id: object_id.clone(),
            mailbox: mailbox.to_owned(),
            offset,
            length,
        })?;
        if ticket.object_id != *object_id
            || ticket.offset != offset
            || (length != 0 && ticket.length != length)
        {
            return Err(AccessError::Authentication);
        }
        net_access::channel::read_transfer(channel, &ticket, &self.link().application, progress)
    }

    /// Downloads the bytes named by the most recently issued ticket.
    pub fn download_ticket(&mut self, ticket: &TransferTicket) -> Result<Vec<u8>, AccessError> {
        match self {
            Self::Local(client) => client.download_ticket(ticket),
            Self::Remote(client) => client.download_ticket(ticket),
        }
    }
}

fn error_for_code(code: net_access::ErrorCode) -> AccessError {
    code.into()
}

fn unexpected() -> AccessError {
    AccessError::Invalid("unexpected response".into())
}

fn expect_ok(response: Response) -> Result<Response, AccessError> {
    match response {
        Response::Error { code } => Err(code.into()),
        other => Ok(other),
    }
}

/// Authenticated interactive service stream over the active carrier.
pub type ServiceStream = net_access::ServiceChannel;

/// Local control connection over a user-only socket or pipe.
pub struct LocalAccessClient {
    inner: LocalControlClient,
    link: Link,
}

impl core::fmt::Debug for LocalAccessClient {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_tuple("LocalAccessClient")
            .field(&self.inner)
            .finish()
    }
}

impl LocalAccessClient {
    /// Connects and completes the grant/proof handshake against a local
    /// control endpoint.
    pub fn connect(
        control_path: &Path,
        grant: &Grant,
        application: KeyPair,
    ) -> Result<Self, AccessError> {
        let handshake = Handshake::new(grant.id()?, &application.public_key())?;
        Ok(Self {
            inner: LocalControlClient::connect(control_path, grant, &application, &handshake)?,
            link: Link::new(grant, application),
        })
    }

    /// Sends one request on the established local session.
    pub fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        let (response, channel) = self.inner.call(&request)?;
        self.link.pending = match (&response, channel) {
            (Response::Ticket { ticket }, Some(channel)) => Some((ticket.ticket_id, channel)),
            (Response::ServiceTicket { ticket, .. }, Some(channel)) => {
                Some((ticket.ticket_id, channel))
            }
            _ => None,
        };
        Ok(response)
    }

    fn take_channel(&mut self, ticket_id: [u8; 24]) -> Result<Channel, AccessError> {
        match self.link.pending.take() {
            Some((id, channel)) if id == ticket_id => Ok(channel),
            _ => Err(AccessError::Invalid(
                "no data channel for this ticket".into(),
            )),
        }
    }

    /// Downloads the authorized range over the handed-off channel.
    pub fn download_ticket(&mut self, ticket: &TransferTicket) -> Result<Vec<u8>, AccessError> {
        let channel = self.take_channel(ticket.ticket_id)?;
        net_access::channel::read_transfer(channel, ticket, &self.link.application, |_| Ok(()))
    }
}

/// Remote control client with separate QUIC data ranges.
pub struct RemoteAccessClient {
    inner: RemoteControlClient,
    link: Link,
}

impl core::fmt::Debug for RemoteAccessClient {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_tuple("RemoteAccessClient")
            .field(&self.inner)
            .finish()
    }
}

impl RemoteAccessClient {
    /// Connects using a pinned certificate and owner-signed grant.
    pub fn connect(
        address: std::net::SocketAddr,
        server_name: &str,
        certificate_der: &[u8],
        grant: &Grant,
        application: KeyPair,
    ) -> Result<Self, AccessError> {
        Ok(Self {
            inner: RemoteControlClient::connect(
                address,
                server_name,
                certificate_der,
                grant,
                &application,
            )?,
            link: Link::new(grant, application),
        })
    }

    /// Sends one remote control request.
    pub fn request(&mut self, request: Request) -> Result<Response, AccessError> {
        self.inner.request(request)
    }

    /// Opens a separate authenticated data connection for a ticket.
    pub fn download_ticket(&mut self, ticket: &TransferTicket) -> Result<Vec<u8>, AccessError> {
        self.inner.download_range(ticket, &self.link.application)
    }
}

/// Local pairing session handle. It displays the SAS and polls until the owner
/// approves; the grant is verified against the expected owner key.
#[derive(Debug)]
pub struct LocalPairingSession {
    endpoint: LocalEndpoint,
    pending: PendingPairing,
}

impl LocalPairingSession {
    /// Submits a pairing request to the dedicated pairing endpoint.
    pub fn begin(
        pairing_endpoint: LocalEndpoint,
        request: PairingRequest,
    ) -> Result<Self, AccessError> {
        let response =
            local_pairing_call(&pairing_endpoint, &PairingClientRequest::Begin { request })?;
        match response {
            PairingClientResponse::Pending { pending } => Ok(Self {
                endpoint: pairing_endpoint,
                pending,
            }),
            PairingClientResponse::Notice { code } => Err(error_for_code(code)),
            PairingClientResponse::Approved { .. } => {
                Err(AccessError::Invalid("unexpected pairing response".into()))
            }
        }
    }

    /// Returns the pending request for displaying the untrusted label and SAS.
    #[must_use]
    pub const fn pending(&self) -> &PendingPairing {
        &self.pending
    }

    /// Polls once for an approved grant.
    pub fn poll(&mut self, now: u64) -> Result<Option<Grant>, AccessError> {
        let response = local_pairing_call(
            &self.endpoint,
            &PairingClientRequest::Poll {
                id: self.pending.id,
            },
        )?;
        match response {
            PairingClientResponse::Pending { pending } => {
                self.pending = pending;
                Ok(None)
            }
            PairingClientResponse::Approved { grant } => {
                grant.verify(&self.pending.ceremony.transcript.server, now)?;
                if grant.body.subject != self.pending.ceremony.transcript.client {
                    return Err(AccessError::Authentication);
                }
                Ok(Some(grant))
            }
            PairingClientResponse::Notice { code } => Err(error_for_code(code)),
        }
    }
}

fn local_pairing_call(
    endpoint: &LocalEndpoint,
    request: &PairingClientRequest,
) -> Result<PairingClientResponse, AccessError> {
    let mut connection = LocalConnection::connect(endpoint)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    connection
        .write_json_line(request)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    connection
        .read_json_line()
        .map_err(|error| AccessError::Invalid(error.to_string()))
}

/// Remote pairing session wrapper using a signed invitation and pinned
/// certificate.
pub struct RemotePairingSession {
    inner: RemotePairingClient,
    owner: PublicKey,
}

impl core::fmt::Debug for RemotePairingSession {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("RemotePairingSession")
            .field("owner", &self.owner)
            .finish_non_exhaustive()
    }
}

impl RemotePairingSession {
    /// Verifies a remote invitation and submits a pairing request over QUIC.
    pub fn begin(
        address: std::net::SocketAddr,
        server_name: &str,
        invitation: &PairingInvitation,
        request: PairingRequest,
        now: u64,
    ) -> Result<Self, AccessError> {
        let certificate = invitation
            .certificate_der
            .clone()
            .ok_or_else(|| AccessError::Invalid("invitation has no certificate".into()))?;
        let inner = RemotePairingClient::begin(
            address,
            server_name,
            &certificate,
            invitation,
            request,
            now,
        )?;
        Ok(Self {
            inner,
            owner: invitation.server.clone(),
        })
    }

    /// Returns the pending request and SAS.
    #[must_use]
    pub const fn pending(&self) -> &PendingPairing {
        self.inner.pending()
    }

    /// Polls once for owner approval.
    pub fn poll(&mut self, now: u64) -> Result<Option<Grant>, AccessError> {
        let grant = self.inner.poll(now)?;
        if let Some(grant) = &grant {
            grant.verify(&self.owner, now)?;
        }
        Ok(grant)
    }
}

/// A verified object atomically adopted into an application-selected path.
#[derive(Debug, Clone)]
pub struct SavedObject {
    /// Final destination path chosen by the application.
    pub destination: PathBuf,
    /// Verified encrypted object metadata summary available before decrypt.
    pub object_id: ObjectId,
    /// Decrypted/opened content when a device key was supplied.
    pub opened: Option<OpenedObject>,
}

/// Verifies a downloaded sealed object and atomically adopts it locally.
///
/// It optionally decrypts with a locally held device key, writes a
/// same-directory temporary file, fsyncs it, and atomically renames it to the
/// application-selected destination. The daemon never provides or chooses
/// this path.
pub fn verify_and_save_object(
    sealed_bytes: &[u8],
    device: Option<&EncryptionKeyPair>,
    now: u64,
    destination: &Path,
) -> Result<SavedObject, AccessError> {
    verify_and_save_object_with_service(sealed_bytes, device, None, now, destination)
}

/// Verifies and atomically saves a personal sealed object or service delivery.
///
/// For a service-terminated delivery the caller must supply the pinned
/// integration service key that signed it.
///
/// # Errors
///
/// Returns parsing, signature, decryption, verification, or local I/O failure.
pub fn verify_and_save_object_with_service(
    sealed_bytes: &[u8],
    device: Option<&EncryptionKeyPair>,
    service_key: Option<&PublicKey>,
    now: u64,
    destination: &Path,
) -> Result<SavedObject, AccessError> {
    let (object_id, opened) = if sealed_bytes.starts_with(&net_access::content::DELIVERY_MAGIC) {
        let service = service_key.ok_or(AccessError::Authentication)?;
        let delivery = ServiceObjectDelivery::decode(sealed_bytes, service)?;
        (delivery.object_id.clone(), Some(delivery.into_opened()))
    } else {
        let document = ObjectDocument::decode(sealed_bytes)?;
        document.verify(now)?;
        let opened = match device {
            Some(device) => Some(document.open(device, now)?),
            None => None,
        };
        (document.id, opened)
    };
    let bytes = match &opened {
        Some(opened) => opened.plaintext.as_slice(),
        None => sealed_bytes,
    };
    let parent = destination
        .parent()
        .ok_or_else(|| AccessError::Invalid("destination has no parent".into()))?;
    fs::create_dir_all(parent).map_err(|error| AccessError::Invalid(error.to_string()))?;
    let nonce = net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<8>()?);
    let temporary = parent.join(format!(".quantlinks-{nonce}.tmp"));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&temporary)
        .map_err(|error| AccessError::Invalid(error.to_string()))?;
    let written = file
        .write_all(bytes)
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_all());
    if let Err(error) = written {
        drop(fs::remove_file(&temporary));
        return Err(AccessError::Invalid(error.to_string()));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary, destination) {
        drop(fs::remove_file(&temporary));
        return Err(AccessError::Invalid(error.to_string()));
    }
    Ok(SavedObject {
        destination: destination.to_path_buf(),
        object_id,
        opened,
    })
}

/// Uploads a sealed object and queues it for a destination mesh endpoint.
pub fn send_object(
    client: &mut AccessClient,
    destination: String,
    object: ObjectDocument,
) -> Result<net_access::ObjectSummary, AccessError> {
    client.upload(&object, Some(&destination), |_| true)
}

/// A directory resolved for one mailbox and checked against the client's
/// remembered version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedDirectory {
    /// Verified signed directory.
    pub directory: DeviceDirectory,
    /// Monotonic version used for wrapping.
    pub version: u64,
}

/// Durable client-side monotonic directory resolver. It verifies each signed
/// directory and rejects replayed or rolled-back lower versions instead of
/// silently wrapping content to a removed device.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DirectoryResolver {
    directories: BTreeMap<String, DeviceDirectory>,
}

impl DirectoryResolver {
    /// Creates an empty resolver.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            directories: BTreeMap::new(),
        }
    }

    /// Loads persisted resolver state.
    ///
    /// # Errors
    ///
    /// Returns parsing or I/O failure.
    pub fn load(path: &Path) -> Result<Self, AccessError> {
        let bytes = fs::read(path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let resolver: Self = serde_json::from_slice(&bytes)?;
        for directory in resolver.directories.values() {
            directory.verify()?;
        }
        Ok(resolver)
    }

    /// Persists resolver state atomically with user-only permissions.
    ///
    /// # Errors
    ///
    /// Returns serialization or I/O failure.
    pub fn save(&self, path: &Path) -> Result<(), AccessError> {
        let bytes = serde_json::to_vec(self)?;
        let parent = path
            .parent()
            .ok_or_else(|| AccessError::Invalid("resolver path has no parent".into()))?;
        fs::create_dir_all(parent).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let nonce = net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<8>()?);
        let temporary = parent.join(format!(".directory-{nonce}.tmp"));
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        file.write_all(&bytes)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all())
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        drop(file);
        fs::rename(&temporary, path).map_err(|error| AccessError::Invalid(error.to_string()))
    }

    /// Resolves a mailbox directory from the server and updates the monotonic
    /// version tracker. A lower version than already observed is rejected.
    ///
    /// # Errors
    ///
    /// Returns signature, missing-directory, rollback, or authorization failure.
    pub fn resolve(
        &mut self,
        client: &mut AccessClient,
        mailbox: &str,
    ) -> Result<ResolvedDirectory, AccessError> {
        let directory = client
            .resolve_directory(mailbox)?
            .ok_or_else(|| AccessError::Invalid("mailbox has no published directory".into()))?;
        self.observe(mailbox, directory)
    }

    /// Verifies and records a directory without contacting the server. A
    /// lower version than already observed fails closed as rollback; a
    /// different directory at the same version fails as equivocation.
    ///
    /// # Errors
    ///
    /// Returns signature, rollback, or equivocation failure.
    pub fn observe(
        &mut self,
        mailbox: &str,
        directory: DeviceDirectory,
    ) -> Result<ResolvedDirectory, AccessError> {
        directory.verify()?;
        let version = directory.body.version;
        if let Some(seen) = self.directories.get(mailbox) {
            if seen.body.identity != directory.body.identity {
                return Err(AccessError::Authentication);
            }
            if version < seen.body.version {
                return Err(AccessError::Revoked);
            }
            if version == seen.body.version && seen.body != directory.body {
                // Same version is idempotent only for the same published
                // directory; a different directory at the same version is an
                // ambiguous rollback/equivocation and fails closed.
                return Err(AccessError::Conflict);
            }
        }
        self.directories
            .insert(mailbox.to_owned(), directory.clone());
        Ok(ResolvedDirectory { directory, version })
    }

    /// Returns the greatest version seen for a mailbox.
    #[must_use]
    pub fn greatest_version(&self, mailbox: &str) -> Option<u64> {
        self.directories
            .get(mailbox)
            .map(|directory| directory.body.version)
    }
}

impl Default for DirectoryResolver {
    fn default() -> Self {
        Self::new()
    }
}

/// A freshly sealed personal-endpoint object together with the directory
/// version used to choose its recipient device keys.
#[derive(Debug, Clone)]
pub struct SealedPersonalObject {
    /// Signed and encrypted object ready for `SendObject`.
    pub document: ObjectDocument,
    /// Version of the directory used for wrapping.
    pub directory_version: u64,
}

/// Resolves a signed personal device directory and seals an object to every
/// currently enrolled device. A stale or rolled-back directory fails closed.
///
/// # Errors
///
/// Returns resolution, stale-directory, validation, or crypto failure.
#[allow(
    clippy::too_many_arguments,
    reason = "mirrors ObjectDocument::seal inputs"
)]
pub fn seal_personal_object(
    client: &mut AccessClient,
    resolver: &mut DirectoryResolver,
    sender: &KeyPair,
    mailbox: &str,
    metadata: ObjectMetadata,
    plaintext: &[u8],
    created_at: u64,
    expires_at: u64,
) -> Result<SealedPersonalObject, AccessError> {
    let resolved_directory = resolver.resolve(client, mailbox)?;
    let keys = resolved_directory.directory.recipient_keys()?;
    let document = ObjectDocument::seal(
        sender,
        Recipient {
            mode: ContentMode::PersonalEndpoint,
            mailbox: mailbox.to_owned(),
        },
        &keys,
        metadata,
        plaintext,
        created_at,
        expires_at,
    )?;
    Ok(SealedPersonalObject {
        document,
        directory_version: resolved_directory.version,
    })
}

/// Durable client-side monotonic revocation epoch tracker. Rejects a server
/// that restores or presents an older signed epoch than already accepted.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RevocationTracker {
    owner: PublicKey,
    greatest_epoch: u64,
}

impl RevocationTracker {
    /// Creates a tracker pinned to the owner authority key.
    #[must_use]
    pub const fn new(owner: PublicKey) -> Self {
        Self {
            owner,
            greatest_epoch: 0,
        }
    }

    /// Loads a persisted tracker.
    ///
    /// # Errors
    ///
    /// Returns parsing or authentication failure.
    pub fn load(path: &Path) -> Result<Self, AccessError> {
        let bytes = fs::read(path).map_err(|error| AccessError::Invalid(error.to_string()))?;
        serde_json::from_slice(&bytes).map_err(AccessError::from)
    }

    /// Persists the tracker atomically with user-only permissions.
    ///
    /// # Errors
    ///
    /// Returns serialization or I/O failure.
    pub fn save(&self, path: &Path) -> Result<(), AccessError> {
        let bytes = serde_json::to_vec(self)?;
        let parent = path
            .parent()
            .ok_or_else(|| AccessError::Invalid("tracker path has no parent".into()))?;
        fs::create_dir_all(parent).map_err(|error| AccessError::Invalid(error.to_string()))?;
        let nonce = net_access::key::hex_bytes_for_platform(&net_crypto::random_array::<8>()?);
        let temporary = parent.join(format!(".revocation-{nonce}.tmp"));
        let mut options = OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temporary)
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        file.write_all(&bytes)
            .and_then(|()| file.flush())
            .and_then(|()| file.sync_all())
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
        drop(file);
        fs::rename(&temporary, path).map_err(|error| AccessError::Invalid(error.to_string()))
    }

    /// Observes a signed epoch. Lower epochs are rejected as rollback; an equal
    /// epoch is idempotent; a newer epoch advances the tracker.
    ///
    /// # Errors
    ///
    /// Returns authentication, rollback, or validation failure.
    pub fn observe(&mut self, record: &RevocationEpoch) -> Result<bool, AccessError> {
        record.verify(&self.owner, 0)?;
        if record.epoch < self.greatest_epoch {
            return Err(AccessError::Revoked);
        }
        if record.epoch == self.greatest_epoch {
            return Ok(false);
        }
        self.greatest_epoch = record.epoch;
        Ok(true)
    }

    /// Returns the greatest accepted epoch.
    #[must_use]
    pub const fn greatest_epoch(&self) -> u64 {
        self.greatest_epoch
    }
}
