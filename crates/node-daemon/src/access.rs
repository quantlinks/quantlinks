// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-owned integration resources, owner pairing workflow, durable
//! authority files, and local access server composition.

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use net_access::local::LocalHandoffServer;
use net_access::remote::{RemoteAccessServer, RemotePairingHandler};
use net_access::{
    AccessError, AccessService, ChangeOutcome, ChangeRequest, Grant, GrantId, KeyPair,
    PairingApproval, PairingInvitation, PairingRegistry, PairingRequest, PendingPairing, PublicKey,
    ResourceId, ResourceKind, ResourceProvider, ResourceSchema, ResourceSnapshot, ResourceStore,
    RevocationEpoch, WatchResult,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::service::DaemonState;

const ACCESS_STATE_FILE: &str = "state.json";
const ACCESS_SERVER_KEY_FILE: &str = "server.key";
const ACCESS_OWNER_FILE: &str = "owner.pub";
const ACCESS_INTERFACES_FILE: &str = "interface-identities.json";
const ACCESS_AUDIT_FILE: &str = "audit.jsonl";
const ACCESS_STORE_DIR: &str = "store";
const GC_INTERVAL_SECS: u64 = 30;
const ACCESS_SERVICES_FILE: &str = "service-keys.json";
const ACCESS_CONTROL_NAME: &str = "control";
const MAX_ACCESS_GRANTS: usize = 1024;

fn now_secs() -> u64 {
    #[allow(
        clippy::disallowed_methods,
        reason = "daemon integration wall clock is used for expiry and audit timestamps"
    )]
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_secs())
}

fn access_error(error: impl core::fmt::Display) -> AccessError {
    AccessError::Invalid(error.to_string())
}

fn write_private(path: &Path, bytes: &[u8]) -> Result<(), AccessError> {
    let parent = path
        .parent()
        .ok_or_else(|| AccessError::Invalid("file path has no parent".into()))?;
    fs::create_dir_all(parent).map_err(access_error)?;
    let nonce = net_crypto::random_array::<8>()?;
    let temporary = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("state"),
        net_access::key::hex_bytes_for_platform(&nonce)
    ));
    let mut options = OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options.open(&temporary).map_err(access_error)?;
    let result = file
        .write_all(bytes)
        .and_then(|()| file.flush())
        .and_then(|()| file.sync_all());
    if let Err(error) = result {
        drop(fs::remove_file(&temporary));
        return Err(access_error(error));
    }
    drop(file);
    if let Err(error) = fs::rename(&temporary, path) {
        drop(fs::remove_file(&temporary));
        return Err(access_error(error));
    }
    net_access::state::sync_directory(parent)
}

fn read_public(path: &Path) -> Result<Option<PublicKey>, AccessError> {
    if !path.exists() {
        return Ok(None);
    }
    let bytes = fs::read(path).map_err(access_error)?;
    let key: PublicKey = serde_json::from_slice(&bytes)?;
    Ok(Some(key))
}

fn write_public(path: &Path, key: &PublicKey) -> Result<(), AccessError> {
    write_private(path, &serde_json::to_vec(key)?)
}

/// Initializes owner authority public commitment in a daemon state directory.
/// The private owner key stays in the owner CLI keystore and is never written
/// here.
///
/// # Errors
///
/// Returns an I/O or encoding error.
pub fn initialize_owner_public(state_dir: &Path, owner: &PublicKey) -> Result<(), AccessError> {
    let path = state_dir.join("access").join(ACCESS_OWNER_FILE);
    if let Some(existing) = read_public(&path)? {
        if existing != *owner {
            return Err(AccessError::Authentication);
        }
        return Ok(());
    }
    write_public(&path, owner)
}

/// Reads the configured owner authority public key for a state directory.
///
/// # Errors
///
/// Returns an I/O or encoding error.
pub fn read_owner_public(state_dir: &Path) -> Result<Option<PublicKey>, AccessError> {
    read_public(&state_dir.join("access").join(ACCESS_OWNER_FILE))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct InterfaceIdentity {
    id: String,
    name: String,
}

struct ProviderInner {
    store: ResourceStore,
    interfaces: Vec<InterfaceIdentity>,
    secrets: BTreeMap<(String, String), Vec<u8>>,
}

/// Real daemon resource provider.
///
/// Desired state comes from the committed configuration document, observation
/// from live mesh/workload state, and writes go through the daemon's
/// validation, policy, journal, host, and mesh reconciliation path under the
/// daemon lock.
pub struct DaemonResourceProvider {
    state: DaemonState,
    access_dir: PathBuf,
    links: Arc<crate::mesh_link::AccessPort>,
    inner: Mutex<ProviderInner>,
}

impl core::fmt::Debug for DaemonResourceProvider {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("DaemonResourceProvider")
            .field("access_dir", &self.access_dir)
            .finish_non_exhaustive()
    }
}

impl DaemonResourceProvider {
    /// Creates a provider and projects current daemon resources.
    ///
    /// # Errors
    ///
    /// Returns identity-map or resource projection failure.
    pub fn open(
        state: DaemonState,
        access_dir: &Path,
        restored: Vec<net_access::ResourceRecordState>,
    ) -> Result<Self, AccessError> {
        fs::create_dir_all(access_dir).map_err(access_error)?;
        let identities: Vec<InterfaceIdentity> =
            match fs::read(access_dir.join(ACCESS_INTERFACES_FILE)) {
                Ok(bytes) => serde_json::from_slice(&bytes)?,
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => Vec::new(),
                Err(error) => return Err(access_error(error)),
            };
        let provider = Self {
            links: state.access_delivery_parts().0,
            state,
            access_dir: access_dir.to_path_buf(),
            inner: Mutex::new(ProviderInner {
                store: ResourceStore::default(),
                interfaces: identities,
                secrets: BTreeMap::new(),
            }),
        };
        {
            let mut inner = provider
                .inner
                .lock()
                .map_err(|_| AccessError::Crypto("resource provider lock poisoned".into()))?;
            if !restored.is_empty() {
                inner.store.import_state(restored)?;
            }
            provider.sync_locked(&mut inner)?;
        }
        Ok(provider)
    }

