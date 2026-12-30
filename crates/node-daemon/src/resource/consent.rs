// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Consent-gated user transfers: pending offers, cancellation, retries,
//! quarantine, verification, and durable completion.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::redundant_pub_crate,
    clippy::shadow_same,
    clippy::wildcard_imports,
    unused_qualifications,
    reason = "consent state machine shares the resource runtime's internals"
)]

use std::fs::OpenOptions;
use std::sync::{Arc, Mutex, PoisonError};

use net_resource::{
    EndReason, MAX_MISSING_REQUEST_INDICES, OfferDescriptor, ResourceChunk, TransferPurpose,
    TransferRef,
};

use super::*;
use crate::workspace::ContactStore;

/// Directory holding received bytes that no read path serves.
pub const RESOURCE_QUARANTINE_DIR: &str = "resource-quarantine";
/// Directory holding outgoing and verified transfer bytes.
pub const RESOURCE_STORE_DIR: &str = "resource-store";
/// Largest user transfer, matching 65,536 chunks of 128 bytes.
pub const MAX_TRANSFER_BYTES: u64 = 8 * 1024 * 1024;
/// Active incoming offers accepted from one peer.
pub const MAX_OFFERS_PER_PEER: usize = 8;
/// Active incoming offers accepted overall.
pub const MAX_OFFERS: usize = 32;
/// Active outgoing transfers.
pub const MAX_SENDS: usize = 32;
const MAX_ACTIVE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_HISTORY: usize = 1024;
const MAX_NOTICES: usize = 256;
const MAX_NOTICE_ATTEMPTS: u32 = 2100;
const MAX_RETAINED: usize = 16;
const MAX_RETAINED_BYTES: u64 = 32 * 1024 * 1024;
const MAX_QUEUED_FRAMES: usize = 4096;
const MIN_CHUNK: u16 = 64;
const OFFER_RETRY_MS: u64 = 1_500;
const OFFER_RETRY_MAX_MS: u64 = 60_000;
const REQUEST_RETRY_MS: u64 = 1_500;
const REQUEST_RETRY_MAX_MS: u64 = 20_000;
const NOTICE_RETRY_MS: u64 = 1_000;
const NOTICE_RETRY_MAX_MS: u64 = 300_000;
const FLUSH_CHUNKS: usize = 256;

/// Lifecycle of one user transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferState {
    /// Waiting for the receiver's decision.
    Pending,
    /// Accepted; bytes are moving.
    Active,
    /// Received into quarantine and awaiting verification and storage.
    Verifying,
    /// Verified and stored durably.
    Complete,
    /// Refused by the receiver.
    Declined,
    /// Cancelled by either side.
    Cancelled,
    /// Verification or storage failed.
    Failed,
    /// Nobody decided in time.
    Expired,
}

impl TransferState {
    /// Whether the transfer can still change.
    #[must_use]
    pub const fn live(self) -> bool {
        matches!(self, Self::Pending | Self::Active | Self::Verifying)
    }

    /// Stable lowercase name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Active => "active",
            Self::Verifying => "verifying",
            Self::Complete => "complete",
            Self::Declined => "declined",
            Self::Cancelled => "cancelled",
            Self::Failed => "failed",
            Self::Expired => "expired",
        }
    }
}

/// Durable description of one user transfer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TransferRecord {
    /// Local identifier.
    pub id: String,
    /// Content-derived resource identifier.
    pub resource_id: String,
    /// Authenticated peer endpoint.
    pub peer: String,
    /// Whether this node receives.
    pub incoming: bool,
    /// Current state.
    pub state: TransferState,
    /// File name.
    pub name: String,
    /// MIME type.
    pub mime: String,
    /// Transfer purpose.
    pub purpose: String,
    /// Message the sender associated with the transfer.
    pub message_id: String,
    /// Total bytes.
    pub size: u64,
    /// SHA-384 digest in hex.
    pub digest: String,
    /// `unverified`, `verified`, or `failed`.
    pub verification: String,
    /// Why the transfer ended early.
    pub reason: String,
    /// Whether the peer ended the transfer.
    pub ended_by_peer: bool,
    /// Creation time in wall milliseconds.
    pub created_ms: u64,
    /// Last state change in wall milliseconds.
    pub updated_ms: u64,
    /// Bytes moved so far.
    #[serde(default)]
    pub progress: u64,
    /// Opaque consumer metadata.
    #[serde(default)]
    pub meta: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    record: TransferRecord,
    offer: String,
    wire: String,
    #[serde(default)]
    legacy: bool,
    #[serde(default)]
    retained: bool,
    #[serde(default)]
    seq: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Notice {
    peer: String,
    resource: String,
    wire: String,
    reason: u8,
    #[serde(default)]
    attempts: u32,
    #[serde(skip)]
    due: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct Document {
    #[serde(default)]
    version: u32,
    #[serde(skip_deserializing)]
    incoming: Vec<serde_json::Value>,
    #[serde(default)]
    seq: u64,
    #[serde(default)]
    transfers: Vec<Stored>,
    #[serde(default)]
    notices: Vec<Notice>,
}

#[derive(Debug, Clone)]
struct Entry {
    stored: Stored,
    peer: EndpointId,
    offer: ResourceOffer,
    target: TransferRef,
    sender: Option<ResourceSender>,
    receiver: Option<ResourceReceiver>,
    staged: Option<Vec<u8>>,
    requested: BTreeSet<u32>,
    unflushed: Vec<u8>,
    unflushed_chunks: usize,
    due: u64,
    backoff: u64,
    heard: bool,
    taken: bool,
}

impl Entry {
    fn state(&self) -> TransferState {
        self.stored.record.state
    }

    fn offer_frame(&self) -> ResourceFrame {
        let record = &self.stored.record;
        ResourceFrame::DescribedOffer {
            offer: self.offer.clone(),
            descriptor: OfferDescriptor {
                transfer: self.target.transfer,
                purpose: TransferPurpose::parse(&record.purpose).unwrap_or_default(),
                name: record.name.clone(),
                mime: record.mime.clone(),
                message_id: record.message_id.clone(),
            },
        }
    }

    fn view(&self) -> TransferRecord {
        let mut record = self.stored.record.clone();
        record.progress = match self.state() {
            TransferState::Complete | TransferState::Verifying => record.size,
            TransferState::Active => {
                if let Some(receiver) = &self.receiver {
                    receiver.bytes_received()
                } else if let Some(sender) = &self.sender {
                    (sender.acknowledged_count() as u64 * u64::from(self.offer.chunk_size))
                        .min(record.size)
                } else {
                    0
                }
            }
            _ => 0,
        };
        record
    }

    fn arm(&mut self, now: u64, base: u64) {
        self.backoff = base;
        self.due = now + base;
    }

    fn back_off(&mut self, now: u64, base: u64, max: u64) {
        self.backoff = (self.backoff.max(base / 2) * 2).clamp(base, max);
        self.due = now + self.backoff;
    }

    fn request(&mut self) -> Option<ResourceFrame> {
        let receiver = self.receiver.as_ref()?;
        let indices = receiver.missing_batch(MAX_MISSING_REQUEST_INDICES);
        if indices.is_empty() {
            return None;
        }
        self.requested = indices.iter().copied().collect();
        Some(ResourceFrame::RequestMissing {
            id: self.offer.id,
            indices,
        })
    }

    fn release(&mut self) {
        self.sender = None;
        self.receiver = None;
        self.staged = None;
        self.requested.clear();
        self.unflushed = Vec::new();
        self.unflushed_chunks = 0;
        self.taken = false;
    }
}

/// Consent-gated transfers owned by the resource runtime.
#[derive(Debug, Clone)]
pub(super) struct Consent {
    dir: Option<PathBuf>,
    pub(super) state_byte_limit: u64,
    entries: BTreeMap<String, Entry>,
    notices: Vec<Notice>,
    seq: u64,
    now: u64,
    wall: u64,
    consumer: bool,
    contacts: Option<Arc<Mutex<ContactStore>>>,
    revision: u64,
    /// Retained bytes for runtimes without a state directory.
    memory: BTreeMap<String, Vec<u8>>,
}

impl Default for Consent {
    fn default() -> Self {
        Self {
            dir: None,
            state_byte_limit: MAX_RESOURCE_STATE_BYTES,
            entries: BTreeMap::new(),
            notices: Vec::new(),
            seq: 0,
            now: 0,
            wall: 0,
            consumer: false,
            contacts: None,
            revision: 0,
            memory: BTreeMap::new(),
        }
    }
}

fn fail(_: impl core::fmt::Debug) -> ResourceError {
    ResourceError::InvalidEncoding("resource persistence failed")
}

fn parse_id(text: &str) -> Option<ResourceId> {
    let bytes: [u8; 16] = decode_hex(text).ok()?.try_into().ok()?;
    Some(ResourceId::from_bytes(bytes))
}

fn parse_peer(text: &str) -> Option<EndpointId> {
    let bytes: [u8; 16] = decode_hex(text).ok()?.try_into().ok()?;
    Some(EndpointId::from_bytes(bytes))
}

fn fresh_id() -> Result<ResourceId, ResourceError> {
    net_crypto::random_array::<16>()
        .map(ResourceId::from_bytes)
        .map_err(|_| ResourceError::InvalidEncoding("randomness unavailable"))
}

fn reason_code(reason: EndReason) -> u8 {
    match reason {
        EndReason::User => 0,
        EndReason::Expired => 1,
        EndReason::Verification => 2,
        EndReason::Storage => 3,
        EndReason::Unknown => 4,
    }
}

fn reason_of(code: u8) -> EndReason {
    match code {
        1 => EndReason::Expired,
        2 => EndReason::Verification,
        3 => EndReason::Storage,
        4 => EndReason::Unknown,
        _ => EndReason::User,
    }
}

fn end_state(reason: EndReason, declined: bool) -> TransferState {
    match reason {
        EndReason::Expired => TransferState::Expired,
        EndReason::Verification | EndReason::Storage | EndReason::Unknown => TransferState::Failed,
        EndReason::User if declined => TransferState::Declined,
        EndReason::User => TransferState::Cancelled,
    }
}

fn private_options() -> OpenOptions {
    let mut options = OpenOptions::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    options.write(true);
    options
}

fn write_durable(path: &Path, bytes: &[u8]) -> Result<(), ResourceError> {
    let parent = path.parent().ok_or_else(|| fail("path"))?;
    fs::create_dir_all(parent).map_err(fail)?;
    let temp = path.with_extension("tmp");
    let mut file = private_options()
        .create(true)
        .truncate(true)
        .open(&temp)
        .map_err(fail)?;
    file.write_all(bytes).map_err(fail)?;
    file.sync_all().map_err(fail)?;
    drop(file);
    replace_state_file(&temp, path).map_err(fail)?;
    #[cfg(unix)]
    if let Ok(dir) = File::open(parent) {
        drop(dir.sync_all());
    }
    Ok(())
}

fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_TRANSFER_BYTES * 2 {
        return None;
    }
    fs::read(path).ok()
}

