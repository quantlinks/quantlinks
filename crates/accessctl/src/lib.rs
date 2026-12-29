// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner authority CLI implementation. The owner private key stays in the
//! passphrase-protected keystore; only signed public records cross the local
//! administration endpoint.

#![deny(missing_docs)]
#![allow(
    clippy::manual_is_multiple_of,
    clippy::redundant_pub_crate,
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
    reason = "client/CLI facade mirrors protocol fields and groups by API surface; parsing bounds are checked explicitly; safety lints remain enabled"
)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use net_access::{
    AccessError, AdminRequest, AdminResponse, CapabilityRule, DeviceDirectory, DeviceEntry,
    EncryptionKeyPair, GrantId, IntegrationCapability, KeyPair, OperationApproval,
    PairingInvitation, PublicKey, ResourceId, ResourceKind, ResourceSelector, RevocationEpoch,
    ServiceEnrollment,
};
use net_keystore::{FileOsStore, KeyClass, KeyStore, SecretBytes, UnlockPolicy};
use net_local_ipc::{LocalConnection, LocalEndpoint};

const OWNER_KEY_ID: &str = "owner-authority";
const OWNER_SERVICE: &str = "quantlinks-owner-access";

/// CLI failure.
#[derive(Debug)]
pub struct CliError(String);

impl core::fmt::Display for CliError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for CliError {}

impl From<String> for CliError {
    fn from(message: String) -> Self {
        Self(message)
    }
}

impl From<&str> for CliError {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

impl From<AccessError> for CliError {
    fn from(error: AccessError) -> Self {
        Self(error.to_string())
    }
}

impl From<net_keystore::KeystoreError> for CliError {
    fn from(error: net_keystore::KeystoreError) -> Self {
        Self(error.to_string())
    }
}

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<net_local_ipc::LocalIpcError> for CliError {
    fn from(error: net_local_ipc::LocalIpcError) -> Self {
        Self(error.to_string())
    }
}

mod commands;

fn now_secs() -> u64 {
    #[allow(
        clippy::disallowed_methods,
        reason = "owner CLI records wall-clock issue and expiry times"
    )]
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn now_ms() -> u64 {
    now_secs().saturating_mul(1_000)
}

fn read_passphrase(path: &Path) -> Result<SecretBytes, CliError> {
    let text = fs::read_to_string(path).map_err(|error| CliError(error.to_string()))?;
    let trimmed = text.trim_end_matches(['\r', '\n']);
    if trimmed.len() < 8 {
        return Err(CliError::from("passphrase must be at least 8 bytes"));
    }
    Ok(SecretBytes::new(trimmed.as_bytes().to_vec()))
}

fn passphrase_from_str(passphrase: &str) -> Result<SecretBytes, CliError> {
    if passphrase.len() < 8 {
        return Err(CliError::from("passphrase must be at least 8 bytes"));
    }
    Ok(SecretBytes::new(passphrase.as_bytes().to_vec()))
}

fn open_store(state_dir: &Path) -> Result<KeyStore<FileOsStore>, CliError> {
    let root = state_dir.join("access").join("owner-keystore");
    let backend = FileOsStore::new(root, OWNER_SERVICE)?;
    Ok(KeyStore::open(backend, UnlockPolicy::default())?)
}

fn decode_hex(text: &str) -> Result<Vec<u8>, CliError> {
    if !text.len().is_multiple_of(2) {
        return Err(CliError::from("odd-length hex value"));
    }
    let mut output = Vec::with_capacity(text.len() / 2);
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        let pair = core::str::from_utf8(&bytes[index..index + 2])
            .map_err(|_| CliError::from("invalid hex value"))?;
        output.push(u8::from_str_radix(pair, 16).map_err(|_| CliError::from("invalid hex value"))?);
        index += 2;
    }
    Ok(output)
}

fn unlock_owner(
    state_dir: &Path,
    passphrase_file: &Path,
) -> Result<(KeyPair, PublicKey), CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    unlock_owner_with_passphrase(state_dir, &passphrase)
}