    fn persist_identities(&self, identities: &[InterfaceIdentity]) -> Result<(), AccessError> {
        let bytes = serde_json::to_vec(identities)?;
        let path = self.access_dir.join(ACCESS_INTERFACES_FILE);
        if fs::read(&path).ok().as_deref() == Some(bytes.as_slice()) {
            return Ok(());
        }
        write_private(&path, &bytes)
    }

    fn reconcile_identities(old: &[InterfaceIdentity], names: &[String]) -> Vec<InterfaceIdentity> {
        let mut used = vec![false; old.len()];
        let mut result: Vec<Option<InterfaceIdentity>> = vec![None; names.len()];
        for (index, name) in names.iter().enumerate() {
            if let Some((old_index, identity)) = old
                .iter()
                .enumerate()
                .find(|(old_index, identity)| !used[*old_index] && identity.name == *name)
            {
                used[old_index] = true;
                result[index] = Some(identity.clone());
            }
        }
        for (index, name) in names.iter().enumerate() {
            if result[index].is_some() {
                continue;
            }
            if let Some((old_index, identity)) = old
                .iter()
                .enumerate()
                .find(|(old_index, identity)| !used[*old_index] && !names.contains(&identity.name))
            {
                used[old_index] = true;
                result[index] = Some(InterfaceIdentity {
                    id: identity.id.clone(),
                    name: name.clone(),
                });
            }
        }
        let mut output = Vec::with_capacity(names.len());
        for (index, name) in names.iter().enumerate() {
            if let Some(identity) = result[index].take() {
                output.push(identity);
                continue;
            }
            let random = net_crypto::random_array::<16>().unwrap_or([0_u8; 16]);
            output.push(InterfaceIdentity {
                id: format!(
                    "interface:{}",
                    net_access::key::hex_bytes_for_platform(&random)
                ),
                name: name.clone(),
            });
        }
        output
    }

    fn sync_locked(&self, inner: &mut ProviderInner) -> Result<(), AccessError> {
        let config = self.state.config().map_err(access_error)?;
        let generation = self.state.generation().map_err(access_error)?;
        let snapshot = self.state.service_snapshot().map_err(access_error)?;
        let mesh_interfaces = self.state.mesh_interfaces().map_err(access_error)?;

        let mut node_desired = BTreeMap::new();
        if let Ok(Value::Object(fields)) = serde_json::to_value(&config.node) {
            node_desired.extend(fields);
        }
        let mut node_observed = BTreeMap::new();
        node_observed.insert("generation".into(), json!(generation));
        node_observed.insert("role".into(), json!(config.node.role));
        node_observed.insert("preset".into(), json!(config.node.preset));
        node_observed.insert("configured_peers".into(), json!(config.network.max_peers));
        node_observed.insert(
            "store_forward_entries".into(),
            json!(snapshot.store_forward_entries),
        );
        inner.store.synchronize(
            ResourceKind::Node,
            ResourceId::new("node")?,
            ResourceSchema::declare(&[], &[]),
            node_desired,
            node_observed,
        )?;

        let names: Vec<String> = config
            .network
            .interfaces
            .iter()
            .map(|interface| interface.name.clone())
            .collect();
        let identities = Self::reconcile_identities(&inner.interfaces, &names);
        if identities != inner.interfaces {
            self.persist_identities(&identities)?;
            inner.interfaces = identities;
        }
        for (index, interface) in config.network.interfaces.iter().enumerate() {
            let Some(identity) = inner.interfaces.get(index).cloned() else {
                continue;
            };
            let id = ResourceId::new(identity.id)?;
            let desired = BTreeMap::from([
                ("name".into(), json!(interface.name)),
                ("kind".into(), json!(interface.kind)),
                ("role".into(), json!(interface.role)),
                ("enabled".into(), json!(interface.enabled)),
                ("mtu".into(), json!(interface.mtu)),
            ]);
            let live = mesh_interfaces
                .iter()
                .find(|entry| entry.name == interface.name);
            let observed = BTreeMap::from([
                ("attached".into(), json!(live.is_some())),
                (
                    "live_enabled".into(),
                    json!(live.is_some_and(|entry| entry.enabled)),
                ),
            ]);
            inner.store.synchronize(
                ResourceKind::Interface,
                id,
                ResourceSchema::declare(&["name", "kind", "role", "enabled", "mtu"], &[]),
                desired,
                observed,
            )?;
        }

        let mut radio_desired = BTreeMap::new();
        if let Ok(Value::Object(fields)) = serde_json::to_value(&config.radio) {
            radio_desired.extend(fields);
        }
        let mut radio_observed = BTreeMap::new();
        if let Some(status) = snapshot.radio {
            radio_observed.insert("enabled".into(), json!(status.enabled));
            radio_observed.insert("kind".into(), json!(status.kind));
            radio_observed.insert("state".into(), json!(status.state));
            radio_observed.insert("attached".into(), json!(status.attached));
            radio_observed.insert("tx_frames".into(), json!(status.tx_frames));
            radio_observed.insert("rx_frames".into(), json!(status.rx_frames));
            radio_observed.insert("last_error".into(), json!(status.last_error));
        } else {
            radio_observed.insert("enabled".into(), json!(config.radio.enabled));
            radio_observed.insert("state".into(), json!("disabled"));
            radio_observed.insert("attached".into(), json!(false));
        }
        inner.store.synchronize(
            ResourceKind::Radio,
            ResourceId::new("radio")?,
            ResourceSchema::declare(
                &["enabled", "baud", "mtu"],
                &[
                    "kind",
                    "region_preset",
                    "device",
                    "frequency_hz",
                    "bandwidth_khz",
                    "spreading_factor",
                    "coding_rate",
                    "tx_power_dbm",
                ],
            ),
            radio_desired,
            radio_observed,
        )?;
        for contact in self.state.contacts_snapshot().map_err(access_error)? {
            let digest = net_crypto::hash::sha384(contact.peer.as_bytes())?;
            let id = ResourceId::new(format!(
                "peer:{}",
                net_access::key::hex_bytes_for_platform(&digest[..16])
            ))?;
            let desired = BTreeMap::from([
                ("peer".into(), json!(contact.peer)),
                ("petname".into(), json!(contact.petname)),
                ("claimed_name".into(), json!(contact.claimed_name)),
                ("note".into(), json!(contact.note)),
                ("verified".into(), json!(contact.verified)),
                ("blocked".into(), json!(contact.blocked)),
            ]);
            inner.store.synchronize(
                ResourceKind::Peer,
                id,
                ResourceSchema::declare(&["petname", "claimed_name"], &["verified", "blocked"]),
                desired,
                BTreeMap::from([("present".into(), json!(true))]),
            )?;
        }
        let now_ms = now_secs().saturating_mul(1_000);
        let mut routes = BTreeMap::new();
        // A live mesh-link session reaches its peer in one hop. The peer's
        // network address stays private to the daemon.
        let sessions = self.links.links();
        for peer in sessions.keys() {
            let peer = peer.to_string();
            let observed = BTreeMap::from([
                ("destination".to_owned(), json!(peer)),
                ("next_hop".to_owned(), json!(peer)),
                ("hops".to_owned(), json!(1)),
                ("carrier".to_owned(), json!("mesh-link")),
            ]);
            routes.insert(peer, observed);
        }
        for path in self.state.mesh_paths(now_ms).map_err(access_error)? {
            routes.entry(path.destination.clone()).or_insert_with(|| {
                BTreeMap::from([
                    ("destination".to_owned(), json!(path.destination)),
                    ("next_hop".to_owned(), json!(path.next_hop)),
                    ("interface".to_owned(), json!(path.interface)),
                    ("hops".to_owned(), json!(path.hops)),
                    ("sequence".to_owned(), json!(path.sequence)),
                    ("expires_at_ms".to_owned(), json!(path.expires_at_ms)),
                    ("carrier".to_owned(), json!("mesh-route")),
                ])
            });
        }
        for (kind, prefix) in [(ResourceKind::Path, "path:"), (ResourceKind::Link, "link:")] {
            for held in inner.store.list(kind) {
                let live = held
                    .id
                    .as_str()
                    .strip_prefix(prefix)
                    .is_some_and(|destination| routes.contains_key(destination));
                if !live {
                    inner.store.retire(&held.id);
                }
            }
            for (destination, observed) in &routes {
                inner.store.synchronize(
                    kind,
                    ResourceId::new(format!("{prefix}{destination}"))?,
                    ResourceSchema::declare(&[], &[]),
                    BTreeMap::new(),
                    observed.clone(),
                )?;
            }
        }
        Ok(())
    }

