//! Live daemon messaging runtime: automatic E0/E3 envelope selection, durable
//! E0 outbound custody, inbound parcel reassembly, and E0↔E3 relay forwarding.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    reason = "messaging coordinates bounded durable custody, frame framing, and reassembly quotas validated at boundaries"
)]

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

use net_api::{
    IngestMessageFramesResponse, ListMessagesResponse, MessageFrame, MessageRecord,
    SendMessageResponse, TransmitMessagesResponse,
};
use net_constrained::{Handle, Parcel};
use net_crypto::hash::sha384;
use net_dtn::{BundlePriority, E0Reassembler, EnvelopeMessage, TaiTime, fragment_message_id};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;
use crate::workloads::DtnRuntime;

/// Maximum message body bytes accepted by the live messaging API.
pub const MAX_LIVE_MESSAGE_BODY_BYTES: usize = 64 * 1024;
/// Maximum retained message records.
pub const MAX_MESSAGE_RECORDS: usize = 1_024;
/// Default bounded frame batch size.
pub const DEFAULT_TRANSMIT_BATCH: u32 = 256;
/// Maximum bounded frame batch size.
pub const MAX_TRANSMIT_BATCH: u32 = 1_024;
/// Default expiry when no DTN runtime is configured (30 days).
pub const DEFAULT_MESSAGE_EXPIRY_SECS: u64 = 30 * 24 * 60 * 60;
/// Maximum reassembly partial messages.
const MAX_REASSEMBLY_MESSAGES: usize = 256;
/// Maximum reassembly bytes.
const MAX_REASSEMBLY_BYTES: usize = 4 * 1024 * 1024;

/// Persisted message runtime state.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct StoredMessaging {
    /// Local endpoint identifier.
    local_id: String,
    /// Recent message records.
    messages: Vec<MessageRecord>,
    /// Learned remote peer envelope map.
    peer_envelopes: BTreeMap<String, String>,
    /// Per-message sent fragment progress.
    sent_fragments: BTreeMap<String, u32>,
}

impl Default for StoredMessaging {
    fn default() -> Self {
        Self {
            local_id: String::from("local"),
            messages: Vec::new(),
            peer_envelopes: BTreeMap::new(),
            sent_fragments: BTreeMap::new(),
        }
    }
}

/// Live daemon messaging runtime.
pub struct MessagingRuntime {
    /// Local endpoint identifier.
    local_id: String,
    /// Whether this node's local access path is E0-only/constrained.
    auto_e0: bool,
    /// Whether this node is permitted to relay messages for other peers.
    relay_enabled: bool,
    /// Recent message records.
    messages: Vec<MessageRecord>,
    /// Learned remote peer envelope map (`peer -> e0/e3`).
    peer_envelopes: BTreeMap<String, String>,
    /// Per-message sent fragment progress.
    sent_fragments: BTreeMap<String, u32>,
    /// Bounded E0 fragment reassembler.
    reassembler: E0Reassembler,
    /// Fragment source/destination metadata keyed by message id hex.
    pending_fragments: BTreeMap<String, (String, String, String, u32)>,
    /// Optional persistence path.
    persist_path: Option<PathBuf>,
}

impl core::fmt::Debug for MessagingRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("MessagingRuntime")
            .field("local_id", &self.local_id)
            .field("auto_e0", &self.auto_e0)
            .field("messages", &self.messages.len())
            .field("peers", &self.peer_envelopes.len())
            .finish_non_exhaustive()
    }
}

impl MessagingRuntime {
    /// Opens the messaging runtime, loading persisted message history if present.
    ///
    /// # Errors
    ///
    /// Returns I/O, decoding, or configuration errors.
    pub fn open(
        local_id: impl Into<String>,
        persist_path: Option<PathBuf>,
        auto_e0: bool,
    ) -> Result<Self, DaemonError> {
        let reassembler = E0Reassembler::new(MAX_REASSEMBLY_MESSAGES, MAX_REASSEMBLY_BYTES)?;
        let mut runtime = Self {
            local_id: local_id.into(),
            auto_e0,
            relay_enabled: false,
            messages: Vec::new(),
            peer_envelopes: BTreeMap::new(),
            sent_fragments: BTreeMap::new(),
            reassembler,
            pending_fragments: BTreeMap::new(),
            persist_path,
        };
        runtime.load()?;
        Ok(runtime)
    }