fn unlock_owner_with_passphrase(
    state_dir: &Path,
    passphrase: &SecretBytes,
) -> Result<(KeyPair, PublicKey), CliError> {
    let mut store = open_store(state_dir)?;
    let metadata = store.unlock_key(OWNER_KEY_ID, Some(passphrase), now_ms())?;
    if metadata.class != KeyClass::OwnerAuthority {
        return Err(CliError::from("owner key has the wrong purpose"));
    }
    let public = PublicKey::new(decode_hex(&metadata.public_key_hex)?)?;
    let signing = store.signing_keypair(OWNER_KEY_ID, now_ms())?;
    let secret = net_crypto::SigningKey::from_bytes(signing.secret_key().as_bytes())
        .map_err(|error| CliError(error.to_string()))?;
    let verifying = net_crypto::VerifyingKey::from_bytes(signing.public_key().as_bytes())
        .map_err(|error| CliError(error.to_string()))?;
    let pair = KeyPair::from_signing_keypair(net_crypto::SignatureKeyPair::new(secret, verifying));
    Ok((pair, public))
}

/// Initializes a passphrase-protected owner authority key and writes only its
/// public commitment into the daemon state directory.
///
/// # Errors
///
/// Returns keystore, I/O, or encoding failure.
pub fn init(state_dir: &Path, passphrase_file: &Path) -> Result<String, CliError> {
    let mut store = open_store(state_dir)?;
    let passphrase = read_passphrase(passphrase_file)?;
    let exists = store
        .list_keys()
        .iter()
        .any(|metadata| metadata.key_id == OWNER_KEY_ID);
    if !exists {
        store.create_purpose_key(
            OWNER_KEY_ID,
            KeyClass::OwnerAuthority,
            Some(&passphrase),
            now_ms(),
        )?;
    }
    let (_, public) = unlock_owner(state_dir, passphrase_file)?;
    let access_dir = state_dir.join("access");
    fs::create_dir_all(&access_dir).map_err(|error| CliError(error.to_string()))?;
    let path = access_dir.join("owner.pub");
    if path.exists() {
        let existing: PublicKey =
            serde_json::from_slice(&fs::read(&path).map_err(|error| CliError(error.to_string()))?)?;
        if existing != public {
            return Err(CliError::from(
                "state directory already belongs to another owner key",
            ));
        }
    } else {
        fs::write(&path, serde_json::to_vec(&public)?)
            .map_err(|error| CliError(error.to_string()))?;
    }
    Ok(format!(
        "owner authority initialized: {}",
        public.identifier()
    ))
}

fn emit_public(text: &str) {
    use std::io::Write as _;
    let mut stdout = std::io::stdout().lock();
    let _result = stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.write_all(b"\n"));
}

fn admin_call(state_dir: &Path, request: &AdminRequest) -> Result<AdminResponse, CliError> {
    let endpoint = LocalEndpoint::for_state_dir(state_dir, "access-admin");
    let mut connection = LocalConnection::connect(&endpoint)?;
    connection.write_json_line(request)?;
    Ok(connection.read_json_line()?)
}

fn accepted(response: AdminResponse) -> Result<String, CliError> {
    match response {
        AdminResponse::Accepted { detail } => Ok(detail),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        other => Ok(serde_json::to_string_pretty(&other)?),
    }
}

/// Enrolls a new node-held service encryption key using the owner authority
/// key and returns the public service record for senders.
///
/// # Errors
///
/// Returns keystore, signing, key generation, or local IPC failure.
pub fn enroll_service(
    state_dir: &Path,
    passphrase_file: &Path,
    mailbox: &str,
) -> Result<String, CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    enroll_service_secret(state_dir, &passphrase, mailbox)
}

/// Enrolls a service key using an explicit passphrase for the desktop owner UI.
///
/// # Errors
///
/// Returns keystore, signing, key generation, or local IPC failure.
pub fn enroll_service_with_passphrase(
    state_dir: &Path,
    passphrase: &str,
    mailbox: &str,
) -> Result<String, CliError> {
    let passphrase = passphrase_from_str(passphrase)?;
    enroll_service_secret(state_dir, &passphrase, mailbox)
}