    fn sync(&self) -> Result<(), AccessError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| AccessError::Crypto("resource provider lock poisoned".into()))?;
        self.sync_locked(&mut inner)
    }
}

impl ResourceProvider for DaemonResourceProvider {
    fn schema(&self, id: &ResourceId) -> Option<ResourceSchema> {
        self.inner.lock().ok()?.store.schema(id).cloned()
    }

    fn snapshot(&self, id: &ResourceId) -> Option<ResourceSnapshot> {
        drop(self.sync());
        let inner = self.inner.lock().ok()?;
        inner.store.snapshot(id).cloned()
    }

    fn list(&self, kind: ResourceKind) -> Vec<ResourceSnapshot> {
        drop(self.sync());
        self.inner
            .lock()
            .map_or_else(|_| Vec::new(), |inner| inner.store.list(kind))
    }

    fn apply(
        &mut self,
        request: &ChangeRequest,
        _idempotency_key: Option<&str>,
    ) -> Result<ChangeOutcome, AccessError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| AccessError::Crypto("resource provider lock poisoned".into()))?;
        self.sync_locked(&mut inner)?;
        let snapshot = inner
            .store
            .snapshot(&request.resource)
            .cloned()
            .ok_or_else(|| AccessError::Invalid("unknown resource".into()))?;
        if snapshot.revision != request.expected_revision {
            return Err(AccessError::Conflict);
        }
        inner
            .store
            .schema(&request.resource)
            .ok_or(AccessError::Denied)?
            .check(request)?;
        match snapshot.kind {
            ResourceKind::Interface => {
                let identity = inner
                    .interfaces
                    .iter()
                    .find(|identity| identity.id == request.resource.as_str())
                    .cloned()
                    .ok_or_else(|| AccessError::Invalid("unknown interface resource".into()))?;
                let new_name = self
                    .state
                    .access_apply_interface(&identity.name, &request.set)
                    .map_err(|error| {
                        AccessError::Invalid(format!("daemon rejected change: {error}"))
                    })?;
                if let Some(entry) = inner
                    .interfaces
                    .iter_mut()
                    .find(|entry| entry.id == identity.id)
                {
                    entry.name = new_name;
                }
                self.persist_identities(&inner.interfaces)?;
            }
            ResourceKind::Radio => {
                self.state
                    .access_apply_radio(&request.set)
                    .map_err(|error| {
                        AccessError::Invalid(format!("daemon rejected change: {error}"))
                    })?;
            }
            ResourceKind::Peer => {
                for (field, value) in &request.set {
                    let valid = match field.as_str() {
                        "petname" | "claimed_name" => value.is_string(),
                        "verified" | "blocked" => value.is_boolean(),
                        _ => false,
                    };
                    if !valid {
                        return Err(AccessError::Invalid(format!(
                            "contact field {field} is unmanaged or has the wrong type"
                        )));
                    }
                }
                let peer = snapshot
                    .desired
                    .get("peer")
                    .and_then(Value::as_str)
                    .ok_or_else(|| AccessError::Invalid("peer resource has no peer".into()))?;
                let contact = self
                    .state
                    .contacts_snapshot()
                    .map_err(access_error)?
                    .into_iter()
                    .find(|record| record.peer == peer)
                    .ok_or(AccessError::Denied)?;
                let petname = request
                    .set
                    .get("petname")
                    .and_then(Value::as_str)
                    .unwrap_or(contact.petname.as_str());
                let claimed_name = request
                    .set
                    .get("claimed_name")
                    .and_then(Value::as_str)
                    .unwrap_or(contact.claimed_name.as_str());
                self.state
                    .upsert_contact(
                        peer,
                        petname,
                        claimed_name,
                        "",
                        now_secs().saturating_mul(1_000),
                    )
                    .map_err(access_error)?;
                if let Some(verified) = request.set.get("verified").and_then(Value::as_bool) {
                    self.state
                        .set_contact_verified(peer, verified)
                        .map_err(access_error)?;
                }
                if let Some(blocked) = request.set.get("blocked").and_then(Value::as_bool) {
                    self.state
                        .set_contact_blocked(peer, blocked)
                        .map_err(access_error)?;
                }
            }
            _ => return Err(AccessError::Denied),
        }
        self.sync_locked(&mut inner)?;
        let updated = inner
            .store
            .snapshot(&request.resource)
            .cloned()
            .ok_or_else(|| AccessError::Invalid("resource disappeared".into()))?;
        let outcome = ChangeOutcome {
            revision: updated.revision,
            snapshot: updated,
            replayed: false,
        };
        Ok(outcome)
    }

    fn store_write_only(
        &mut self,
        id: &ResourceId,
        field: &str,
        value: Vec<u8>,
    ) -> Result<usize, AccessError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| AccessError::Crypto("resource provider lock poisoned".into()))?;
        self.sync_locked(&mut inner)?;
        if inner.store.snapshot(id).is_none() {
            return Err(AccessError::Invalid("unknown resource".into()));
        }
        let length = inner.store.store_write_only(id, field, value.clone())?;
        inner
            .secrets
            .insert((id.as_str().to_owned(), field.to_owned()), value);
        Ok(length)
    }

    fn filtered_changes(
        &self,
        after_sequence: u64,
        visible: &dyn Fn(ResourceKind, &ResourceId) -> bool,
    ) -> WatchResult {
        drop(self.sync());
        let Ok(inner) = self.inner.lock() else {
            return WatchResult::Reset(Vec::new());
        };
        inner
            .store
            .changes_since(after_sequence, |kind, id| visible(kind, id))
    }

    fn sequence(&self) -> u64 {
        drop(self.sync());
        self.inner.lock().map_or(0, |inner| inner.store.sequence())
    }

    fn config_generation(&self) -> Option<u64> {
        self.state.generation().ok()
    }

    fn export_state(&self) -> Option<Vec<net_access::ResourceRecordState>> {
        drop(self.sync());
        self.inner
            .lock()
            .ok()
            .map(|inner| inner.store.export_state())
    }
}