fn log_record(out: &mut Vec<u8>, index: u32, data: &[u8]) {
    out.extend_from_slice(&index.to_be_bytes());
    out.extend_from_slice(&(data.len() as u16).to_be_bytes());
    out.extend_from_slice(data);
}

fn replay_log(receiver: &mut ResourceReceiver, mut bytes: &[u8]) {
    let id = receiver.offer().id;
    while bytes.len() >= 6 {
        let index = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let len = usize::from(u16::from_be_bytes([bytes[4], bytes[5]]));
        let Some(data) = bytes.get(6..6 + len) else {
            break;
        };
        let chunk = ResourceChunk {
            id,
            index,
            data: data.to_vec(),
        };
        if receiver.accept_owned_chunk(chunk).is_err() {
            break;
        }
        bytes = &bytes[6 + len..];
    }
}

impl Consent {
    fn quarantine(&self, id: &str, ext: &str) -> Option<PathBuf> {
        Some(
            self.dir
                .as_ref()?
                .join(RESOURCE_QUARANTINE_DIR)
                .join(format!("{id}.{ext}")),
        )
    }

    fn stored_path(&self, id: &str) -> Option<PathBuf> {
        Some(self.dir.as_ref()?.join(RESOURCE_STORE_DIR).join(id))
    }

    fn put(&mut self, id: &str, bytes: &[u8]) -> Result<(), ResourceError> {
        if let Some(path) = self.stored_path(id) {
            write_durable(&path, bytes)
        } else {
            self.memory.insert(id.to_owned(), bytes.to_vec());
            Ok(())
        }
    }

    fn get(&self, id: &str) -> Option<Vec<u8>> {
        match self.stored_path(id) {
            Some(path) => read_bounded(&path),
            None => self.memory.get(id).cloned(),
        }
    }

    fn discard(&mut self, id: &str) {
        self.memory.remove(id);
        if let Some(path) = self.stored_path(id) {
            drop(fs::remove_file(path));
        }
        self.clear_quarantine(id);
    }

    fn clear_quarantine(&self, id: &str) {
        for ext in ["log", "staged"] {
            if let Some(path) = self.quarantine(id, ext) {
                drop(fs::remove_file(path));
            }
        }
    }

    fn blocked(&self, peer: EndpointId) -> bool {
        self.contacts.as_ref().is_some_and(|contacts| {
            contacts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_blocked(&peer.to_string())
        })
    }

    fn save(&mut self) -> Result<(), ResourceError> {
        let Some(dir) = &self.dir else {
            self.revision += 1;
            return Ok(());
        };
        let document = Document {
            version: RESOURCE_STATE_VERSION,
            incoming: Vec::new(),
            seq: self.seq,
            transfers: self.entries.values().map(|e| e.stored.clone()).collect(),
            notices: self.notices.clone(),
        };
        let bytes = serde_json::to_vec(&document).map_err(fail)?;
        if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > self.state_byte_limit {
            return Err(ResourceError::LimitExceeded("resource state size"));
        }
        write_durable(&dir.join(RESOURCE_STATE_FILE_NAME), &bytes)?;
        self.revision += 1;
        Ok(())
    }

    fn find_wire(&self, peer: EndpointId, target: TransferRef) -> Option<String> {
        self.entries
            .iter()
            .find(|(_, e)| e.peer == peer && e.target == target && !e.stored.legacy)
            .map(|(id, _)| id.clone())
    }

    /// The transfer currently moving `id` with `peer`.
    fn moving(&self, peer: EndpointId, id: ResourceId, incoming: bool) -> Option<String> {
        self.entries
            .iter()
            .find(|(_, e)| {
                e.peer == peer
                    && e.offer.id == id
                    && e.stored.record.incoming == incoming
                    && if incoming {
                        e.state() == TransferState::Active
                    } else {
                        e.state() == TransferState::Active
                            || (e.state() == TransferState::Pending && e.heard)
                    }
            })
            .map(|(key, _)| key.clone())
    }

    fn busy(&self, key: &str) -> bool {
        let Some(entry) = self.entries.get(key) else {
            return false;
        };
        self.entries.iter().any(|(other, e)| {
            other != key
                && e.peer == entry.peer
                && e.offer.id == entry.offer.id
                && e.stored.record.incoming == entry.stored.record.incoming
                && (matches!(e.state(), TransferState::Active | TransferState::Verifying)
                    || (!e.stored.record.incoming
                        && e.state() == TransferState::Pending
                        && (e.heard || e.stored.seq < entry.stored.seq)))
        })
    }