fn enroll_service_secret(
    state_dir: &Path,
    passphrase: &SecretBytes,
    mailbox: &str,
) -> Result<String, CliError> {
    let (owner, _) = unlock_owner_with_passphrase(state_dir, passphrase)?;
    let key = EncryptionKeyPair::generate()?;
    let public_key = key.public_key()?;
    let key_id = public_key.key_id()?;
    let enrollment = ServiceEnrollment::create(&owner, mailbox, public_key.clone(), now_secs())?;
    let detail = accepted(admin_call(
        state_dir,
        &AdminRequest::EnrollService {
            enrollment,
            private_key: key.encode_secret()?,
        },
    )?)?;
    let service = net_access::ServicePublic {
        mailbox: mailbox.to_owned(),
        public_key,
        key_id,
    };
    let text = format!("{detail}\n{}", serde_json::to_string_pretty(&service)?);
    emit_public(&text);
    Ok(text)
}

/// Generates (or loads) an identity root key and device content key, creates a
/// signed personal device directory, and prints it for trusted distribution.
///
/// # Errors
///
/// Returns key, file, or signing failure.
#[allow(
    clippy::too_many_arguments,
    reason = "device setup names identity, device outputs, mailbox, and version explicitly"
)]
pub fn directory_create(
    identity_key_file: &Path,
    device_key_file: &Path,
    device_id: &str,
    version: u64,
) -> Result<String, CliError> {
    let identity = if identity_key_file.exists() {
        KeyPair::decode_secret(&fs::read(identity_key_file).map_err(|e| CliError(e.to_string()))?)?
    } else {
        let key = KeyPair::generate()?;
        write_key_file(identity_key_file, &key.encode_secret()?)?;
        key
    };
    let device = if device_key_file.exists() {
        EncryptionKeyPair::decode_secret(
            &fs::read(device_key_file).map_err(|e| CliError(e.to_string()))?,
        )?
    } else {
        let key = EncryptionKeyPair::generate()?;
        write_key_file(device_key_file, &key.encode_secret()?)?;
        key
    };
    let directory = DeviceDirectory::create(
        &identity,
        version,
        vec![DeviceEntry {
            device_id: device_id.to_owned(),
            encryption_key: device.public_key()?,
        }],
    )?;
    let text = serde_json::to_string_pretty(&directory)?;
    emit_public(&text);
    Ok(text)
}

/// Publishes a signed directory file to the daemon. Supplying the owner
/// passphrase also signs the identity binding the daemon requires the first
/// time a mailbox is used.
///
/// # Errors
///
/// Returns file, verification, keystore, or local IPC failure.
pub fn publish_directory(
    state_dir: &Path,
    passphrase_file: Option<&Path>,
    mailbox: &str,
    directory_file: &Path,
) -> Result<String, CliError> {
    let directory: DeviceDirectory =
        serde_json::from_slice(&fs::read(directory_file).map_err(|e| CliError(e.to_string()))?)?;
    directory.verify()?;
    let binding = match passphrase_file {
        Some(file) => {
            let (owner, _) = unlock_owner(state_dir, file)?;
            Some(net_access::DirectoryBinding::create(
                &owner,
                mailbox,
                directory.body.identity.clone(),
                now_secs(),
            )?)
        }
        None => None,
    };
    accepted(admin_call(
        state_dir,
        &AdminRequest::PublishDeviceDirectory {
            mailbox: mailbox.to_owned(),
            directory,
            binding,
        },
    )?)
}

fn write_key_file(path: &Path, bytes: &[u8]) -> Result<(), CliError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CliError(e.to_string()))?;
    }
    let mut options = fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(path).map_err(|e| CliError(e.to_string()))?;
    file.write_all(bytes).map_err(|e| CliError(e.to_string()))?;
    file.sync_all().map_err(|e| CliError(e.to_string()))
}