static COMMAND_ORDER: Mutex<()> = Mutex::new(());

type Invitations = Arc<Mutex<Vec<PairingInvitation>>>;

/// Admits a verified invitation. A separate lock lets the access service
/// admit invitations without inverting the pairing lock order.
fn admit(
    invitations: &Invitations,
    invitation: PairingInvitation,
    now: u64,
) -> Result<(), AccessError> {
    let mut held = invitations
        .lock()
        .map_err(|_| AccessError::Crypto("invitation state lock poisoned".into()))?;
    held.retain(|entry| now < entry.expires_at);
    if held.len() >= 128 {
        return Err(AccessError::Invalid("too many remote invitations".into()));
    }
    if held.iter().any(|entry| entry.id == invitation.id) {
        return Err(AccessError::Invalid("duplicate invitation".into()));
    }
    held.push(invitation);
    Ok(())
}

struct RuntimeMeta {
    pairings: PairingRegistry,
    approved_pairings: BTreeMap<[u8; 24], Grant>,
}

/// Durable owner-side access authority and integration service runtime.
pub struct AccessRuntime {
    access_dir: PathBuf,
    owner: PublicKey,
    service: Arc<Mutex<AccessService>>,
    meta: Mutex<RuntimeMeta>,
    invitations: Invitations,
    tls_certificate: Vec<u8>,
    tls_private_key: Vec<u8>,
    tls_fingerprint: [u8; 32],
    this: alloc::sync::Weak<Self>,
    remote: Mutex<Option<RemoteAccessServer>>,
}

impl core::fmt::Debug for AccessRuntime {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("AccessRuntime")
            .field("owner", &self.owner)
            .field("access_dir", &self.access_dir)
            .finish_non_exhaustive()
    }
}