    fn live(&self, incoming: bool) -> impl Iterator<Item = &Entry> {
        self.entries
            .values()
            .filter(move |e| e.stored.record.incoming == incoming && e.state().live())
    }

    fn set_state(&mut self, key: &str, state: TransferState) {
        let wall = self.wall;
        if let Some(entry) = self.entries.get_mut(key) {
            entry.stored.record.state = state;
            entry.stored.record.updated_ms = wall;
        }
    }

    fn end(&mut self, key: &str, state: TransferState, reason: &str, by_peer: bool) {
        self.set_state(key, state);
        if let Some(entry) = self.entries.get_mut(key) {
            entry.release();
            entry.stored.record.reason = reason.to_owned();
            entry.stored.record.ended_by_peer = by_peer;
            entry.stored.retained = false;
        }
        self.discard(key);
        self.prune();
    }

    fn prune(&mut self) {
        let mut done: Vec<(u64, String)> = self
            .entries
            .iter()
            .filter(|(_, e)| !e.state().live())
            .map(|(id, e)| (e.stored.seq, id.clone()))
            .collect();
        if done.len() > MAX_HISTORY {
            done.sort();
            let excess = done.len() - MAX_HISTORY;
            for (_, id) in done.into_iter().take(excess) {
                self.entries.remove(&id);
                self.discard(&id);
            }
        }
    }

    fn notify(&mut self, peer: EndpointId, target: TransferRef, reason: EndReason) {
        if self.notices.len() >= MAX_NOTICES {
            self.notices.remove(0);
        }
        self.notices.push(Notice {
            peer: peer.to_string(),
            resource: target.id.to_string(),
            wire: target.transfer.to_string(),
            reason: reason_code(reason),
            attempts: 0,
            due: self.now + NOTICE_RETRY_MS,
        });
    }

    fn trim_retained(&mut self) -> Vec<String> {
        let mut kept: Vec<(u64, String, u64)> = self
            .entries
            .iter()
            .filter(|(_, e)| e.stored.retained)
            .map(|(id, e)| (e.stored.seq, id.clone(), e.offer.total_size))
            .collect();
        kept.sort();
        let mut total: u64 = kept.iter().map(|k| k.2).sum();
        let mut count = kept.len();
        let mut dropped = Vec::new();
        for (_, id, size) in kept {
            if count <= MAX_RETAINED && total <= MAX_RETAINED_BYTES {
                break;
            }
            count -= 1;
            total -= size;
            if let Some(entry) = self.entries.get_mut(&id) {
                entry.stored.retained = false;
                dropped.push(entry.stored.record.resource_id.clone());
            }
            self.discard(&id);
        }
        dropped
    }

    fn insert(
        &mut self,
        peer: EndpointId,
        offer: ResourceOffer,
        descriptor: OfferDescriptor,
        incoming: bool,
        legacy: bool,
    ) -> Result<String, ResourceError> {
        let id = if incoming || self.entries.contains_key(&descriptor.transfer.to_string()) {
            fresh_id()?.to_string()
        } else {
            descriptor.transfer.to_string()
        };
        self.seq += 1;
        let record = TransferRecord {
            id: id.clone(),
            resource_id: offer.id.to_string(),
            peer: peer.to_string(),
            incoming,
            state: TransferState::Pending,
            name: descriptor.name,
            mime: descriptor.mime,
            purpose: descriptor.purpose.as_str().to_owned(),
            message_id: descriptor.message_id,
            size: offer.total_size,
            digest: encode_hex(&offer.digest),
            verification: String::from("unverified"),
            reason: String::new(),
            ended_by_peer: false,
            created_ms: self.wall,
            updated_ms: self.wall,
            progress: 0,
            meta: serde_json::Value::Null,
        };
        let target = TransferRef {
            id: offer.id,
            transfer: descriptor.transfer,
        };
        self.entries.insert(
            id.clone(),
            Entry {
                stored: Stored {
                    record,
                    offer: encode_hex(&offer.encode()?),
                    wire: target.transfer.to_string(),
                    legacy,
                    retained: false,
                    seq: self.seq,
                },
                peer,
                offer,
                target,
                sender: None,
                receiver: None,
                staged: None,
                requested: BTreeSet::new(),
                unflushed: Vec::new(),
                unflushed_chunks: 0,
                due: self.now + OFFER_RETRY_MS,
                backoff: OFFER_RETRY_MS,
                heard: false,
                taken: false,
            },
        );
        Ok(id)
    }

    fn admit(&self, peer: EndpointId, offer: &ResourceOffer) -> Result<(), ResourceError> {
        offer.validate()?;
        if offer.total_size > MAX_TRANSFER_BYTES {
            return Err(ResourceError::LimitExceeded("content"));
        }
        if offer.chunk_size < MIN_CHUNK && offer.chunk_count > 1 {
            return Err(ResourceError::InvalidOffer);
        }
        if self.live(true).count() >= MAX_OFFERS {
            return Err(ResourceError::LimitExceeded("active incoming transfers"));
        }
        if self.live(true).filter(|e| e.peer == peer).count() >= MAX_OFFERS_PER_PEER {
            return Err(ResourceError::LimitExceeded(
                "active incoming transfers per peer",
            ));
        }
        Ok(())
    }

    fn flush(&mut self, key: &str) -> Result<(), ResourceError> {
        let path = self.quarantine(key, "log");
        let Some(entry) = self.entries.get_mut(key) else {
            return Ok(());
        };
        let bytes = core::mem::take(&mut entry.unflushed);
        entry.unflushed_chunks = 0;
        let Some(path) = path else {
            return Ok(());
        };
        if bytes.is_empty() {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(fail)?;
        }
        let mut file = private_options()
            .create(true)
            .append(true)
            .open(path)
            .map_err(fail)?;
        file.write_all(&bytes).map_err(fail)
    }

    /// Writes assembled bytes to quarantine and verifies what landed there.
    fn stage(&mut self, key: &str, bytes: Vec<u8>) -> Result<Result<(), ()>, ResourceError> {
        let path = self.quarantine(key, "staged");
        let log = self.quarantine(key, "log");
        let Some(entry) = self.entries.get_mut(key) else {
            return Ok(Err(()));
        };
        let landed = if let Some(path) = path {
            write_durable(&path, &bytes)?;
            if let Some(log) = log {
                drop(fs::remove_file(log));
            }
            read_bounded(&path).ok_or_else(|| fail("staged"))?
        } else {
            bytes
        };
        if entry.offer.verify(&landed).is_err() {
            entry.stored.record.verification = String::from("failed");
            return Ok(Err(()));
        }
        entry.stored.record.verification = String::from("verified");
        entry.release();
        entry.staged = Some(landed);
        self.set_state(key, TransferState::Verifying);
        Ok(Ok(()))
    }
}

fn default_descriptor(offer: &ResourceOffer) -> Result<OfferDescriptor, ResourceError> {
    let id = offer.id.to_string();
    Ok(OfferDescriptor {
        transfer: fresh_id()?,
        purpose: TransferPurpose::File,
        name: format!("transfer-{}", &id[..12]),
        mime: String::from("application/octet-stream"),
        message_id: String::new(),
    })
}

impl ResourceRuntime {
    pub(super) fn consent_open(&mut self, dir: &Path, document: Document) {
        self.consent.dir = Some(dir.to_path_buf());
        self.consent.state_byte_limit = MAX_RESOURCE_STATE_BYTES;
        self.consent.seq = document.seq;
        self.consent.notices = document.notices.into_iter().take(MAX_NOTICES).collect();
        let mut changed = false;
        for stored in document.transfers {
            changed |= self.consent_restore(stored);
        }
        self.consent_sweep(dir);
        let mut retained: Vec<(u64, String)> = self
            .consent
            .entries
            .iter()
            .filter(|(_, e)| e.stored.retained)
            .map(|(id, e)| (e.stored.seq, id.clone()))
            .collect();
        retained.sort();
        for (_, id) in retained {
            if let (Some(bytes), Some(entry)) =
                (self.consent.get(&id), self.consent.entries.get(&id))
            {
                let resource = entry.stored.record.resource_id.clone();
                self.store_completed_payload(resource, bytes);
            }
        }
        if changed {
            drop(self.consent.save());
        }
    }