/// Lists enrolled node-held service mailboxes and public encryption keys.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn services(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::ListServices)? {
        AdminResponse::Services { services } => Ok(serde_json::to_string_pretty(&services)?),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Prints daemon access status.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn status(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::Info)? {
        AdminResponse::Info {
            owner,
            service,
            revocation_epoch,
            local_control,
            ..
        } => Ok(format!(
            "owner={}\nservice={}\nrevocation_epoch={revocation_epoch}\nlocal_control={local_control}",
            owner.identifier(),
            service.identifier()
        )),
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Lists pending pairing requests.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn pending(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::ListPending)? {
        AdminResponse::Pending { pending } => Ok(serde_json::to_string_pretty(&pending)?),
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Parses capability names accepted by the CLI.
fn parse_capability(text: &str) -> Result<IntegrationCapability, CliError> {
    Ok(match text {
        "network.observe" | "network-observe" => IntegrationCapability::NetworkObserve,
        "interfaces.read" | "interfaces-read" => IntegrationCapability::InterfaceRead,
        "interfaces.configure" | "interfaces-configure" => {
            IntegrationCapability::InterfaceConfigure
        }
        "radios.read" | "radios-read" => IntegrationCapability::RadioRead,
        "radios.configure" | "radios-configure" => IntegrationCapability::RadioConfigure,
        "peers.read" | "peers-read" => IntegrationCapability::PeerRead,
        "contacts.manage" | "contacts-manage" => IntegrationCapability::ContactManage,
        "paths.read" | "paths-read" => IntegrationCapability::PathRead,
        "services.read" | "services-read" => IntegrationCapability::ServiceRead,
        "services.register" | "services-register" => IntegrationCapability::ServiceRegister,
        "objects.list" | "objects-list" => IntegrationCapability::ObjectList,
        "objects.read" | "objects-read" | "objects.transfer" | "objects-transfer" => {
            IntegrationCapability::ObjectTransfer
        }
        "objects.send" | "objects-send" => IntegrationCapability::ObjectSend,
        "directories.resolve" | "directory-resolve" => IntegrationCapability::DirectoryResolve,
        "directories.publish" | "directory-publish" => IntegrationCapability::DirectoryPublish,
        _ => return Err(CliError::from("unknown capability")),
    })
}

fn parse_kind(text: &str) -> Result<ResourceKind, CliError> {
    Ok(match text {
        "node" => ResourceKind::Node,
        "radio" => ResourceKind::Radio,
        "interface" => ResourceKind::Interface,
        "link" => ResourceKind::Link,
        "peer" => ResourceKind::Peer,
        "path" => ResourceKind::Path,
        "service" => ResourceKind::Service,
        "mailbox" => ResourceKind::Mailbox,
        "object" => ResourceKind::Object,
        _ => return Err(CliError::from("unknown resource kind")),
    })
}

/// Parses `capability:kind[:resource]` into a validated rule.
fn parse_rule(text: &str) -> Result<CapabilityRule, CliError> {
    let mut parts = text.splitn(3, ':');
    let capability = parse_capability(
        parts
            .next()
            .ok_or_else(|| CliError::from("grant requires capability:kind[:resource]"))?,
    )?;
    let kind = parse_kind(
        parts
            .next()
            .ok_or_else(|| CliError::from("grant requires kind"))?,
    )?;
    let selector = match parts.next() {
        Some(resource) if !resource.is_empty() => {
            ResourceSelector::one(kind, ResourceId::new(resource)?)
        }
        _ => ResourceSelector::kind(kind),
    };
    let rule = CapabilityRule {
        capability,
        resources: vec![selector],
    };
    rule.validate()?;
    Ok(rule)
}

/// Approves one pending pairing request with newly signed owner authority.
///
/// # Errors
///
/// Returns validation, keystore, signing, or local IPC failure.
#[allow(
    clippy::too_many_arguments,
    reason = "approval mirrors the exact owner-facing pairing decision inputs"
)]
pub fn approve(
    state_dir: &Path,
    passphrase_file: &Path,
    pending_hex: &str,
    grant_specs: &[String],
    lifetime_days: u64,
) -> Result<String, CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    approve_secret(
        state_dir,
        &passphrase,
        pending_hex,
        grant_specs,
        lifetime_days,
    )
}

/// Approves pairing using an explicit passphrase for the desktop owner UI.
///
/// # Errors
///
/// Returns validation, keystore, signing, or local IPC failure.
#[allow(
    clippy::too_many_arguments,
    reason = "approval mirrors the exact owner-facing pairing decision inputs"
)]
pub fn approve_with_passphrase(
    state_dir: &Path,
    passphrase: &str,
    pending_hex: &str,
    grant_specs: &[String],
    lifetime_days: u64,
) -> Result<String, CliError> {
    let passphrase = passphrase_from_str(passphrase)?;
    approve_secret(
        state_dir,
        &passphrase,
        pending_hex,
        grant_specs,
        lifetime_days,
    )
}