    /// Returns the local endpoint identifier.
    #[must_use]
    pub fn local_id(&self) -> &str {
        &self.local_id
    }

    /// Updates local identity/access envelope settings and persists them.
    ///
    /// # Errors
    ///
    /// Returns persistence errors.
    pub fn configure(
        &mut self,
        local_id: impl Into<String>,
        auto_e0: bool,
        relay_enabled: bool,
    ) -> Result<(), DaemonError> {
        let next_local = local_id.into();
        let changed = self.local_id != next_local
            || self.auto_e0 != auto_e0
            || self.relay_enabled != relay_enabled;
        self.local_id = next_local;
        self.auto_e0 = auto_e0;
        self.relay_enabled = relay_enabled;
        if changed {
            self.save()?;
        }
        Ok(())
    }

    /// Updates the persistence path (for example after store-forward relocation).
    ///
    /// # Errors
    ///
    /// Returns persistence errors.
    pub fn set_persist_path(&mut self, path: Option<PathBuf>) -> Result<(), DaemonError> {
        if self.persist_path != path {
            self.persist_path = path;
            self.save()?;
        }
        Ok(())
    }

    /// Loads persisted state when present.
    fn load(&mut self) -> Result<(), DaemonError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };
        if !path.is_file() {
            return Ok(());
        }
        let metadata = fs::metadata(path)
            .map_err(|_| DaemonError::Io(String::from("cannot inspect messaging state file")))?;
        if metadata.len() > 4 * 1024 * 1024 {
            return Err(DaemonError::InvalidConfig(String::from(
                "messaging state file exceeds size limit",
            )));
        }
        let bytes = fs::read(path)
            .map_err(|_| DaemonError::Io(String::from("cannot read messaging state file")))?;
        let stored: StoredMessaging = serde_json::from_slice(&bytes).map_err(|_| {
            DaemonError::InvalidConfig(String::from("messaging state file is malformed"))
        })?;
        self.local_id = stored.local_id;
        self.messages = stored.messages;
        if self.messages.len() > MAX_MESSAGE_RECORDS {
            let excess = self.messages.len().saturating_sub(MAX_MESSAGE_RECORDS);
            self.messages.drain(0..excess);
        }
        self.peer_envelopes = stored.peer_envelopes;
        self.sent_fragments = stored.sent_fragments;
        Ok(())
    }

    /// Persists bounded message state atomically when a path is configured.
    ///
    /// # Errors
    ///
    /// Returns I/O or encoding errors.
    pub fn save(&self) -> Result<(), DaemonError> {
        let Some(path) = &self.persist_path else {
            return Ok(());
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|_| DaemonError::Io(String::from("cannot create messaging state dir")))?;
        }
        let stored = StoredMessaging {
            local_id: self.local_id.clone(),
            messages: self.messages.clone(),
            peer_envelopes: self.peer_envelopes.clone(),
            sent_fragments: self.sent_fragments.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&stored)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        if bytes.len() > 4 * 1024 * 1024 {
            return Err(DaemonError::InvalidConfig(String::from(
                "messaging state exceeds size limit",
            )));
        }
        let temp = path.with_extension("tmp");
        fs::write(&temp, &bytes)
            .map_err(|_| DaemonError::Io(String::from("cannot write messaging state file")))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _permissions = fs::set_permissions(&temp, fs::Permissions::from_mode(0o600));
        }
        if fs::rename(&temp, path).is_err() {
            let _removed = fs::remove_file(path);
            fs::rename(&temp, path).map_err(|_| {
                DaemonError::Io(String::from("cannot replace messaging state file"))
            })?;
        }
        Ok(())
    }

    /// Sends a message, automatically selecting the outgoing envelope.
    ///
    /// # Errors
    ///
    /// Returns validation, quota, encoding, or storage errors.
    pub fn send_message(
        &mut self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<SendMessageResponse, DaemonError> {
        let destination_name = destination.trim();
        if destination_name.is_empty()
            || destination_name.len() > 256
            || destination_name.chars().any(char::is_control)
        {
            return Err(DaemonError::InvalidConfig(String::from(
                "destination must be a non-empty 1-256 byte identifier",
            )));
        }
        if body.is_empty() || body.len() > MAX_LIVE_MESSAGE_BODY_BYTES {
            return Err(DaemonError::InvalidConfig(String::from(
                "message body must be 1-65536 bytes",
            )));
        }
        if destination_name == self.local_id {
            let envelope = if self.auto_e0 { "e0" } else { "e3" };
            let now_secs = now_ms.div_ceil(1_000);
            let ttl = Self::resolve_ttl(expires_in_secs, dtn.as_ref());
            let expires_ms = now_secs.saturating_add(ttl).saturating_mul(1_000);
            let message = EnvelopeMessage::with_ttl(
                self.local_id.clone(),
                destination_name,
                TaiTime::new(now_secs),
                ttl,
                BundlePriority::Normal,
                body.as_bytes().to_vec(),
            )?;
            let id = message_id_hex(message.id);
            self.push_record(MessageRecord {
                id: id.clone(),
                direction: String::from("inbound"),
                source: self.local_id.clone(),
                destination: destination_name.to_string(),
                body: body.to_string(),
                envelope: envelope.to_string(),
                status: String::from("received"),
                fragments: 1,
                created_ms: now_ms,
                expires_ms,
            });
            self.save()?;
            return Ok(SendMessageResponse {
                message_id: id,
                envelope: envelope.to_string(),
                status: String::from("received"),
                fragments: 1,
                queued_bytes: u64::try_from(body.len()).unwrap_or(u64::MAX),
                expires_at_ms: expires_ms,
                local_id: self.local_id.clone(),
            });
        }
        let outgoing_e0 = self.auto_e0
            || self
                .peer_envelopes
                .get(destination_name)
                .is_some_and(|envelope| envelope == "e0");
        let envelope = if outgoing_e0 { "e0" } else { "e3" };
        let now_secs = now_ms.div_ceil(1_000);
        let ttl = Self::resolve_ttl(expires_in_secs, dtn.as_ref());
        let message = EnvelopeMessage::with_ttl(
            self.local_id.clone(),
            destination,
            TaiTime::new(now_secs),
            ttl,
            BundlePriority::Normal,
            body.as_bytes().to_vec(),
        )?;
        let id = message_id_hex(message.id);
        let expires_ms = message.expiry.secs().saturating_mul(1_000);
        let (fragments, queued_bytes) = if outgoing_e0 {
            let runtime = dtn.as_mut().ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "E0 store-and-forward runtime is not configured",
                ))
            })?;
            let (count, bytes) = runtime.enqueue_message(
                &message,
                handle_for(&self.local_id)?,
                handle_for(destination_name)?,
                now_ms,
            )?;
            (u32::try_from(count).unwrap_or(u32::MAX), bytes)
        } else {
            let bytes = u64::try_from(message.encode()?.len()).unwrap_or(u64::MAX);
            (1_u32, bytes)
        };
        self.push_record(MessageRecord {
            id: id.clone(),
            direction: String::from("outbound"),
            source: self.local_id.clone(),
            destination: destination_name.to_string(),
            body: body.to_string(),
            envelope: envelope.to_string(),
            status: String::from("queued"),
            fragments,
            created_ms: now_ms,
            expires_ms,
        });
        self.save()?;
        Ok(SendMessageResponse {
            message_id: id,
            envelope: envelope.to_string(),
            status: String::from("queued"),
            fragments,
            queued_bytes,
            expires_at_ms: expires_ms,
            local_id: self.local_id.clone(),
        })
    }

    /// Resolves TTL override or configured default expiry.
    fn resolve_ttl(expires_in_secs: u64, dtn: Option<&DtnRuntime>) -> u64 {
        if expires_in_secs > 0 {
            return expires_in_secs;
        }
        dtn.map_or(DEFAULT_MESSAGE_EXPIRY_SECS, |runtime| {
            runtime.message_expiry_ms().div_ceil(1_000).max(1)
        })
    }

    /// Returns the current message records.
    #[must_use]
    pub fn records(&self) -> &[MessageRecord] {
        &self.messages
    }

    /// Builds a list-messages response using the provided store snapshot fields.
    #[must_use]
    pub fn list_messages(
        &self,
        custody_entries: u32,
        store_location: &Path,
        store_bytes: u64,
        store_max_bytes: u64,
        store_expiry_secs: u64,
    ) -> ListMessagesResponse {
        ListMessagesResponse {
            local_id: self.local_id.clone(),
            messages: self.messages.clone(),
            custody_entries,
            store_forward_location: store_location.display().to_string(),
            store_forward_bytes: store_bytes,
            store_forward_max_bytes: store_max_bytes,
            store_forward_message_expiry_secs: store_expiry_secs,
        }
    }

    /// Drains due outbound/relay messages into transport frames.
    ///
    /// # Errors
    ///
    /// Returns storage, fragment-header, or encoding errors.
    pub fn transmit_messages(
        &mut self,
        now_ms: u64,
        max_frames: u32,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<TransmitMessagesResponse, DaemonError> {
        let limit_frames = if max_frames == 0 {
            DEFAULT_TRANSMIT_BATCH
        } else {
            max_frames.min(MAX_TRANSMIT_BATCH)
        };
        let mut limit = usize::try_from(limit_frames).unwrap_or(256);
        for record in &mut self.messages {
            if matches!(record.status.as_str(), "queued" | "relay_queued")
                && record.expires_ms <= now_ms
            {
                record.status = String::from("expired");
            }
        }
        let mut frames = Vec::new();
        if let Some(runtime) = dtn.as_mut() {
            while frames.len() < limit {
                let Some(parcel) = runtime.deliver_next(now_ms)? else {
                    break;
                };
                let id = message_id_hex(fragment_message_id(&parcel)?);
                let Some(index) = self
                    .messages
                    .iter()
                    .position(|record| record.id == id && record.envelope == "e0")
                else {
                    continue;
                };
                let record = self.messages[index].clone();
                if !matches!(
                    record.status.as_str(),
                    "queued" | "relay_queued" | "transmitting"
                ) {
                    continue;
                }
                let bytes = parcel.encode()?;
                frames.push(MessageFrame {
                    message_id: id.clone(),
                    source: record.source.clone(),
                    destination: record.destination.clone(),
                    envelope: String::from("e0"),
                    bytes,
                });
                let sent = self.sent_fragments.entry(id).or_insert(0);
                *sent = sent.saturating_add(1);
                if *sent >= record.fragments {
                    if let Some(entry) = self.messages.get_mut(index) {
                        entry.status = String::from("transmitted");
                    }
                } else if let Some(entry) = self.messages.get_mut(index) {
                    entry.status = String::from("transmitting");
                }
                limit = limit.saturating_sub(1);
            }
        }
        for record in &mut self.messages {
            if frames.len() >= usize::try_from(limit_frames).unwrap_or(256) {
                break;
            }
            if record.envelope != "e3"
                || !matches!(record.status.as_str(), "queued" | "relay_queued")
            {
                continue;
            }
            if record.expires_ms <= now_ms {
                record.status = String::from("expired");
                continue;
            }
            let expiry_secs = record.expires_ms.div_ceil(1_000).max(2);
            let created_secs = record
                .created_ms
                .div_ceil(1_000)
                .min(expiry_secs.saturating_sub(1))
                .max(1);
            let message = EnvelopeMessage::new(
                record.source.clone(),
                record.destination.clone(),
                TaiTime::new(created_secs),
                TaiTime::new(expiry_secs),
                BundlePriority::Normal,
                record.body.as_bytes().to_vec(),
            )?;
            let bytes = message.encode()?;
            frames.push(MessageFrame {
                message_id: record.id.clone(),
                source: record.source.clone(),
                destination: record.destination.clone(),
                envelope: String::from("e3"),
                bytes,
            });
            record.status = String::from("transmitted");
        }
        let remaining = dtn
            .as_ref()
            .and_then(|runtime| runtime.accounting().ok())
            .map_or(0, |accounting| {
                u32::try_from(accounting.entries).unwrap_or(u32::MAX)
            });
        self.save()?;
        Ok(TransmitMessagesResponse { frames, remaining })
    }

    /// Ingests inbound frames, reassembles E0 fragments, delivers local
    /// messages, and queues relay forwarding across envelopes.
    ///
    /// # Errors
    ///
    /// Returns storage, encoding, or persistence errors on fatal failures;
    /// per-frame rejections are collected in the response.
    pub fn ingest_frames(
        &mut self,
        frames: &[MessageFrame],
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<IngestMessageFramesResponse, DaemonError> {
        let mut response = IngestMessageFramesResponse {
            accepted: 0,
            received: 0,
            relayed: 0,
            rejected: 0,
            errors: Vec::new(),
        };
        for frame in frames {
            match self.ingest_one(frame, now_ms, dtn) {
                Ok(IngestOutcome::Accepted) => {
                    response.accepted = response.accepted.saturating_add(1);
                }
                Ok(IngestOutcome::Received) => {
                    response.accepted = response.accepted.saturating_add(1);
                    response.received = response.received.saturating_add(1);
                }
                Ok(IngestOutcome::Relayed) => {
                    response.accepted = response.accepted.saturating_add(1);
                    response.relayed = response.relayed.saturating_add(1);
                }
                Err(message) => {
                    response.rejected = response.rejected.saturating_add(1);
                    if response.errors.len() < 16 {
                        response.errors.push(message);
                    }
                }
            }
        }
        self.save()?;
        Ok(response)
    }

    /// Processes one inbound frame.
    fn ingest_one(
        &mut self,
        frame: &MessageFrame,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<IngestOutcome, String> {
        if frame.source.trim().is_empty()
            || frame.destination.trim().is_empty()
            || frame.source.len() > 256
            || frame.destination.len() > 256
            || frame.source.chars().any(char::is_control)
            || frame.destination.chars().any(char::is_control)
        {
            return Err(String::from("invalid frame endpoint metadata"));
        }
        let envelope = frame.envelope.trim().to_ascii_lowercase();
        if !matches!(envelope.as_str(), "e0" | "e1" | "e2" | "e3") {
            return Err(format!("unsupported frame envelope {}", frame.envelope));
        }
        let _learned = self
            .peer_envelopes
            .insert(frame.source.clone(), envelope.clone());
        if envelope == "e0" {
            let parcel = Parcel::decode(&frame.bytes)
                .map_err(|error| format!("invalid E0 parcel frame: {error}"))?;
            let message_id = fragment_message_id(&parcel)
                .map_err(|error| format!("invalid E0 fragment header: {error}"))?;
            let fragment_id = message_id_hex(message_id);
            let _meta = self
                .pending_fragments
                .entry(fragment_id)
                .or_insert_with(|| (frame.source.clone(), frame.destination.clone(), envelope, 1));
            let completed = self
                .reassembler
                .push(&parcel, now_ms)
                .map_err(|error| format!("E0 reassembly rejected: {error}"))?;
            let Some(done) = completed else {
                return Ok(IngestOutcome::Accepted);
            };
            let completed_id = message_id_hex(done.id);
            let (source, destination, _envelope, _fragments) = self
                .pending_fragments
                .remove(&completed_id)
                .unwrap_or_else(|| {
                    (
                        frame.source.clone(),
                        frame.destination.clone(),
                        String::from("e0"),
                        1,
                    )
                });
            let body = String::from_utf8(done.body)
                .map_err(|_| String::from("E0 message body is not UTF-8"))?;
            let message = EnvelopeMessage::new(
                source.clone(),
                destination.clone(),
                done.creation,
                done.expiry,
                done.priority,
                body.as_bytes().to_vec(),
            )
            .map_err(|error| format!("invalid reassembled message: {error}"))?;
            self.complete_frame(
                source,
                destination,
                String::from("e0"),
                &message,
                now_ms,
                dtn,
            )
        } else {
            let message = EnvelopeMessage::decode(&frame.bytes)
                .map_err(|error| format!("invalid direct message frame: {error}"))?;
            self.complete_frame(
                message.source.clone(),
                message.destination.clone(),
                envelope,
                &message,
                now_ms,
                dtn,
            )
        }
    }

    /// Delivers a completed inbound message locally or queues relay forwarding.
    fn complete_frame(
        &mut self,
        source: String,
        destination: String,
        inbound_envelope: String,
        message: &EnvelopeMessage,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<IngestOutcome, String> {
        if message.expiry.secs().saturating_mul(1_000) <= now_ms {
            return Err(String::from("inbound message already expired"));
        }
        let id = message_id_hex(message.id);
        if self.messages.iter().any(|record| record.id == id) {
            return Ok(IngestOutcome::Accepted);
        }
        let created_ms = message.creation.secs().saturating_mul(1_000);
        let expires_ms = message.expiry.secs().saturating_mul(1_000);
        let body = String::from_utf8(message.body.clone())
            .map_err(|_| String::from("message body is not UTF-8"))?;
        if destination == self.local_id {
            if !self
                .messages
                .iter()
                .any(|record| record.id == id && record.direction == "inbound")
            {
                self.push_record(MessageRecord {
                    id,
                    direction: String::from("inbound"),
                    source,
                    destination,
                    body,
                    envelope: inbound_envelope,
                    status: String::from("received"),
                    fragments: 1,
                    created_ms,
                    expires_ms,
                });
            }
            return Ok(IngestOutcome::Received);
        }
        if !self.relay_enabled {
            return Ok(IngestOutcome::Accepted);
        }
        let outbound_e0 = self.auto_e0
            || self
                .peer_envelopes
                .get(&destination)
                .is_some_and(|envelope| envelope == "e0");
        let outbound_envelope = if outbound_e0 { "e0" } else { "e3" };
        let (fragments, status) = if outbound_e0 {
            let runtime = dtn.as_mut().ok_or_else(|| {
                String::from("E0 relay forwarding requires store-and-forward runtime")
            })?;
            let forward = EnvelopeMessage::new(
                source.clone(),
                destination.clone(),
                message.creation,
                message.expiry,
                message.priority,
                message.body.clone(),
            )
            .map_err(|error| error.to_string())?;
            let (count, _bytes) = runtime
                .enqueue_message(
                    &forward,
                    handle_for(&source).map_err(|error| error.to_string())?,
                    handle_for(&destination).map_err(|error| error.to_string())?,
                    now_ms,
                )
                .map_err(|error| error.to_string())?;
            (u32::try_from(count).unwrap_or(u32::MAX), "relay_queued")
        } else {
            (1_u32, "relay_queued")
        };
        if !self
            .messages
            .iter()
            .any(|record| record.id == id && record.direction == "relay")
        {
            self.push_record(MessageRecord {
                id,
                direction: String::from("relay"),
                source,
                destination,
                body,
                envelope: outbound_envelope.to_string(),
                status: status.to_string(),
                fragments,
                created_ms,
                expires_ms,
            });
        }
        Ok(IngestOutcome::Relayed)
    }

    /// Pushes one bounded record, pruning oldest rows when full.
    fn push_record(&mut self, record: MessageRecord) {
        if self.messages.len() >= MAX_MESSAGE_RECORDS {
            let excess = self
                .messages
                .len()
                .saturating_sub(MAX_MESSAGE_RECORDS.saturating_sub(1));
            self.messages.drain(0..excess);
        }
        self.messages.push(record);
    }
}

/// Outcome of processing one inbound frame.
enum IngestOutcome {
    /// Fragment accepted into reassembly.
    Accepted,
    /// Complete message delivered to local inbox.
    Received,
    /// Complete message queued for relay.
    Relayed,
}

/// Derives a stable E0 short handle from an endpoint identifier.
///
/// # Errors
///
/// Returns a crypto error if hashing fails.
pub fn handle_for(id: &str) -> Result<Handle, DaemonError> {
    let mut input = Vec::with_capacity(id.len().saturating_add(32));
    input.extend_from_slice(b"quantlinks.handle.v1");
    input.push(0);
    input.extend_from_slice(id.as_bytes());
    let digest =
        sha384(&input).map_err(|_| DaemonError::Operation(String::from("handle hash failed")))?;
    let bytes: [u8; 8] = digest
        .get(..8)
        .ok_or_else(|| DaemonError::Operation(String::from("handle digest too short")))?
        .try_into()
        .map_err(|_| DaemonError::Operation(String::from("handle digest mismatch")))?;
    Ok(Handle::from_bytes(bytes))
}

/// Renders a 16-byte message id as lowercase hex.
fn message_id_hex(id: net_dtn::BundleId) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(32);
    for byte in id.as_bytes() {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(first), Some(second)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*first));
            out.push(char::from(*second));
        }
    }
    out
}