impl AccessRuntime {
    /// Opens or initializes durable access state for a daemon state directory.
    /// The caller supplies the owner authority public key provisioned by the
    /// owner CLI; the owner private key is never needed here.
    ///
    /// # Errors
    ///
    /// Returns state, key, object-store, or provider failure.
    pub fn open(
        state_dir: &Path,
        state: DaemonState,
        owner: PublicKey,
    ) -> Result<Arc<Self>, AccessError> {
        let access_dir = state_dir.join("access");
        fs::create_dir_all(&access_dir).map_err(access_error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            drop(fs::set_permissions(
                &access_dir,
                fs::Permissions::from_mode(0o700),
            ));
        }
        let owner_path = access_dir.join(ACCESS_OWNER_FILE);
        match read_public(&owner_path)? {
            Some(existing) if existing != owner => return Err(AccessError::Authentication),
            Some(_) => {}
            None => write_public(&owner_path, &owner)?,
        }
        let key_path = access_dir.join(ACCESS_SERVER_KEY_FILE);
        let signer = if key_path.exists() {
            KeyPair::decode_secret(&fs::read(&key_path).map_err(access_error)?)?
        } else {
            let generated = KeyPair::generate()?;
            write_private(&key_path, &generated.encode_secret()?)?;
            generated
        };
        let cert_path = access_dir.join("remote-tls.cert.der");
        let key_path = access_dir.join("remote-tls.key.der");
        let (tls_certificate, tls_private_key) = if cert_path.exists() && key_path.exists() {
            (
                fs::read(&cert_path).map_err(access_error)?,
                fs::read(&key_path).map_err(access_error)?,
            )
        } else {
            let certified = rcgen::generate_simple_self_signed(vec![String::from(
                net_access::remote::tls_server_name(),
            )])
            .map_err(|error| AccessError::Invalid(error.to_string()))?;
            let certificate = certified.cert.der().to_vec();
            let private_key = certified.signing_key.serialize_der();
            write_private(&cert_path, &certificate)?;
            write_private(&key_path, &private_key)?;
            (certificate, private_key)
        };
        let tls_fingerprint = net_access::remote::certificate_fingerprint(&tls_certificate)?;
        let state_file = net_access::StateFile::new(access_dir.join(ACCESS_STATE_FILE));
        let services_path = access_dir.join(ACCESS_SERVICES_FILE);
        let server = signer.public_key();
        let store = net_access::store::RedbStore::open(&access_dir.join(ACCESS_STORE_DIR))?;
        let mut dropped = 0;
        let service =
            AccessService::open_store(owner.clone(), signer, Box::new(store), now_secs(), || {
                let mut legacy = net_access::protocol::LegacyState::default();
                if state_file.path().exists() {
                    let (snapshot, skipped) = state_file.read_for_migration(&server)?;
                    legacy.snapshot = Some(snapshot);
                    dropped = skipped;
                }
                if services_path.exists() {
                    let map: BTreeMap<String, Vec<u8>> =
                        serde_json::from_slice(&fs::read(&services_path).map_err(access_error)?)?;
                    for (mailbox, encoded) in map {
                        let key = net_access::EncryptionKeyPair::decode_secret(&encoded)?;
                        legacy.service_keys.push((mailbox, key));
                    }
                }
                Ok(legacy)
            })?;
        // The store now owns this state. Keep old public state aside and do
        // not leave a second copy of private service keys.
        if state_file.path().exists() {
            fs::rename(state_file.path(), access_dir.join("state.json.migrated"))
                .map_err(access_error)?;
        }
        if services_path.exists() {
            fs::remove_file(&services_path).map_err(access_error)?;
        }
        let provider =
            DaemonResourceProvider::open(state.clone(), &access_dir, service.resource_records())?;
        let mut service = service.with_resource_provider(Box::new(provider));
        service.reconcile_intent()?;
        let endpoint = state.mesh_local_endpoint().ok().flatten();
        let (port, resources, radio) = state.access_delivery_parts();
        service.set_route_limit(
            endpoint.map(|endpoint| endpoint.to_string()),
            crate::access_delivery::route_limit(Arc::clone(&port), radio),
        );
        let invitations = Invitations::default();
        let admitted = Arc::clone(&invitations);
        service.set_invitation_admission(move |invitation, now| admit(&admitted, invitation, now));
        let runtime = Arc::new_cyclic(|this| Self {
            invitations,
            this: alloc::sync::Weak::clone(this),
            access_dir,
            owner,
            service: Arc::new(Mutex::new(service)),
            meta: Mutex::new(RuntimeMeta {
                pairings: PairingRegistry::default(),
                approved_pairings: BTreeMap::new(),
            }),
            tls_certificate,
            tls_private_key,
            tls_fingerprint,
            remote: Mutex::new(None),
        });
        runtime.save()?;
        if dropped > 0 {
            runtime.audit(
                "state.migrate",
                "node",
                "success",
                &format!("{dropped} v1 objects retired"),
            )?;
        }
        runtime.restore_remote();
        runtime.start_background(
            port,
            resources,
            state.access_catalogs(),
            state.access_routes(),
        );
        state.authz_attach_access(&runtime);
        Ok(runtime)
    }

    /// Restores the listener the owner enabled. An address that is not
    /// available yet leaves the daemon running with the listener off.
    fn restore_remote(self: &Arc<Self>) {
        let Ok(Some(listen)) = self.with_service(|service| Ok(service.remote_setting())) else {
            return;
        };
        let listen = listen.to_string();
        let outcome = if self.enable_remote(&listen).is_ok() {
            "success"
        } else {
            "failure"
        };
        drop(self.audit("remote.restore", "node", outcome, &listen));
    }

    fn start_background(
        self: &Arc<Self>,
        port: Arc<crate::mesh_link::AccessPort>,
        resources: Arc<Mutex<crate::resource::ResourceRuntime>>,
        catalogs: crate::access_delivery::CatalogParts,
        routes: crate::access_delivery::RouteParts,
    ) {
        let weak = Arc::downgrade(self);
        let mut delivery =
            crate::access_delivery::Delivery::new(port, resources, &self.service, catalogs, routes);
        let _spawned = std::thread::Builder::new()
            .name(String::from("ql-access-delivery"))
            .spawn(move || {
                let mut collected = now_secs();
                loop {
                    delivery.step();
                    let Some(runtime) = weak.upgrade() else {
                        break;
                    };
                    let now = now_secs();
                    if now >= collected.saturating_add(GC_INTERVAL_SECS) {
                        collected = now;
                        if let Ok(mut service) = runtime.service.lock() {
                            drop(service.collect_garbage(now));
                        }
                    }
                }
            });
    }

    /// Runs `action` against the access service while holding its lock.
    pub fn with_service<T>(
        &self,
        action: impl FnOnce(&mut AccessService) -> Result<T, AccessError>,
    ) -> Result<T, AccessError> {
        let mut service = self
            .service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
        action(&mut service)
    }

    /// Applies an owner-signed command and records it in the audit log.
    pub fn apply_command(
        &self,
        command: &net_access::command::SignedCommand,
    ) -> Result<u64, AccessError> {
        let action = command.inspect()?.action;
        // Hold this across the commit so listener changes follow sequence order.
        let _order = COMMAND_ORDER
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let net_access::command::OwnerCommand::SetRemote { listen: Some(_) } = action
            && self.remote_listen_addr()?.is_some()
        {
            command.verify(&self.owner, &self.service_key()?, now_secs())?;
            return Err(AccessError::Invalid(
                "remote listener is already enabled".into(),
            ));
        }
        let sequence = self.with_service(|service| service.apply_command(command, now_secs()))?;
        if let net_access::command::OwnerCommand::SetRemote { listen } = action {
            match listen {
                Some(listen) => self
                    .this
                    .upgrade()
                    .ok_or(AccessError::Denied)?
                    .enable_remote(&listen)
                    .map(drop)
                    .or_else(|error| {
                        // A refused address must not start later unasked.
                        self.with_service(AccessService::forget_remote_setting)?;
                        Err(error)
                    })?,
                None => self.disable_remote()?,
            }
        }
        self.audit("command.apply", "node", "success", &sequence.to_string())?;
        Ok(sequence)
    }