#[allow(
    clippy::too_many_arguments,
    reason = "approval core names exact owner-facing pairing decision inputs"
)]
fn approve_secret(
    state_dir: &Path,
    passphrase: &SecretBytes,
    pending_hex: &str,
    grant_specs: &[String],
    lifetime_days: u64,
) -> Result<String, CliError> {
    let id_bytes = decode_hex(pending_hex)?;
    let id: [u8; 24] = id_bytes
        .try_into()
        .map_err(|_| CliError::from("pending id must be 24 bytes of hex"))?;
    if grant_specs.is_empty() {
        return Err(CliError::from("approval requires at least one --grant"));
    }
    let rules = grant_specs
        .iter()
        .map(|spec| parse_rule(spec))
        .collect::<Result<Vec<_>, _>>()?;
    let info = admin_call(state_dir, &AdminRequest::Info)?;
    let (service, owner_expected) = match info {
        AdminResponse::Info { service, owner, .. } => (service, owner),
        other => return Err(CliError::from(format!("unexpected response: {other:?}"))),
    };
    let (owner, owner_public) = unlock_owner_with_passphrase(state_dir, passphrase)?;
    if owner_public != owner_expected {
        return Err(CliError::from("owner key does not match this daemon"));
    }
    let pending = match admin_call(state_dir, &AdminRequest::ListPending)? {
        AdminResponse::Pending { pending } => pending,
        other => return Err(CliError::from(format!("unexpected response: {other:?}"))),
    };
    let request = pending
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| CliError::from("pending pairing request not found"))?;
    let display = format!(
        "label={} sas={} client={}",
        request.label,
        request.ceremony.authenticating_string,
        request.ceremony.transcript.client.identifier()
    );
    let now = now_secs();
    let lifetime = lifetime_days
        .checked_mul(24 * 60 * 60)
        .ok_or_else(|| CliError::from("lifetime overflow"))?;
    if lifetime == 0 {
        return Err(CliError::from("lifetime must be non-zero"));
    }
    let approval = request.ceremony.approve_bound(
        &owner,
        service,
        id,
        rules,
        now,
        now.saturating_add(lifetime),
    )?;
    let detail = accepted(admin_call(
        state_dir,
        &AdminRequest::SubmitApproval { id, approval },
    )?)?;
    let text = format!("{display}\n{detail}");
    emit_public(&text);
    Ok(text)
}

/// Denies a pending request.
///
/// # Errors
///
/// Returns validation or local IPC failure.
pub fn deny(state_dir: &Path, pending_hex: &str) -> Result<String, CliError> {
    let id_bytes = decode_hex(pending_hex)?;
    let id: [u8; 24] = id_bytes
        .try_into()
        .map_err(|_| CliError::from("pending id must be 24 bytes of hex"))?;
    accepted(admin_call(state_dir, &AdminRequest::DenyPairing { id })?)
}

/// Revokes one grant by publishing the next owner-signed revocation epoch.
///
/// # Errors
///
/// Returns keystore, signing, or local IPC failure.
pub fn revoke(
    state_dir: &Path,
    passphrase_file: &Path,
    grant_id: &str,
) -> Result<String, CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    revoke_secret(state_dir, &passphrase, grant_id)
}

/// Revokes a grant using an explicit passphrase for the desktop owner UI.
///
/// # Errors
///
/// Returns keystore, signing, or local IPC failure.
pub fn revoke_with_passphrase(
    state_dir: &Path,
    passphrase: &str,
    grant_id: &str,
) -> Result<String, CliError> {
    let passphrase = passphrase_from_str(passphrase)?;
    revoke_secret(state_dir, &passphrase, grant_id)
}