    /// Restores one transfer, re-verifying its bytes. True when it changed.
    fn consent_restore(&mut self, stored: Stored) -> bool {
        let parsed = (|| {
            parse_id(&stored.record.id)?;
            let offer = ResourceOffer::decode(&decode_hex(&stored.offer).ok()?).ok()?;
            let peer = parse_peer(&stored.record.peer)?;
            let target = TransferRef {
                id: offer.id,
                transfer: parse_id(&stored.wire)?,
            };
            (offer.total_size <= MAX_TRANSFER_BYTES).then_some((offer, peer, target))
        })();
        let Some((offer, peer, target)) = parsed else {
            return true;
        };
        let key = stored.record.id.clone();
        let incoming = stored.record.incoming;
        let state = stored.record.state;
        let retained = stored.retained;
        let mut entry = Entry {
            stored,
            peer,
            offer: offer.clone(),
            target,
            sender: None,
            receiver: None,
            staged: None,
            requested: BTreeSet::new(),
            unflushed: Vec::new(),
            unflushed_chunks: 0,
            due: 0,
            backoff: 0,
            heard: false,
            taken: false,
        };
        let mut intact = true;
        let mut changed = false;
        if !incoming && state.live() {
            match self.consent.get(&key) {
                Some(bytes) if offer.verify(&bytes).is_ok() => {
                    entry.sender = ResourceSender::new(bytes, offer.chunk_size).ok();
                    intact = entry.sender.is_some();
                }
                _ => intact = false,
            }
        } else if incoming && state == TransferState::Active {
            if let Ok(mut receiver) = ResourceReceiver::new(offer.clone()) {
                if let Some(path) = self.consent.quarantine(&key, "log")
                    && let Some(bytes) = read_bounded(&path)
                {
                    replay_log(&mut receiver, &bytes);
                    // Rewrite so a torn tail cannot hide later records.
                    let mut clean = Vec::with_capacity(bytes.len());
                    for (index, data) in receiver.chunks() {
                        log_record(&mut clean, *index, data);
                    }
                    drop(write_durable(&path, &clean));
                }
                entry.receiver = Some(receiver);
            }
        } else if incoming && state == TransferState::Verifying {
            let staged = self
                .consent
                .quarantine(&key, "staged")
                .and_then(|path| read_bounded(&path))
                .filter(|bytes| offer.verify(bytes).is_ok());
            intact = staged.is_some();
            entry.staged = staged;
        } else if retained {
            intact = self
                .consent
                .get(&key)
                .is_some_and(|bytes| offer.verify(&bytes).is_ok());
        }
        let complete = entry
            .receiver
            .as_ref()
            .is_some_and(ResourceReceiver::is_complete);
        self.consent.entries.insert(key.clone(), entry);
        if !intact {
            self.consent_fail_verification(&key, false);
            return true;
        }
        if complete {
            let bytes = self
                .consent
                .entries
                .get_mut(&key)
                .and_then(|e| e.receiver.take())
                .map(|r| r.chunks().values().flatten().copied().collect::<Vec<u8>>())
                .unwrap_or_default();
            if !matches!(self.consent.stage(&key, bytes), Ok(Ok(()))) {
                self.consent_fail_verification(&key, false);
            }
            changed = true;
        }
        changed
    }

    fn consent_sweep(&self, dir: &Path) {
        for area in [RESOURCE_QUARANTINE_DIR, RESOURCE_STORE_DIR] {
            let Ok(listing) = fs::read_dir(dir.join(area)) else {
                continue;
            };
            for item in listing.flatten() {
                let name = item.file_name().to_string_lossy().into_owned();
                let (id, ext) = name.split_once('.').unwrap_or((name.as_str(), ""));
                let keep = self
                    .consent
                    .entries
                    .get(id)
                    .is_some_and(|e| match (area, ext) {
                        (RESOURCE_QUARANTINE_DIR, "log") => e.state() == TransferState::Active,
                        (RESOURCE_QUARANTINE_DIR, "staged") => {
                            e.state() == TransferState::Verifying
                        }
                        (RESOURCE_STORE_DIR, "") => {
                            e.stored.retained || (!e.stored.record.incoming && e.state().live())
                        }
                        _ => false,
                    });
                if !keep {
                    drop(fs::remove_file(item.path()));
                }
            }
        }
    }

    pub(super) fn consent_save(&mut self) {
        drop(self.consent.save());
    }

    fn send_frame(&mut self, destination: EndpointId, frame: ResourceFrame) {
        let item = ResourceOutbound { destination, frame };
        if !matches!(
            item.frame,
            ResourceFrame::Chunk(_) | ResourceFrame::Ack { .. }
        ) && self.outbound.contains(&item)
        {
            return;
        }
        self.outbound.push_back(item);
    }

    /// Queues a retry, replacing an undelivered earlier attempt.
    fn retry_frame(&mut self, destination: EndpointId, frame: ResourceFrame) {
        if let ResourceFrame::RequestMissing { id, .. } = &frame {
            let id = *id;
            self.outbound.retain(|item| {
                !(item.destination == destination
                    && matches!(&item.frame, ResourceFrame::RequestMissing { id: other, .. } if *other == id))
            });
        }
        self.send_frame(destination, frame);
    }

    fn drop_queued(&mut self, peer: EndpointId, id: ResourceId) {
        self.outbound.retain(|item| {
            item.destination != peer
                || match &item.frame {
                    ResourceFrame::Chunk(chunk) => chunk.id != id,
                    ResourceFrame::RequestMissing { id: other, .. }
                    | ResourceFrame::Ack { id: other, .. } => *other != id,
                    ResourceFrame::DescribedOffer { offer, .. } => offer.id != id,
                    ResourceFrame::Accept(target) | ResourceFrame::OfferReceived(target) => {
                        target.id != id
                    }
                    _ => true,
                }
        });
    }

    pub(super) fn consent_blocked(&self, peer: EndpointId) -> bool {
        self.consent.blocked(peer)
    }

    /// Starts an outgoing transfer with a default description.
    pub(super) fn consent_start_plain(
        &mut self,
        destination: EndpointId,
        content: Vec<u8>,
    ) -> Result<String, ResourceError> {
        let sender = ResourceSender::new(content, DEFAULT_RESOURCE_CHUNK_SIZE)?;
        let resource = sender.offer().id.to_string();
        if self
            .consent
            .live(false)
            .any(|e| e.stored.record.resource_id == resource && e.peer == destination)
        {
            return Err(ResourceError::InvalidEncoding("duplicate resource id"));
        }
        let descriptor = default_descriptor(sender.offer())?;
        self.consent_start(destination, sender, descriptor, serde_json::Value::Null)?;
        Ok(resource)
    }

    pub(crate) fn start_described(
        &mut self,
        destination: EndpointId,
        content: Vec<u8>,
        mut descriptor: OfferDescriptor,
        meta: serde_json::Value,
    ) -> Result<TransferRecord, ResourceError> {
        let sender = ResourceSender::new(content, DEFAULT_RESOURCE_CHUNK_SIZE)?;
        descriptor.transfer = fresh_id()?;
        let key = self.consent_start(destination, sender, descriptor, meta)?;
        self.transfer(&key).ok_or(ResourceError::InvalidOffer)
    }