    /// Returns the shared protocol service.
    #[must_use]
    pub fn service(&self) -> Arc<Mutex<AccessService>> {
        Arc::clone(&self.service)
    }

    /// Returns the pinned owner authority public key.
    #[must_use]
    pub const fn owner(&self) -> &PublicKey {
        &self.owner
    }

    /// Returns the pinned integration service public key.
    ///
    /// # Errors
    ///
    /// Returns a lock error if the service mutex is poisoned.
    pub fn service_key(&self) -> Result<PublicKey, AccessError> {
        self.service
            .lock()
            .map(|service| service.server_key())
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))
    }

    /// Persists complete signed access state after a committed mutation.
    ///
    /// # Errors
    ///
    /// Returns a lock, signing, or I/O error.
    pub fn save(&self) -> Result<(), AccessError> {
        self.service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .persist_state()
    }

    /// Registers an owner-signed grant and persists it before returning.
    ///
    /// # Errors
    ///
    /// Returns verification, replay, or persistence failure.
    pub fn register_grant(&self, grant: Grant, now: u64) -> Result<GrantId, AccessError> {
        let id = self
            .service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .register_grant(grant, now)?;
        self.save()?;
        self.audit("grant.register", id.as_str(), "success", "")?;
        Ok(id)
    }

    /// Applies an owner-signed monotonic revocation epoch and persists it.
    ///
    /// # Errors
    ///
    /// Returns signature, stale-epoch, or persistence failure.
    pub fn apply_revocation_epoch(
        &self,
        record: &RevocationEpoch,
        now: u64,
    ) -> Result<u64, AccessError> {
        let epoch = self
            .service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .apply_revocation_epoch(record, now)?;
        self.save()?;
        self.audit("revocation.epoch", &epoch.to_string(), "success", "")?;
        Ok(epoch)
    }

    /// Submits an unauthenticated pairing request for owner review.
    ///
    /// # Errors
    ///
    /// Returns validation, queue capacity, or lock failure.
    pub fn submit_pairing(
        &self,
        request: &PairingRequest,
        now: u64,
    ) -> Result<PendingPairing, AccessError> {
        let pending = self
            .meta
            .lock()
            .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?
            .pairings
            .submit(&self.owner, request, now, 300)?;
        self.audit(
            "pairing.submit",
            &request.label,
            "pending",
            &pending.ceremony.authenticating_string,
        )?;
        Ok(pending)
    }

    /// Lists unexpired pairing requests.
    ///
    /// # Errors
    ///
    /// Returns a lock error if pairing state is poisoned.
    pub fn pending_pairings(&self, now: u64) -> Result<Vec<PendingPairing>, AccessError> {
        let mut meta = self
            .meta
            .lock()
            .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?;
        Ok(meta.pairings.list(now).to_vec())
    }

    /// Denies a pending request without issuing any authority.
    ///
    /// # Errors
    ///
    /// Returns unknown/expired or lock failure.
    pub fn deny_pairing(&self, id: &[u8; 24], now: u64) -> Result<(), AccessError> {
        self.meta
            .lock()
            .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?
            .pairings
            .deny(id, now)?;
        self.audit(
            "pairing.deny",
            &net_access::key::hex_bytes_for_platform(id),
            "denied",
            "",
        )?;
        Ok(())
    }

    /// Completes one pending request with an owner-CLI-signed approval. The
    /// daemon verifies the owner signature and exact service-key binding.
    ///
    /// # Errors
    ///
    /// Returns transcript, signature, expiry, grant, or persistence failure.
    pub fn complete_pairing(
        &self,
        id: &[u8; 24],
        approval: &PairingApproval,
        now: u64,
    ) -> Result<GrantId, AccessError> {
        let service_key = self.service_key()?;
        {
            let mut meta = self
                .meta
                .lock()
                .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?;
            let grant_id =
                meta.pairings
                    .complete_signed(id, approval, &self.owner, &service_key, now)?;
            meta.approved_pairings.insert(*id, approval.grant.clone());
            if meta.approved_pairings.len() > MAX_ACCESS_GRANTS {
                meta.approved_pairings.clear();
            }
            self.service
                .lock()
                .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
                .register_grant(approval.grant.clone(), now)?;
            grant_id
        };
        self.save()?;
        self.audit(
            "pairing.approve",
            &net_access::key::hex_bytes_for_platform(id),
            "success",
            "",
        )?;
        approval.grant.id()
    }

    /// Returns the owner-signed grant for a completed pairing so the waiting
    /// client can verify and install it.
    ///
    /// # Errors
    ///
    /// Returns unknown, expired, or lock failure.
    pub fn completed_pairing(&self, id: &[u8; 24], now: u64) -> Result<Grant, AccessError> {
        let meta = self
            .meta
            .lock()
            .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?;
        let grant = meta
            .approved_pairings
            .get(id)
            .cloned()
            .ok_or_else(|| AccessError::Invalid("pairing is not approved".into()))?;
        if now >= grant.body.expires_at {
            return Err(AccessError::Expired);
        }
        Ok(grant)
    }

    /// Registers an owner-signed remote pairing invitation on this node.
    ///
    /// # Errors
    ///
    /// Returns authentication, expiry, capacity, or lock failure.
    pub fn register_invitation(
        &self,
        invitation: PairingInvitation,
        now: u64,
    ) -> Result<(), AccessError> {
        invitation.verify(&self.owner, now)?;
        admit(&self.invitations, invitation, now)
    }

    /// Verifies and consumes a registered invitation using its admission
    /// secret. The secret is compared in constant time.
    ///
    /// # Errors
    ///
    /// Returns authentication, expiry, or replay failure.
    pub fn admit_invitation(
        &self,
        invitation: &PairingInvitation,
        secret: &[u8; 32],
        now: u64,
    ) -> Result<(), AccessError> {
        invitation.verify(&self.owner, now)?;
        let mut held = self
            .invitations
            .lock()
            .map_err(|_| AccessError::Crypto("invitation state lock poisoned".into()))?;
        held.retain(|entry| now < entry.expires_at);
        let index = held
            .iter()
            .position(|entry| entry.id == invitation.id && *entry == *invitation)
            .ok_or(AccessError::Authentication)?;
        let expected = held
            .get(index)
            .map(|entry| entry.secret)
            .ok_or(AccessError::Authentication)?;
        let mut difference = 0_u8;
        for (left, right) in expected.iter().zip(secret.iter()) {
            difference |= left ^ right;
        }
        if difference != 0 {
            return Err(AccessError::Authentication);
        }
        let invitation = held.remove(index);
        drop(invitation);
        self.audit("invitation.admit", "remote", "success", "")?;
        Ok(())
    }

    /// Returns non-secret active invitation metadata.
    ///
    /// # Errors
    ///
    /// Returns a lock error if pairing state is poisoned.
    pub fn list_invitations(
        &self,
        now: u64,
    ) -> Result<Vec<net_access::InvitationSummary>, AccessError> {
        let mut held = self
            .invitations
            .lock()
            .map_err(|_| AccessError::Crypto("invitation state lock poisoned".into()))?;
        held.retain(|entry| now < entry.expires_at);
        Ok(held
            .iter()
            .map(|entry| net_access::InvitationSummary {
                id: entry.id,
                endpoint: entry.endpoint.clone(),
                expires_at: entry.expires_at,
            })
            .collect())
    }

    /// Returns the current revocation epoch.
    ///
    /// # Errors
    ///
    /// Returns a lock error if the access service mutex is poisoned.
    pub fn revocation_epoch(&self) -> Result<u64, AccessError> {
        self.service
            .lock()
            .map(|service| service.revocation_epoch())
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))
    }

    /// Exports the public durable state snapshot.
    ///
    /// # Errors
    ///
    /// Returns snapshot or lock failure.
    pub fn snapshot(&self) -> Result<net_access::AccessSnapshot, AccessError> {
        self.service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .snapshot()
    }

    /// Enrolls an owner-signed node-held service encryption key. The private
    /// KEM key is stored only in a mode-0600 daemon file and used to decrypt
    /// service-terminated objects before authenticated delivery.
    ///
    /// # Errors
    ///
    /// Returns owner signature, key/public mismatch, storage, or install error.
    pub fn enroll_service(
        &self,
        enrollment: &net_access::ServiceEnrollment,
        private_key: &[u8],
        _now: u64,
    ) -> Result<net_access::ServicePublic, AccessError> {
        enrollment.verify(&self.owner)?;
        let key = net_access::EncryptionKeyPair::decode_secret(private_key)?;
        if key.public_key()? != enrollment.public_key {
            return Err(AccessError::Authentication);
        }
        self.service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?
            .install_service_key(enrollment.mailbox.clone(), key)?;
        self.audit(
            "service.enroll",
            &enrollment.mailbox,
            "success",
            &enrollment.public_key.key_id()?,
        )?;
        Ok(net_access::ServicePublic {
            mailbox: enrollment.mailbox.clone(),
            public_key: enrollment.public_key.clone(),
            key_id: enrollment.public_key.key_id()?,
        })
    }

    /// Lists operations awaiting an owner decision.
    pub fn pending_operations(
        &self,
        now: u64,
    ) -> Result<Vec<net_access::presence::PendingOperation>, AccessError> {
        self.with_service(|service| Ok(service.pending_operations(now)))
    }

    /// Applies one owner-signed decision.
    pub fn decide_operation(
        &self,
        decision: net_access::presence::OperationDecision,
        now: u64,
    ) -> Result<net_access::presence::OperationStatus, AccessError> {
        use net_access::presence::{OperationState, OperationSummary};
        let settled = self.with_service(|service| service.decide(decision, now));
        let result = match &settled {
            Ok(status) if matches!(status.status, OperationState::Failed { .. }) => "failed",
            Ok(_) => "success",
            Err(_) => "rejected",
        };
        let detail = settled.as_ref().map_or_else(
            |_| String::new(),
            |status| {
                let summary = OperationSummary::of(status);
                format!("{} {} {:?}", summary.operation, summary.id, summary.stage)
            },
        );
        self.audit("operation.decide", "owner", result, &detail)?;
        settled
    }

    /// Publishes a directory with optional owner consent for enrollment.
    pub fn publish_consented_directory(
        &self,
        mailbox: &str,
        directory: &net_access::DeviceDirectory,
        binding: Option<&net_access::DirectoryBinding>,
        consent: Option<&net_access::presence::DirectoryConsent>,
    ) -> Result<u64, AccessError> {
        let version = self.with_service(|service| {
            service.publish_directory_consented(mailbox, directory, binding, consent)
        })?;
        self.audit(
            "directory.publish",
            mailbox,
            "success",
            &version.to_string(),
        )?;
        Ok(version)
    }

    /// Publishes a signed device directory through the local owner endpoint
    /// after verifying its identity signature and monotonic version. The
    /// first binding of a mailbox requires an owner-signed `binding`.
    ///
    /// # Errors
    ///
    /// Returns signature, stale-version, identity, lock, or storage failure.
    pub fn publish_device_directory(
        &self,
        mailbox: &str,
        directory: &net_access::DeviceDirectory,
        binding: Option<&net_access::DirectoryBinding>,
    ) -> Result<u64, AccessError> {
        self.publish_consented_directory(mailbox, directory, binding, None)
    }

    /// Lists node-enrolled service mailboxes and public encryption keys.
    ///
    /// # Errors
    ///
    /// Returns a lock error if the service mutex is poisoned.
    pub fn list_services(&self) -> Result<Vec<net_access::ServicePublic>, AccessError> {
        let service = self
            .service
            .lock()
            .map_err(|_| AccessError::Crypto("access service lock poisoned".into()))?;
        service
            .service_public_keys()
            .into_iter()
            .map(|(mailbox, public_key)| {
                let key_id = public_key.key_id()?;
                Ok(net_access::ServicePublic {
                    mailbox,
                    public_key,
                    key_id,
                })
            })
            .collect()
    }

    /// Returns the DER certificate pinned by remote invitations.
    #[must_use]
    pub fn tls_certificate(&self) -> &[u8] {
        self.tls_certificate.as_slice()
    }

    /// Returns the remote certificate TLS pin.
    #[must_use]
    pub const fn tls_fingerprint(&self) -> [u8; 32] {
        self.tls_fingerprint
    }

    /// Explicitly enables the remote QUIC listener on one address. It is off
    /// by default and is never enabled automatically for headless nodes.
    ///
    /// # Errors
    ///
    /// Returns address, TLS, bind, or already-enabled failure.
    pub fn enable_remote(
        self: &Arc<Self>,
        listen: &str,
    ) -> Result<std::net::SocketAddr, AccessError> {
        let address: std::net::SocketAddr = listen
            .parse()
            .map_err(|_| AccessError::Invalid("remote listen address is invalid".into()))?;
        let mut guard = self
            .remote
            .lock()
            .map_err(|_| AccessError::Crypto("remote listener lock poisoned".into()))?;
        if guard.is_some() {
            return Err(AccessError::Invalid(
                "remote listener is already enabled".into(),
            ));
        }
        let pairing: Arc<dyn RemotePairingHandler> =
            Arc::new(WeakPairing(alloc::sync::Weak::clone(&self.this)));
        let server = RemoteAccessServer::bind(
            address,
            self.tls_certificate.clone(),
            self.tls_private_key.clone(),
            Arc::clone(&self.service),
            pairing,
        )?;
        let local = server.local_addr();
        *guard = Some(server);
        Ok(local)
    }

    /// Disables the remote listener and stops accepting connections.
    ///
    /// # Errors
    ///
    /// Returns a lock error if listener state is poisoned.
    pub fn disable_remote(&self) -> Result<(), AccessError> {
        let server = self
            .remote
            .lock()
            .map_err(|_| AccessError::Crypto("remote listener lock poisoned".into()))?
            .take();
        if let Some(server) = server {
            server.stop();
        }
        Ok(())
    }

    /// Returns the bound remote address when explicitly enabled.
    ///
    /// # Errors
    ///
    /// Returns a lock error if listener state is poisoned.
    pub fn remote_listen_addr(&self) -> Result<Option<std::net::SocketAddr>, AccessError> {
        Ok(self
            .remote
            .lock()
            .map_err(|_| AccessError::Crypto("remote listener lock poisoned".into()))?
            .as_ref()
            .map(RemoteAccessServer::local_addr))
    }

    /// Binds the production local control socket with descriptor handoff.
    ///
    /// # Errors
    ///
    /// Returns bind failure.
    pub fn bind_local_server(&self) -> Result<LocalHandoffServer, AccessError> {
        LocalHandoffServer::bind(
            self.access_dir.join(ACCESS_CONTROL_NAME),
            Arc::clone(&self.service),
        )
    }

    /// Returns the local control socket path.
    #[must_use]
    pub fn local_control_path(&self) -> PathBuf {
        self.access_dir.join(ACCESS_CONTROL_NAME)
    }

    /// Appends one non-secret audit record.
    fn audit(
        &self,
        action: &str,
        actor: &str,
        outcome: &str,
        detail: &str,
    ) -> Result<(), AccessError> {
        let line = json!({
            "at": now_secs(),
            "action": action,
            "actor": actor,
            "outcome": outcome,
            "detail": detail,
        });
        let mut options = OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            options.mode(0o600);
        }
        let mut file = options
            .open(self.access_dir.join(ACCESS_AUDIT_FILE))
            .map_err(access_error)?;
        writeln!(file, "{line}").map_err(access_error)?;
        file.flush().map_err(access_error)
    }
}