fn revoke_secret(
    state_dir: &Path,
    passphrase: &SecretBytes,
    grant_id: &str,
) -> Result<String, CliError> {
    let (owner, _) = unlock_owner_with_passphrase(state_dir, passphrase)?;
    let snapshot = match admin_call(state_dir, &AdminRequest::Snapshot)? {
        AdminResponse::Snapshot { snapshot } => snapshot,
        other => return Err(CliError::from(format!("unexpected response: {other:?}"))),
    };
    let target = GrantId::from_stored(grant_id)?;
    if !snapshot
        .grants
        .iter()
        .any(|grant| grant.id().ok().as_ref() == Some(&target))
    {
        return Err(CliError::from("grant is not registered on this daemon"));
    }
    let mut revoked = snapshot.revoked;
    revoked.push(target);
    revoked.sort_by(|left, right| left.as_str().cmp(right.as_str()));
    revoked.dedup();
    let record = RevocationEpoch::create(
        &owner,
        snapshot.revocation_epoch.saturating_add(1),
        revoked,
        now_secs(),
    )?;
    let text = accepted(admin_call(
        state_dir,
        &AdminRequest::SubmitRevocation { record },
    )?)?;
    emit_public(&text);
    Ok(text)
}

/// Creates and registers an owner-signed remote pairing invitation.
///
/// # Errors
///
/// Returns keystore, signing, or local IPC failure.
pub fn invite(
    state_dir: &Path,
    passphrase_file: &Path,
    endpoint: &str,
    lifetime_secs: u64,
) -> Result<String, CliError> {
    let passphrase = read_passphrase(passphrase_file)?;
    invite_secret(state_dir, &passphrase, endpoint, lifetime_secs)
}

/// Creates an invitation using an explicit passphrase for the desktop owner UI.
///
/// # Errors
///
/// Returns keystore, signing, or local IPC failure.
pub fn invite_with_passphrase(
    state_dir: &Path,
    passphrase: &str,
    endpoint: &str,
    lifetime_secs: u64,
) -> Result<String, CliError> {
    let passphrase = passphrase_from_str(passphrase)?;
    invite_secret(state_dir, &passphrase, endpoint, lifetime_secs)
}

fn invite_secret(
    state_dir: &Path,
    passphrase: &SecretBytes,
    endpoint: &str,
    lifetime_secs: u64,
) -> Result<String, CliError> {
    let (owner, _) = unlock_owner_with_passphrase(state_dir, passphrase)?;
    let (service, certificate) = match admin_call(state_dir, &AdminRequest::Info)? {
        AdminResponse::Info {
            service,
            remote_certificate,
            ..
        } => (service, remote_certificate),
        other => return Err(CliError::from(format!("unexpected response: {other:?}"))),
    };
    let invitation = PairingInvitation::issue_remote(
        &owner,
        service,
        certificate,
        endpoint,
        now_secs(),
        lifetime_secs,
    )?;
    accepted(admin_call(
        state_dir,
        &AdminRequest::RegisterInvitation {
            invitation: invitation.clone(),
        },
    )?)?;
    let text = serde_json::to_string_pretty(&invitation)?;
    emit_public(&text);
    Ok(text)
}

/// Lists active invitations without secrets.
///
/// # Errors
///
/// Returns local IPC failure.
pub fn invitations(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::ListInvitations)? {
        AdminResponse::Invitations { invitations } => {
            Ok(serde_json::to_string_pretty(&invitations)?)
        }
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Enables the remote QUIC listener on an explicit address.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn remote_enable(state_dir: &Path, listen: &str) -> Result<String, CliError> {
    accepted(admin_call(
        state_dir,
        &AdminRequest::EnableRemote {
            listen: listen.to_owned(),
        },
    )?)
}

/// Disables the remote QUIC listener.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn remote_disable(state_dir: &Path) -> Result<String, CliError> {
    accepted(admin_call(state_dir, &AdminRequest::DisableRemote)?)
}

/// Returns whether the remote listener is enabled and its bound address.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn remote_status(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::RemoteStatus)? {
        AdminResponse::RemoteStatus { enabled, listen } => Ok(format!(
            "enabled={enabled} listen={}",
            listen.unwrap_or_default()
        )),
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Lists pending sensitive operations awaiting owner presence.
///
/// # Errors
///
/// Returns local IPC or response failure.
pub fn pending_operations(state_dir: &Path) -> Result<String, CliError> {
    match admin_call(state_dir, &AdminRequest::ListPendingOperations)? {
        AdminResponse::PendingOperations { pending } => {
            for request in &pending {
                request.check()?;
            }
            Ok(serde_json::to_string_pretty(&pending)?)
        }
        AdminResponse::Error { message, .. } => Err(CliError(message)),
        other => Err(CliError::from(format!("unexpected response: {other:?}"))),
    }
}