    fn consent_start(
        &mut self,
        destination: EndpointId,
        sender: ResourceSender,
        descriptor: OfferDescriptor,
        meta: serde_json::Value,
    ) -> Result<String, ResourceError> {
        descriptor.validate()?;
        if self.consent.blocked(destination) {
            return Err(ResourceError::InvalidEncoding("blocked destination"));
        }
        if self.consent.live(false).count() >= MAX_SENDS {
            return Err(ResourceError::LimitExceeded("active outgoing transfers"));
        }
        let offer = sender.offer().clone();
        let key = self
            .consent
            .insert(destination, offer, descriptor, false, false)?;
        let stored = self.consent.put(&key, sender.content());
        if let Some(entry) = self.consent.entries.get_mut(&key) {
            entry.sender = Some(sender);
            entry.stored.record.meta = meta;
            entry.stored.record.verification = String::from("verified");
        }
        if let Err(error) = stored.and_then(|()| self.consent.save()) {
            self.consent.entries.remove(&key);
            self.consent.discard(&key);
            return Err(error);
        }
        if !self.consent.busy(&key)
            && let Some(frame) = self.consent.entries.get(&key).map(Entry::offer_frame)
        {
            self.send_frame(destination, frame);
        }
        Ok(key)
    }

    /// Handles a consent frame.
    pub(super) fn consent_frame(
        &mut self,
        from: EndpointId,
        frame: ResourceFrame,
    ) -> Result<(), ResourceError> {
        match frame {
            ResourceFrame::DescribedOffer { offer, descriptor } => {
                self.consent_offer(from, offer, descriptor)
            }
            ResourceFrame::OfferReceived(target) => {
                let now = self.consent.now;
                if let Some(key) = self.consent.find_wire(from, target)
                    && let Some(entry) = self.consent.entries.get_mut(&key)
                    && !entry.stored.record.incoming
                    && entry.state() == TransferState::Pending
                {
                    entry.heard = true;
                    entry.arm(now, OFFER_RETRY_MAX_MS);
                }
                Ok(())
            }
            ResourceFrame::Accept(target) => self.consent_accepted(from, target),
            ResourceFrame::Decline { target, reason } => {
                self.consent_ended(from, target, reason, true);
                Ok(())
            }
            ResourceFrame::Cancel { target, reason } => {
                self.consent_ended(from, target, reason, false);
                self.send_frame(from, ResourceFrame::CancelAck(target));
                Ok(())
            }
            ResourceFrame::CancelAck(target) => {
                let before = self.consent.notices.len();
                let (peer, resource, wire) = (
                    from.to_string(),
                    target.id.to_string(),
                    target.transfer.to_string(),
                );
                self.consent
                    .notices
                    .retain(|n| !(n.peer == peer && n.resource == resource && n.wire == wire));
                if self.consent.notices.len() != before {
                    drop(self.consent.save());
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn consent_offer(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
        descriptor: OfferDescriptor,
    ) -> Result<(), ResourceError> {
        descriptor.validate()?;
        let target = TransferRef {
            id: offer.id,
            transfer: descriptor.transfer,
        };
        if let Some(key) = self.consent.find_wire(from, target) {
            self.consent_repeated(&key);
            return Ok(());
        }
        if let Err(error) = self.consent.admit(from, &offer) {
            if offer.total_size > MAX_TRANSFER_BYTES || error == ResourceError::InvalidOffer {
                self.send_frame(
                    from,
                    ResourceFrame::Decline {
                        target,
                        reason: EndReason::Storage,
                    },
                );
            }
            // A full queue stays silent so the sender retries later.
            return Err(error);
        }
        let key = self.consent.insert(from, offer, descriptor, true, false)?;
        if let Err(error) = self.consent.save() {
            self.consent.entries.remove(&key);
            return Err(error);
        }
        self.send_frame(from, ResourceFrame::OfferReceived(target));
        Ok(())
    }

    /// Answers a repeated offer without ever widening consent.
    fn consent_repeated(&mut self, key: &str) {
        let now = self.consent.now;
        let Some(entry) = self.consent.entries.get_mut(key) else {
            return;
        };
        if !entry.stored.record.incoming {
            return;
        }
        let (peer, target, legacy) = (entry.peer, entry.target, entry.stored.legacy);
        let reason = match entry.stored.record.reason.as_str() {
            "expired" => EndReason::Expired,
            "verification" => EndReason::Verification,
            "storage" => EndReason::Storage,
            _ => EndReason::User,
        };
        let mut frames = Vec::new();
        match entry.state() {
            TransferState::Pending if !legacy => {
                frames.push(ResourceFrame::OfferReceived(target));
            }
            TransferState::Active => {
                if !legacy {
                    frames.push(ResourceFrame::Accept(target));
                }
                frames.extend(entry.request());
                entry.arm(now, REQUEST_RETRY_MS);
            }
            TransferState::Complete => {
                frames.push(ResourceFrame::Complete { id: target.id });
            }
            TransferState::Declined | TransferState::Expired if !legacy => {
                frames.push(ResourceFrame::Decline { target, reason });
            }
            TransferState::Cancelled | TransferState::Failed if !legacy => {
                frames.push(ResourceFrame::Cancel { target, reason });
            }
            _ => {}
        }
        for frame in frames {
            self.retry_frame(peer, frame);
        }
    }

    /// Answers a repeated bare offer. True when it was known.
    pub(super) fn consent_repeated_bare(&mut self, from: EndpointId, id: ResourceId) -> bool {
        let found = self
            .consent
            .entries
            .iter()
            .filter(|(_, e)| e.stored.legacy && e.peer == from && e.offer.id == id)
            .max_by_key(|(_, e)| e.stored.seq)
            .map(|(key, _)| key.clone());
        if let Some(key) = found {
            self.consent_repeated(&key);
            true
        } else {
            false
        }
    }

    /// Holds an offer from an older sender until the user decides.
    pub(super) fn consent_bare_offer(
        &mut self,
        from: EndpointId,
        offer: ResourceOffer,
    ) -> Result<(), ResourceError> {
        self.consent.admit(from, &offer)?;
        let descriptor = default_descriptor(&offer)?;
        let key = self.consent.insert(from, offer, descriptor, true, true)?;
        if let Err(error) = self.consent.save() {
            self.consent.entries.remove(&key);
            return Err(error);
        }
        Ok(())
    }

    fn consent_accepted(
        &mut self,
        from: EndpointId,
        target: TransferRef,
    ) -> Result<(), ResourceError> {
        let Some(key) = self.consent.find_wire(from, target) else {
            return Ok(());
        };
        let Some(entry) = self.consent.entries.get(&key) else {
            return Ok(());
        };
        if entry.stored.record.incoming {
            return Ok(());
        }
        match entry.state() {
            TransferState::Pending => {
                self.consent_sending(&key);
                self.consent.save()
            }
            TransferState::Cancelled | TransferState::Expired | TransferState::Failed => {
                self.send_frame(
                    from,
                    ResourceFrame::Cancel {
                        target,
                        reason: EndReason::User,
                    },
                );
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn consent_sending(&mut self, key: &str) {
        let now = self.consent.now;
        self.consent.set_state(key, TransferState::Active);
        if let Some(entry) = self.consent.entries.get_mut(key) {
            entry.heard = true;
            entry.arm(now, OFFER_RETRY_MAX_MS / 6);
        }
    }

    fn consent_ended(
        &mut self,
        from: EndpointId,
        target: TransferRef,
        reason: EndReason,
        declined: bool,
    ) {
        let Some(key) = self.consent.find_wire(from, target) else {
            return;
        };
        let Some(entry) = self.consent.entries.get(&key) else {
            return;
        };
        // Bytes already handed to storage are past the point of recall.
        if !entry.state().live()
            || (declined && entry.stored.record.incoming)
            || entry.state() == TransferState::Verifying
        {
            return;
        }
        self.drop_queued(from, target.id);
        self.consent
            .end(&key, end_state(reason, declined), reason.as_str(), true);
        drop(self.consent.save());
    }

    /// Resolves a local id, or the newest live transfer of a resource.
    fn consent_key(&self, id: &str) -> Option<String> {
        if self.consent.entries.contains_key(id) {
            return Some(id.to_owned());
        }
        self.consent
            .entries
            .iter()
            .filter(|(_, e)| e.stored.record.resource_id == id)
            .max_by_key(|(_, e)| (e.state().live(), e.stored.seq))
            .map(|(key, _)| key.clone())
    }

    /// Accepts a pending offer named by transfer or resource id.
    ///
    /// # Errors
    ///
    /// Returns an error when the offer is unknown, decided, or over limits.
    pub fn accept_offer(&mut self, id: &str) -> Result<(), ResourceError> {
        let key = self
            .consent_key(id)
            .ok_or(ResourceError::InvalidEncoding("unknown transfer"))?;
        let entry = self
            .consent
            .entries
            .get(&key)
            .ok_or(ResourceError::InvalidOffer)?;
        if !entry.stored.record.incoming || entry.state() != TransferState::Pending {
            return Err(ResourceError::InvalidEncoding("transfer is not pending"));
        }
        if self.consent.blocked(entry.peer) {
            return Err(ResourceError::InvalidEncoding("blocked sender"));
        }
        if self.consent.busy(&key) {
            return Err(ResourceError::LimitExceeded(
                "concurrent transfers of the same content",
            ));
        }
        let active: u64 = self
            .consent
            .live(true)
            .filter(|e| e.state() != TransferState::Pending)
            .map(|e| e.offer.total_size)
            .sum();
        if active + entry.offer.total_size > MAX_ACTIVE_BYTES {
            return Err(ResourceError::LimitExceeded("active transfer bytes"));
        }
        let receiver = ResourceReceiver::new(entry.offer.clone())?;
        self.consent.set_state(&key, TransferState::Active);
        if let Err(error) = self.consent.save() {
            self.consent.set_state(&key, TransferState::Pending);
            return Err(error);
        }
        let now = self.consent.now;
        let mut frames = Vec::new();
        let Some(entry) = self.consent.entries.get_mut(&key) else {
            return Ok(());
        };
        let peer = entry.peer;
        entry.receiver = Some(receiver);
        if !entry.stored.legacy {
            frames.push(ResourceFrame::Accept(entry.target));
        }
        frames.extend(entry.request());
        entry.arm(now, REQUEST_RETRY_MS);
        for frame in frames {
            self.send_frame(peer, frame);
        }
        Ok(())
    }

    /// Declines a pending offer.
    ///
    /// # Errors
    ///
    /// Returns an error when the offer is unknown or already decided.
    pub fn decline_offer(&mut self, id: &str) -> Result<(), ResourceError> {
        self.consent_decline(id, EndReason::User)
    }

    pub(crate) fn consent_decline(
        &mut self,
        id: &str,
        reason: EndReason,
    ) -> Result<(), ResourceError> {
        let key = self
            .consent_key(id)
            .ok_or(ResourceError::InvalidEncoding("unknown transfer"))?;
        let entry = self
            .consent
            .entries
            .get(&key)
            .ok_or(ResourceError::InvalidOffer)?;
        if !entry.stored.record.incoming || entry.state() != TransferState::Pending {
            return Err(ResourceError::InvalidEncoding("transfer is not pending"));
        }
        let (peer, target, legacy) = (entry.peer, entry.target, entry.stored.legacy);
        self.consent
            .end(&key, end_state(reason, true), reason.as_str(), false);
        self.consent.save()?;
        if !legacy {
            // The sender's next offer retransmission recovers a lost refusal.
            self.send_frame(peer, ResourceFrame::Decline { target, reason });
        }
        Ok(())
    }

    /// Cancels a live transfer from either side.
    ///
    /// # Errors
    ///
    /// Returns an error when the transfer is unknown or past cancelling.
    pub fn cancel_transfer(&mut self, id: &str) -> Result<(), ResourceError> {
        self.consent_cancel(id, EndReason::User)
    }

    pub(crate) fn consent_cancel(
        &mut self,
        id: &str,
        reason: EndReason,
    ) -> Result<(), ResourceError> {
        let key = self
            .consent_key(id)
            .ok_or(ResourceError::InvalidEncoding("unknown transfer"))?;
        let entry = self
            .consent
            .entries
            .get(&key)
            .ok_or(ResourceError::InvalidOffer)?;
        if !matches!(
            entry.state(),
            TransferState::Pending | TransferState::Active
        ) {
            return Err(ResourceError::InvalidEncoding(
                "transfer cannot be cancelled",
            ));
        }
        self.consent_abort(&key, reason);
        self.consent.save()
    }

    fn consent_abort(&mut self, key: &str, reason: EndReason) {
        let Some(entry) = self.consent.entries.get(key) else {
            return;
        };
        let (peer, target, legacy) = (entry.peer, entry.target, entry.stored.legacy);
        self.drop_queued(peer, target.id);
        self.consent
            .end(key, end_state(reason, false), reason.as_str(), false);
        if !legacy && !self.consent.blocked(peer) {
            self.consent.notify(peer, target, reason);
            self.send_frame(peer, ResourceFrame::Cancel { target, reason });
        }
    }

    fn consent_fail_verification(&mut self, key: &str, notify: bool) {
        if let Some(entry) = self.consent.entries.get_mut(key) {
            entry.stored.record.verification = String::from("failed");
        }
        if notify {
            self.consent_abort(key, EndReason::Verification);
        } else {
            self.consent.end(
                key,
                TransferState::Failed,
                EndReason::Verification.as_str(),
                false,
            );
        }
    }

    /// Silently ends everything live with a blocked peer.
    pub(crate) fn drop_peer(&mut self, peer: EndpointId) {
        let keys: Vec<String> = self
            .consent
            .entries
            .iter()
            .filter(|(_, e)| e.peer == peer && e.state().live())
            .map(|(key, _)| key.clone())
            .collect();
        let text = peer.to_string();
        let before = self.consent.notices.len();
        self.consent.notices.retain(|n| n.peer != text);
        self.outbound.retain(|item| item.destination != peer);
        for key in &keys {
            self.consent
                .end(key, TransferState::Cancelled, "blocked", false);
        }
        if !keys.is_empty() || self.consent.notices.len() != before {
            drop(self.consent.save());
        }
    }

    /// Handles a chunk for a consent transfer. `None` when not ours.
    pub(super) fn consent_chunk(
        &mut self,
        from: EndpointId,
        chunk: &ResourceChunk,
    ) -> Option<Result<(), ResourceError>> {
        let key = self.consent.moving(from, chunk.id, true)?;
        Some(self.consent_receive(&key, chunk.clone()))
    }

    fn consent_receive(&mut self, key: &str, chunk: ResourceChunk) -> Result<(), ResourceError> {
        let now = self.consent.now;
        let disk = self.consent.dir.is_some();
        let Some(entry) = self.consent.entries.get_mut(key) else {
            return Ok(());
        };
        let Some(receiver) = entry.receiver.as_mut() else {
            return Ok(());
        };
        let added = receiver.accept_chunk(&chunk)?;
        let complete = receiver.is_complete();
        let count = receiver.received_count();
        let peer = entry.peer;
        let mut next = None;
        if added {
            if disk {
                log_record(&mut entry.unflushed, chunk.index, &chunk.data);
                entry.unflushed_chunks += 1;
            }
            entry.requested.remove(&chunk.index);
            entry.arm(now, REQUEST_RETRY_MS);
            if entry.requested.is_empty() && !complete {
                next = entry.request();
            }
        }
        if complete {
            // Completion is announced only after durable storage.
            return self.consent_finish(key);
        }
        let flush = count <= PERSIST_EARLY_CHUNKS
            || entry.unflushed_chunks >= FLUSH_CHUNKS
            || next.is_some();
        if flush && let Err(error) = self.consent.flush(key) {
            self.consent_abort(key, EndReason::Storage);
            drop(self.consent.save());
            return Err(error);
        }
        self.send_frame(
            peer,
            ResourceFrame::Ack {
                id: chunk.id,
                index: chunk.index,
            },
        );
        if let Some(frame) = next {
            self.send_frame(peer, frame);
        }
        Ok(())
    }

    fn consent_finish(&mut self, key: &str) -> Result<(), ResourceError> {
        let Some(receiver) = self
            .consent
            .entries
            .get_mut(key)
            .and_then(|e| e.receiver.take())
        else {
            return Ok(());
        };
        let mut bytes = Vec::with_capacity(receiver.bytes_received() as usize);
        for data in receiver.chunks().values() {
            bytes.extend_from_slice(data);
        }
        drop(receiver);
        match self.consent.stage(key, bytes) {
            Ok(Ok(())) => {}
            Ok(Err(())) => {
                self.consent_fail_verification(key, true);
                return self.consent.save();
            }
            Err(error) => {
                self.consent_abort(key, EndReason::Storage);
                drop(self.consent.save());
                return Err(error);
            }
        }
        if self.consent.consumer {
            self.consent.save()
        } else {
            self.settle_transfer(key, Ok(true))
        }
    }

    /// Finishes a verified transfer once its bytes are durable. `Ok(true)`
    /// keeps a copy in the runtime's own store.
    pub(crate) fn settle_transfer(
        &mut self,
        key: &str,
        outcome: Result<bool, EndReason>,
    ) -> Result<(), ResourceError> {
        let Some(entry) = self.consent.entries.get_mut(key) else {
            return Ok(());
        };
        if entry.state() != TransferState::Verifying {
            return Ok(());
        }
        let (peer, id) = (entry.peer, entry.offer.id);
        let bytes = entry.staged.take().unwrap_or_default();
        let retain = match outcome {
            Ok(retain) => retain,
            Err(reason) => {
                self.consent_abort(key, reason);
                return self.consent.save();
            }
        };
        if retain && let Err(error) = self.consent.put(key, &bytes) {
            self.consent_abort(key, EndReason::Storage);
            drop(self.consent.save());
            return Err(error);
        }
        self.consent.set_state(key, TransferState::Complete);
        if let Some(entry) = self.consent.entries.get_mut(key) {
            entry.stored.retained = retain;
        }
        if let Err(error) = self.consent.save() {
            // Stay in quarantine so the consumer can retry.
            self.consent.set_state(key, TransferState::Verifying);
            if let Some(entry) = self.consent.entries.get_mut(key) {
                entry.stored.retained = false;
                entry.staged = Some(bytes);
                entry.taken = false;
            }
            return Err(error);
        }
        self.consent.clear_quarantine(key);
        if retain {
            self.store_completed_payload(id.to_string(), bytes);
            for gone in self.consent.trim_retained() {
                self.forget_cached(&gone);
            }
        }
        self.consent.prune();
        self.send_frame(peer, ResourceFrame::Complete { id });
        Ok(())
    }

    fn forget_cached(&mut self, resource: &str) {
        let still = self
            .consent
            .entries
            .values()
            .any(|e| e.stored.retained && e.stored.record.resource_id == resource);
        if !still {
            drop(self.take_completed_payload(resource));
        }
    }

    pub(super) fn consent_request(
        &mut self,
        from: EndpointId,
        id: ResourceId,
        indices: &[u32],
    ) -> Option<Result<(), ResourceError>> {
        let key = self.consent.moving(from, id, false).or_else(|| {
            // The acceptance may have been lost; a request implies it.
            self.consent
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.peer == from
                        && e.offer.id == id
                        && !e.stored.record.incoming
                        && e.state() == TransferState::Pending
                })
                .min_by_key(|(_, e)| e.stored.seq)
                .map(|(key, _)| key.clone())
        })?;
        if self
            .consent
            .entries
            .get(&key)
            .is_some_and(|e| e.state() == TransferState::Pending)
        {
            self.consent_sending(&key);
            drop(self.consent.save());
        }
        let queued: BTreeSet<u32> = self
            .outbound
            .iter()
            .filter(|item| item.destination == from)
            .filter_map(|item| match &item.frame {
                ResourceFrame::Chunk(c) if c.id == id => Some(c.index),
                _ => None,
            })
            .collect();
        let now = self.consent.now;
        let entry = self.consent.entries.get_mut(&key)?;
        entry.arm(now, OFFER_RETRY_MAX_MS / 6);
        let sender = entry.sender.as_ref()?;
        let mut frames = Vec::with_capacity(indices.len());
        let mut seen = queued;
        for index in indices {
            if seen.insert(*index) {
                match sender.chunk_frame(*index) {
                    Ok(frame) => frames.push(frame),
                    Err(error) => return Some(Err(error)),
                }
            }
        }
        if self.outbound.len() + frames.len() > MAX_QUEUED_FRAMES {
            return Some(Ok(()));
        }
        for frame in frames {
            self.send_frame(from, frame);
        }
        Some(Ok(()))
    }

    pub(super) fn consent_ack(
        &mut self,
        from: EndpointId,
        id: ResourceId,
        index: u32,
    ) -> Option<Result<(), ResourceError>> {
        let key = self.consent.moving(from, id, false)?;
        let now = self.consent.now;
        let entry = self.consent.entries.get_mut(&key)?;
        entry.arm(now, OFFER_RETRY_MAX_MS / 6);
        Some(entry.sender.as_mut()?.acknowledge(index).map(drop))
    }

    pub(super) fn consent_complete(&mut self, from: EndpointId, id: ResourceId) -> bool {
        let key = self.consent.moving(from, id, false).or_else(|| {
            self.consent
                .entries
                .iter()
                .filter(|(_, e)| {
                    e.peer == from
                        && e.offer.id == id
                        && !e.stored.record.incoming
                        && e.state() == TransferState::Pending
                })
                .min_by_key(|(_, e)| e.stored.seq)
                .map(|(key, _)| key.clone())
        });
        let Some(key) = key else {
            return false;
        };
        self.drop_queued(from, id);
        self.consent.set_state(&key, TransferState::Complete);
        let consumer = self.consent.consumer;
        let mut kept = None;
        if let Some(entry) = self.consent.entries.get_mut(&key) {
            let owned = entry
                .stored
                .record
                .meta
                .get("attachment_id")
                .and_then(serde_json::Value::as_str)
                .is_some_and(|a| !a.is_empty());
            let retain = !(consumer && owned);
            entry.stored.retained = retain;
            if retain {
                kept = entry.sender.as_ref().map(|s| s.content().to_vec());
            }
            entry.release();
        }
        if let Some(bytes) = kept {
            self.store_completed_payload(id.to_string(), bytes);
            for gone in self.consent.trim_retained() {
                self.forget_cached(&gone);
            }
        } else {
            self.consent.discard(&key);
        }
        self.consent.prune();
        drop(self.consent.save());
        true
    }

    /// Drives retransmissions. `now_ms` is monotonic.
    pub fn poll(&mut self, now_ms: u64) {
        self.consent.now = now_ms;
        if !self.consent.consumer {
            for (record, _) in self.take_verified() {
                drop(self.settle_transfer(&record.id, Ok(true)));
            }
        }
        let due: Vec<String> = self
            .consent
            .entries
            .iter()
            .filter(|(_, e)| {
                matches!(e.state(), TransferState::Pending | TransferState::Active)
                    && e.due <= now_ms
            })
            .map(|(key, _)| key.clone())
            .collect();
        for key in due {
            let busy = self.consent.busy(&key);
            let Some(entry) = self.consent.entries.get_mut(&key) else {
                continue;
            };
            let peer = entry.peer;
            let mut frames = Vec::new();
            if entry.stored.record.incoming {
                if entry.state() == TransferState::Active {
                    if !entry.stored.legacy {
                        frames.push(ResourceFrame::Accept(entry.target));
                    }
                    frames.extend(entry.request());
                    entry.back_off(now_ms, REQUEST_RETRY_MS, REQUEST_RETRY_MAX_MS);
                } else {
                    entry.due = u64::MAX;
                }
            } else {
                if !busy {
                    frames.push(entry.offer_frame());
                }
                entry.back_off(now_ms, OFFER_RETRY_MS, OFFER_RETRY_MAX_MS);
            }
            for frame in frames {
                self.retry_frame(peer, frame);
            }
        }
        let mut frames = Vec::new();
        let before = self.consent.notices.len();
        self.consent
            .notices
            .retain(|n| n.attempts < MAX_NOTICE_ATTEMPTS);
        for notice in &mut self.consent.notices {
            if notice.due > now_ms {
                continue;
            }
            notice.attempts += 1;
            let wait = (NOTICE_RETRY_MS << notice.attempts.min(12)).min(NOTICE_RETRY_MAX_MS);
            notice.due = now_ms + wait;
            if let (Some(peer), Some(id), Some(transfer)) = (
                parse_peer(&notice.peer),
                parse_id(&notice.resource),
                parse_id(&notice.wire),
            ) {
                frames.push((
                    peer,
                    ResourceFrame::Cancel {
                        target: TransferRef { id, transfer },
                        reason: reason_of(notice.reason),
                    },
                ));
            }
        }
        if self.consent.notices.len() != before {
            drop(self.consent.save());
        }
        for (peer, frame) in frames {
            self.retry_frame(peer, frame);
        }
        self.expire_probes(now_ms);
    }

    /// Retries everything for a peer that just became reachable.
    pub(crate) fn peer_linked(&mut self, peer: EndpointId) {
        for entry in self.consent.entries.values_mut() {
            if entry.peer == peer {
                entry.due = 0;
                entry.backoff = 0;
            }
        }
        let text = peer.to_string();
        for notice in &mut self.consent.notices {
            if notice.peer == text {
                notice.due = 0;
            }
        }
    }

    /// Hands verified bytes to a consumer and enforces identity policy.
    pub(crate) fn attach_consumer(&mut self, contacts: Arc<Mutex<ContactStore>>) {
        self.consent.consumer = true;
        self.consent.contacts = Some(contacts);
    }

    pub(crate) fn set_wall_clock(&mut self, wall: u64) {
        self.consent.wall = wall;
    }

    pub(crate) fn revision(&self) -> u64 {
        self.consent.revision
    }

    /// Returns user transfers, oldest first.
    #[must_use]
    pub fn transfers(&self) -> Vec<TransferRecord> {
        let mut list: Vec<&Entry> = self.consent.entries.values().collect();
        list.sort_by_key(|e| e.stored.seq);
        list.into_iter().map(Entry::view).collect()
    }

    /// Identifier both sides share for one transfer.
    pub(crate) fn wire_id(&self, id: &str) -> String {
        self.consent
            .entries
            .get(id)
            .map(|e| e.stored.wire.clone())
            .unwrap_or_default()
    }

    pub(crate) fn transfer(&self, id: &str) -> Option<TransferRecord> {
        self.consent.entries.get(id).map(Entry::view)
    }

    pub(crate) fn set_meta(&mut self, id: &str, meta: serde_json::Value) {
        if let Some(entry) = self.consent.entries.get_mut(id)
            && entry.stored.record.meta != meta
        {
            entry.stored.record.meta = meta;
            drop(self.consent.save());
        }
    }

    /// Takes verified quarantined bytes for durable storage.
    pub(crate) fn take_verified(&mut self) -> Vec<(TransferRecord, Vec<u8>)> {
        self.consent
            .entries
            .values_mut()
            .filter(|e| e.state() == TransferState::Verifying && !e.taken)
            .filter_map(|e| {
                e.taken = true;
                let bytes = e.staged.clone()?;
                Some((e.view(), bytes))
            })
            .collect()
    }

    pub(crate) fn retry_verified(&mut self, id: &str) {
        if let Some(entry) = self.consent.entries.get_mut(id) {
            entry.taken = false;
        }
    }

    /// Whether a cancellation for this transfer still awaits acknowledgement.
    pub(crate) fn cancel_pending(&self, id: &str) -> bool {
        self.consent.entries.get(id).is_some_and(|e| {
            self.consent
                .notices
                .iter()
                .any(|n| n.wire == e.stored.wire && n.peer == e.stored.record.peer)
        })
    }

    /// Bytes the runtime itself holds for a transfer, never quarantined ones.
    pub(crate) fn transfer_bytes(&self, id: &str) -> Option<Vec<u8>> {
        let entry = self.consent.entries.get(id)?;
        if let Some(sender) = &entry.sender {
            return Some(sender.content().to_vec());
        }
        if entry.stored.retained {
            return self
                .consent
                .get(id)
                .filter(|bytes| entry.offer.verify(bytes).is_ok());
        }
        None
    }

    pub(crate) fn holds_bytes(&self, id: &str) -> bool {
        self.consent
            .entries
            .get(id)
            .is_some_and(|e| e.sender.is_some() || e.stored.retained)
    }

    pub(crate) fn forget_bytes(&mut self, id: &str) {
        let Some(entry) = self.consent.entries.get_mut(id) else {
            return;
        };
        if entry.stored.retained {
            entry.stored.retained = false;
            let resource = entry.stored.record.resource_id.clone();
            self.consent.discard(id);
            self.forget_cached(&resource);
            drop(self.consent.save());
        }
    }

    /// Records that retained bytes failed re-verification.
    pub(crate) fn mark_corrupt(&mut self, id: &str) {
        self.forget_bytes(id);
        self.consent_fail_verification(id, false);
        drop(self.consent.save());
    }

    pub(crate) fn flush_quarantine(&mut self) {
        let keys: Vec<String> = self
            .consent
            .entries
            .iter()
            .filter(|(_, e)| e.unflushed_chunks > 0)
            .map(|(key, _)| key.clone())
            .collect();
        for key in keys {
            drop(self.consent.flush(&key));
        }
    }

    pub(super) fn consent_outgoing_bytes(&self, resource: &str) -> Option<&[u8]> {
        self.consent
            .entries
            .values()
            .filter(|e| e.stored.record.resource_id == resource)
            .find_map(|e| e.sender.as_ref().map(ResourceSender::content))
    }

    pub(super) fn consent_statuses(&self) -> Vec<ResourceTransferStatus> {
        let mut list: Vec<&Entry> = self.consent.entries.values().collect();
        list.sort_by_key(|e| e.stored.seq);
        let finished = list.iter().filter(|e| !e.state().live()).count();
        let mut skip = finished.saturating_sub(MAX_COMPLETED_HISTORY);
        let mut rows = Vec::new();
        for entry in list {
            if !entry.state().live() && skip > 0 {
                skip -= 1;
                continue;
            }
            let view = entry.view();
            let state = match (view.state, view.incoming) {
                (TransferState::Active | TransferState::Verifying, true) => "receiving",
                (TransferState::Active, false) => "sending",
                (other, _) => other.as_str(),
            };
            let chunks = if view.state == TransferState::Complete {
                entry.offer.chunk_count
            } else {
                view.progress.div_ceil(u64::from(entry.offer.chunk_size)) as u32
            };
            rows.push(ResourceTransferStatus {
                resource_id: view.resource_id,
                direction: String::from(if view.incoming {
                    "incoming"
                } else {
                    "outgoing"
                }),
                state: state.to_owned(),
                chunks_received: chunks,
                chunks_total: entry.offer.chunk_count,
                bytes_received: view.progress,
                total_bytes: view.size,
            });
        }
        rows
    }
}