/// Keeps the remote listener from holding its own runtime alive.
struct WeakPairing(alloc::sync::Weak<AccessRuntime>);

impl RemotePairingHandler for WeakPairing {
    fn submit_remote_pairing(
        &self,
        invitation: &PairingInvitation,
        secret: &[u8; 32],
        request: &PairingRequest,
    ) -> Result<PendingPairing, AccessError> {
        self.0
            .upgrade()
            .ok_or(AccessError::Expired)?
            .submit_remote_pairing(invitation, secret, request)
    }

    fn poll_remote_pairing(&self, id: &[u8; 24]) -> Result<Option<Grant>, AccessError> {
        self.0
            .upgrade()
            .ok_or(AccessError::Expired)?
            .poll_remote_pairing(id)
    }
}

impl RemotePairingHandler for AccessRuntime {
    fn submit_remote_pairing(
        &self,
        invitation: &PairingInvitation,
        secret: &[u8; 32],
        request: &PairingRequest,
    ) -> Result<PendingPairing, AccessError> {
        let now = now_secs();
        self.admit_invitation(invitation, secret, now)?;
        self.submit_pairing(request, now)
    }

    fn poll_remote_pairing(&self, id: &[u8; 24]) -> Result<Option<Grant>, AccessError> {
        let now = now_secs();
        if let Ok(grant) = self.completed_pairing(id, now) {
            return Ok(Some(grant));
        }
        let mut pending = self
            .meta
            .lock()
            .map_err(|_| AccessError::Crypto("pairing state lock poisoned".into()))?;
        if pending
            .pairings
            .list(now)
            .iter()
            .any(|entry| entry.id == *id)
        {
            return Ok(None);
        }
        Err(AccessError::Expired)
    }
}

impl Drop for AccessRuntime {
    fn drop(&mut self) {
        // Connection threads may outlive the daemon briefly; release the
        // database so a successor in this process can open it.
        if let Ok(mut service) = self.service.lock() {
            service.close_store();
        }
        // Give just-closed connections a moment to release daemon state too.
        if let Ok(remote) = self.remote.get_mut() {
            drop(remote.take());
        }
        for _ in 0..60 {
            if Arc::strong_count(&self.service) == 1 {
                break;
            }
            std::thread::sleep(core::time::Duration::from_millis(5));
        }
    }
}