/// Signs and submits one pending operation approval.
///
/// # Errors
///
/// Returns keystore, signing, lookup, or local IPC failure.
pub fn approve_operation(
    state_dir: &Path,
    passphrase_file: &Path,
    id_hex: &str,
) -> Result<String, CliError> {
    let id_vec = decode_hex(id_hex)?;
    let id: [u8; 24] = id_vec
        .try_into()
        .map_err(|_| CliError::from("operation id must be 24 bytes of hex"))?;
    let (owner, _) = unlock_owner(state_dir, passphrase_file)?;
    let pending = match admin_call(state_dir, &AdminRequest::ListPendingOperations)? {
        AdminResponse::PendingOperations { pending } => pending,
        other => return Err(CliError::from(format!("unexpected response: {other:?}"))),
    };
    let request = pending
        .into_iter()
        .find(|entry| entry.id == id)
        .ok_or_else(|| CliError::from("pending operation not found"))?;
    let approval = OperationApproval::create(&owner, &request)?;
    emit_public(&format!(
        "approving on {} at revision {}: {}",
        request.resource.as_str(),
        request.expected_revision.get(),
        serde_json::to_string(&request.change.set)?
    ));
    let text = accepted(admin_call(
        state_dir,
        &AdminRequest::SubmitOperationApproval { approval },
    )?)?;
    emit_public(&text);
    Ok(text)
}

/// Runs a parsed CLI command.
///
/// # Errors
///
/// Returns argument, keystore, signing, or local IPC failure.
pub fn run(args: &[String]) -> Result<String, CliError> {
    let Some(command) = args.first().map(String::as_str) else {
        return Err(CliError::from(usage()));
    };
    let mut state_dir: Option<PathBuf> = None;
    let mut passphrase: Option<PathBuf> = None;
    let mut grants = Vec::new();
    let mut lifetime_days = 30_u64;
    let mut lifetime_secs = 3600_u64;
    let mut positional = Vec::new();
    let mut index = 1;
    while index < args.len() {
        match args[index].as_str() {
            "--state-dir" => {
                index += 1;
                state_dir =
                    Some(PathBuf::from(args.get(index).ok_or_else(|| {
                        CliError::from("--state-dir needs a value")
                    })?));
            }
            "--passphrase-file" => {
                index += 1;
                passphrase =
                    Some(PathBuf::from(args.get(index).ok_or_else(|| {
                        CliError::from("--passphrase-file needs a value")
                    })?));
            }
            "--grant" => {
                index += 1;
                grants.push(
                    args.get(index)
                        .ok_or_else(|| CliError::from("--grant needs a value"))?
                        .clone(),
                );
            }
            "--days" => {
                index += 1;
                lifetime_days = args
                    .get(index)
                    .ok_or_else(|| CliError::from("--days needs a value"))?
                    .parse()
                    .map_err(|_| CliError::from("--days must be an integer"))?;
            }
            "--seconds" => {
                index += 1;
                lifetime_secs = args
                    .get(index)
                    .ok_or_else(|| CliError::from("--seconds needs a value"))?
                    .parse()
                    .map_err(|_| CliError::from("--seconds must be an integer"))?;
            }
            value if value.starts_with("--") => {
                return Err(CliError::from(format!("unknown option {value}")));
            }
            value => positional.push(value.to_owned()),
        }
        index += 1;
    }
    let state_dir = state_dir.ok_or_else(|| CliError::from("--state-dir is required"))?;
    match command {
        "init" => init(
            &state_dir,
            &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
        ),
        "status" => status(&state_dir),
        "delivery" => commands::report(&state_dir, &AdminRequest::DeliveryReport),
        "settings" => commands::report(&state_dir, &AdminRequest::Settings),
        "ingress-set" => commands::ingress_set(
            &state_dir,
            &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
            positional
                .first()
                .ok_or_else(|| CliError::from("ingress-set requires a policy file"))?,
        ),
        "pending" => pending(&state_dir),
        "invitations" => invitations(&state_dir),
        "services" => services(&state_dir),
        "pending-operations" => pending_operations(&state_dir),
        "approve-operation" => {
            drop(approve_operation(
                &state_dir,
                &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
                positional
                    .first()
                    .ok_or_else(|| CliError::from("approve-operation requires an id"))?,
            )?);
            Ok(String::new())
        }
        "directory-create" => {
            directory_create(
                positional.first().map(Path::new).ok_or_else(|| {
                    CliError::from("directory-create requires an identity key file")
                })?,
                positional
                    .get(1)
                    .map(Path::new)
                    .ok_or_else(|| CliError::from("directory-create requires a device key file"))?,
                positional
                    .get(2)
                    .ok_or_else(|| CliError::from("directory-create requires a device id"))?,
                positional
                    .get(3)
                    .ok_or_else(|| CliError::from("directory-create requires a version"))?
                    .parse()
                    .map_err(|_| CliError::from("version must be an integer"))?,
            )?;
            Ok(String::new())
        }
        "publish-directory" => {
            publish_directory(
                &state_dir,
                passphrase.as_deref(),
                positional
                    .first()
                    .ok_or_else(|| CliError::from("publish-directory requires a mailbox"))?,
                Path::new(positional.get(1).ok_or_else(|| {
                    CliError::from("publish-directory requires a directory file")
                })?),
            )
        }
        "enroll-service" => {
            drop(enroll_service(
                &state_dir,
                &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
                positional
                    .first()
                    .ok_or_else(|| CliError::from("enroll-service requires a mailbox"))?,
            )?);
            Ok(String::new())
        }
        "remote-enable" => {
            let listen = positional
                .first()
                .ok_or_else(|| CliError::from("remote-enable requires a listen address"))?
                .clone();
            accepted(admin_call(
                &state_dir,
                &AdminRequest::EnableRemote { listen },
            )?)
        }
        "remote-disable" => accepted(admin_call(&state_dir, &AdminRequest::DisableRemote)?),
        "remote-status" => {
            let response = admin_call(&state_dir, &AdminRequest::RemoteStatus)?;
            match response {
                AdminResponse::RemoteStatus { enabled, listen } => Ok(format!(
                    "enabled={enabled} listen={}",
                    listen.unwrap_or_default()
                )),
                other => Err(CliError::from(format!("unexpected response: {other:?}"))),
            }
        }
        "approve" => {
            drop(approve(
                &state_dir,
                &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
                positional
                    .first()
                    .ok_or_else(|| CliError::from("approve requires a pending id"))?,
                &grants,
                lifetime_days,
            )?);
            Ok(String::new())
        }
        "deny" => deny(
            &state_dir,
            positional
                .first()
                .ok_or_else(|| CliError::from("deny requires a pending id"))?,
        ),
        "revoke" => {
            drop(revoke(
                &state_dir,
                &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
                positional
                    .first()
                    .ok_or_else(|| CliError::from("revoke requires a grant id"))?,
            )?);
            Ok(String::new())
        }
        "invite" => {
            drop(invite(
                &state_dir,
                &passphrase.ok_or_else(|| CliError::from("--passphrase-file is required"))?,
                positional
                    .first()
                    .ok_or_else(|| CliError::from("invite requires an endpoint"))?,
                lifetime_secs,
            )?);
            Ok(String::new())
        }
        _ => Err(CliError::from(usage())),
    }
}

/// Returns command help.
#[must_use]
pub fn usage() -> String {
    String::from(
        "Usage: quantlinks-access <command> --state-dir DIR [options]\n  init --passphrase-file FILE\n  status\n  pending\n  approve <pending-hex> --passphrase-file FILE --grant CAP:KIND[:RESOURCE]... [--days N]\n  deny <pending-hex>\n  revoke <grant-id> --passphrase-file FILE\n  invite <endpoint> --passphrase-file FILE [--seconds N]\n  invitations\n  enroll-service <mailbox> --passphrase-file FILE\n  services\n  pending-operations\n  approve-operation <id-hex> --passphrase-file FILE\n  directory-create <identity-key> <device-key> <device-id> <version>\n  publish-directory <mailbox> <file> [--passphrase-file FILE]\n  delivery\n  settings\n  ingress-set <policy.json> --passphrase-file FILE\n  remote-enable <addr>\n  remote-disable\n  remote-status\n",
    )
}
