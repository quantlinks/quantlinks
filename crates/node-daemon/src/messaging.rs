// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::fs;
use std::path::{Path, PathBuf};

use net_api::{
    IngestMessageFramesResponse, ListMessagesResponse, MarkMessagesReadResponse, MessageFrame,
    MessageRecord, SendMessageResponse, TransmitMessagesResponse,
};
use net_constrained::{Handle, Parcel};
use net_crypto::hash::sha384;
use net_dtn::{BundlePriority, E0Reassembler, EnvelopeMessage, TaiTime, fragment_message_id};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;
use crate::workloads::DtnRuntime;

pub(crate) mod chat;
use chat::{ChatHeader, ChatLive, ChatState, MessageMeta};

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
/// Maximum learned remote peer envelope entries.
const MAX_PEER_ENVELOPES: usize = 256;
/// Learned peer envelope lifetime before expiry (24 hours).
const PEER_ENVELOPE_TTL_MS: u64 = 24 * 60 * 60 * 1_000;
/// Reserved control-message prefix for delivery/read receipts.
///
/// User bodies that begin with NUL are rejected, so a receipt can never be
/// confused with a user message while remaining a normal authenticated
/// envelope message on the wire.
const RECEIPT_PREFIX: &[u8] = b"\x00QLRECEIPT1\n";
/// Receipts are best-effort and expire quickly.
const RECEIPT_TTL_SECS: u64 = 3_600;

/// Composite key matching the reassembler's partial-message identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct PendingFragmentKey {
    /// Original message identifier bytes.
    message_id: [u8; 16],
    /// Source short handle bytes.
    source_handle: [u8; 8],
    /// Destination short handle bytes.
    destination_handle: [u8; 8],
    /// Original creation TAI seconds.
    creation_secs: u64,
    /// Original expiry TAI seconds.
    expiry_secs: u64,
    /// Original priority wire tag.
    priority: u8,
}

/// Fragment metadata retained until reassembly completes, expires, or evicts.
#[derive(Debug, Clone)]
struct PendingFragment {
    /// Inbound source endpoint identifier.
    source: String,
    /// Inbound destination endpoint identifier.
    destination: String,
    /// Absolute expiry derived from the fragment header.
    expires_ms: u64,
    /// Authenticated sender of the first fragment.
    peer: Option<String>,
}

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
    /// Inbound message ids for which a read receipt was already queued.
    #[serde(default)]
    read_receipts: BTreeSet<String>,
    /// Conversation, read, and tombstone state.
    #[serde(default)]
    chat: ChatState,
}

impl Default for StoredMessaging {
    fn default() -> Self {
        Self {
            local_id: String::from("local"),
            messages: Vec::new(),
            peer_envelopes: BTreeMap::new(),
            sent_fragments: BTreeMap::new(),
            read_receipts: BTreeSet::new(),
            chat: ChatState::default(),
        }
    }
}

/// Live daemon messaging runtime.
pub struct MessagingRuntime {
    /// Local endpoint identifier.
    local_id: String,
    /// Identity-derived mesh endpoint identifier accepted as a local address.
    local_endpoint: Option<String>,
    /// Whether this node's local access path is E0-only/constrained.
    auto_e0: bool,
    /// Whether this node is permitted to relay messages for other peers.
    relay_enabled: bool,
    /// Recent message records.
    messages: Vec<MessageRecord>,
    /// Learned remote peer envelope map (`peer -> e0/e3`).
    peer_envelopes: BTreeMap<String, String>,
    /// Last learned/refreshed timestamp for each remote peer envelope.
    peer_envelope_seen: BTreeMap<String, u64>,
    /// Per-message sent fragment progress.
    sent_fragments: BTreeMap<String, u32>,
    /// Inbound message ids for which a read receipt was already queued.
    read_receipts: BTreeSet<String>,
    /// Conversation, read, and tombstone state.
    chat: ChatState,
    /// Volatile event log and identity policy.
    live: ChatLive,
    /// Bounded E0 fragment reassembler.
    reassembler: E0Reassembler,
    /// Fragment source/destination metadata keyed by fragment metadata.
    pending_fragments: BTreeMap<PendingFragmentKey, PendingFragment>,
    /// Optional persistence path.
    persist_path: Option<PathBuf>,
    /// Whether in-memory persisted fields changed since the last save.
    dirty: bool,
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
            local_endpoint: None,
            auto_e0,
            relay_enabled: false,
            messages: Vec::new(),
            peer_envelopes: BTreeMap::new(),
            peer_envelope_seen: BTreeMap::new(),
            sent_fragments: BTreeMap::new(),
            read_receipts: BTreeSet::new(),
            chat: ChatState::default(),
            live: ChatLive::new(),
            reassembler,
            pending_fragments: BTreeMap::new(),
            persist_path,
            dirty: false,
        };
        runtime.load()?;
        Ok(runtime)
    }

    /// Returns the local endpoint identifier.
    #[must_use]
    pub fn local_id(&self) -> &str {
        &self.local_id
    }

    /// Sets the identity-derived mesh endpoint identifier accepted as a local
    /// destination alongside the configured display identity.
    pub fn set_local_endpoint(&mut self, endpoint: Option<String>) {
        self.local_endpoint = endpoint.map(|value| value.trim().to_ascii_lowercase());
    }

    /// Returns whether `destination` addresses this node (display id or endpoint).
    fn is_local_recipient(&self, destination: &str) -> bool {
        destination == self.local_id
            || self
                .local_endpoint
                .as_deref()
                .is_some_and(|endpoint| endpoint == destination.to_ascii_lowercase())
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
            self.dirty = true;
            self.persist_if_dirty()?;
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
            self.dirty = true;
            self.persist_if_dirty()?;
        }
        Ok(())
    }

    /// Writes pending persisted fields only when they changed since the last
    /// successful save.
    fn persist_if_dirty(&mut self) -> Result<(), DaemonError> {
        if !self.dirty {
            return Ok(());
        }
        self.save()?;
        self.dirty = false;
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
        self.peer_envelope_seen = self
            .peer_envelopes
            .keys()
            .map(|peer| (peer.clone(), 0_u64))
            .collect();
        if self.peer_envelopes.len() > MAX_PEER_ENVELOPES {
            let excess = self.peer_envelopes.len().saturating_sub(MAX_PEER_ENVELOPES);
            let stale: Vec<String> = self.peer_envelopes.keys().take(excess).cloned().collect();
            for peer in stale {
                let _removed_envelope = self.peer_envelopes.remove(&peer);
                let _removed_seen = self.peer_envelope_seen.remove(&peer);
            }
        }
        self.sent_fragments = stored.sent_fragments;
        self.read_receipts = stored.read_receipts;
        self.chat = stored.chat;
        self.migrate_chat();
        self.prune_read_receipts();
        Ok(())
    }

    /// Removes read receipts whose message records are no longer retained.
    fn prune_read_receipts(&mut self) {
        let retained: BTreeSet<&str> = self
            .messages
            .iter()
            .map(|record| record.id.as_str())
            .collect();
        let before = self.read_receipts.len();
        self.read_receipts
            .retain(|id| retained.contains(id.as_str()));
        let metas = self.chat.meta.len();
        self.chat
            .meta
            .retain(|id, _| retained.contains(id.as_str()));
        self.sent_fragments
            .retain(|id, _| retained.contains(id.as_str()));
        if self.read_receipts.len() != before || self.chat.meta.len() != metas {
            self.dirty = true;
        }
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
            read_receipts: self.read_receipts.clone(),
            chat: self.chat.clone(),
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
        self.send_inner(
            destination,
            body,
            ChatHeader::default(),
            false,
            expires_in_secs,
            now_ms,
            dtn,
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "one internal send path shared by plain and structured messages"
    )]
    fn send_inner(
        &mut self,
        destination: &str,
        body: &str,
        header: ChatHeader,
        hold: bool,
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
        if (body.is_empty() && header.attachments.is_empty())
            || body.len() > MAX_LIVE_MESSAGE_BODY_BYTES
        {
            return Err(DaemonError::InvalidConfig(String::from(
                "message body must be 1-65536 bytes",
            )));
        }
        if body.starts_with('\0') {
            return Err(DaemonError::InvalidConfig(String::from(
                "message body must not start with a reserved control prefix",
            )));
        }
        let wire = header.encode(body)?;
        if self.is_local_recipient(destination_name) {
            let envelope = if self.auto_e0 { "e0" } else { "e3" };
            let now_secs = now_ms.div_ceil(1_000);
            let ttl = Self::resolve_ttl(expires_in_secs, dtn.as_ref());
            let expires_ms = now_secs.saturating_add(ttl).saturating_mul(1_000);
            let message = chat::unique(EnvelopeMessage::with_ttl(
                self.local_id.clone(),
                destination_name,
                TaiTime::new(now_secs),
                ttl,
                BundlePriority::Normal,
                wire.into_bytes(),
            )?)?;
            let id = message_id_hex(message.id);
            self.store_message(
                MessageRecord {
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
                },
                MessageMeta {
                    conversation: String::from(chat::SELF_CONVERSATION),
                    received_ms: now_ms,
                    read: true,
                    reply_to: header.reply_to,
                    attachments: header.attachments,
                    ..MessageMeta::default()
                },
            );
            self.persist_if_dirty()?;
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
        let resolved = self.resolve_destination(destination_name)?;
        let destination_name = resolved.as_str();
        let outgoing_e0 = self.uses_e0(destination_name);
        let envelope = if outgoing_e0 { "e0" } else { "e3" };
        let now_secs = now_ms.div_ceil(1_000);
        let ttl = Self::resolve_ttl(expires_in_secs, dtn.as_ref());
        let message = chat::unique(EnvelopeMessage::with_ttl(
            self.local_id.clone(),
            destination_name,
            TaiTime::new(now_secs),
            ttl,
            BundlePriority::Normal,
            wire.into_bytes(),
        )?)?;
        let id = message_id_hex(message.id);
        let expires_ms = message.expiry.secs().saturating_mul(1_000);
        let (fragments, queued_bytes) = if outgoing_e0 {
            let runtime = dtn.as_mut().ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "E0 store-and-forward runtime is not configured",
                ))
            })?;
            if hold {
                (1_u32, u64::try_from(message.body.len()).unwrap_or(u64::MAX))
            } else {
                let (count, bytes) = runtime.enqueue_message(
                    &message,
                    handle_for(&self.local_id)?,
                    handle_for(destination_name)?,
                    now_ms,
                )?;
                (u32::try_from(count).unwrap_or(u32::MAX), bytes)
            }
        } else {
            let bytes = u64::try_from(message.encode()?.len()).unwrap_or(u64::MAX);
            (1_u32, bytes)
        };
        let mut meta = Self::outbound_meta(destination_name, now_ms);
        meta.reply_to = header.reply_to;
        meta.attachments = header.attachments;
        meta.held = hold;
        self.store_message(
            MessageRecord {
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
            },
            meta,
        );
        self.persist_if_dirty()?;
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
    ///
    /// Listing the inbox does not acknowledge messages as read. Call
    /// [`Self::mark_messages_read`] after the operator opens a conversation.
    /// Internal receipt control records, relay custody, and messages from
    /// blocked peers are never exposed in the response.
    #[allow(
        clippy::too_many_arguments,
        reason = "inbox listing carries store snapshot fields plus the receipt clock and DTN runtime"
    )]
    pub fn list_messages(
        &mut self,
        _now_ms: u64,
        _dtn: &mut Option<DtnRuntime>,
        custody_entries: u32,
        store_location: &Path,
        store_bytes: u64,
        store_max_bytes: u64,
        store_expiry_secs: u64,
    ) -> Result<ListMessagesResponse, DaemonError> {
        self.persist_if_dirty()?;
        Ok(ListMessagesResponse {
            local_id: self.local_id.clone(),
            messages: self.visible(),
            custody_entries,
            store_forward_location: store_location.display().to_string(),
            store_forward_bytes: store_bytes,
            store_forward_max_bytes: store_max_bytes,
            store_forward_message_expiry_secs: store_expiry_secs,
        })
    }

    /// Marks inbound messages as read and queues one receipt per new acknowledgement.
    ///
    /// Unknown ids and non-inbound records are ignored. Already-read messages
    /// are not queued again.
    ///
    /// # Errors
    ///
    /// Returns persistence errors after queueing receipts.
    pub fn mark_messages_read(
        &mut self,
        message_ids: &[String],
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<MarkMessagesReadResponse, DaemonError> {
        let mut marked = 0_u32;
        for id in message_ids {
            let Some(record) = self
                .messages
                .iter()
                .find(|record| record.id == *id && record.direction == "inbound")
            else {
                continue;
            };
            let (target, source) = self.receipt_target(record);
            let newly_read = self.set_read(id);
            let queued = if !self.read_receipts.contains(id)
                && !self.is_self(id)
                && !self.relay_refused(&source)
                && self
                    .enqueue_receipt(b'R', &target, &source, now_ms, dtn)
                    .is_ok()
            {
                let _inserted = self.read_receipts.insert(id.clone());
                self.dirty = true;
                true
            } else {
                false
            };
            if newly_read || queued {
                marked = marked.saturating_add(1);
            }
        }
        self.persist_if_dirty()?;
        Ok(MarkMessagesReadResponse { marked })
    }

    /// Removes locally stored messages by id.
    ///
    /// # Errors
    ///
    /// Returns persistence errors.
    pub fn delete_messages(&mut self, message_ids: &[String]) -> Result<u32, DaemonError> {
        let before = self.messages.len();
        let doomed: BTreeSet<&str> = message_ids.iter().map(String::as_str).collect();
        for id in &doomed {
            self.bury(id);
        }
        self.messages
            .retain(|record| !doomed.contains(record.id.as_str()));
        self.prune_read_receipts();
        let deleted = u32::try_from(before.saturating_sub(self.messages.len())).unwrap_or(u32::MAX);
        if deleted > 0 {
            self.dirty = true;
        }
        self.persist_if_dirty()?;
        Ok(deleted)
    }

    /// Queues one internal delivery (`D`) or read (`R`) receipt message.
    fn enqueue_receipt(
        &mut self,
        kind: u8,
        target_id: &str,
        destination: &str,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<(), DaemonError> {
        if destination.is_empty() || destination.len() > 256 {
            return Err(DaemonError::InvalidConfig(String::from(
                "invalid receipt destination",
            )));
        }
        let body = format!(
            "{}{}:{}\n",
            String::from_utf8_lossy(RECEIPT_PREFIX),
            char::from(kind),
            target_id
        );
        let duplicate = self.messages.iter().any(|record| {
            record.direction == "receipt"
                && record.body == body
                && matches!(record.status.as_str(), "queued" | "transmitting")
        });
        if duplicate {
            return Ok(());
        }
        let outgoing_e0 = self.auto_e0
            || self
                .peer_envelopes
                .get(destination)
                .is_some_and(|envelope| envelope == "e0");
        let envelope = if outgoing_e0 { "e0" } else { "e3" };
        let now_secs = now_ms.div_ceil(1_000);
        let message = chat::unique(EnvelopeMessage::with_ttl(
            self.local_id.clone(),
            destination,
            TaiTime::new(now_secs),
            RECEIPT_TTL_SECS,
            BundlePriority::Normal,
            body.as_bytes().to_vec(),
        )?)?;
        let id = message_id_hex(message.id);
        let expires_ms = message.expiry.secs().saturating_mul(1_000);
        let fragments = if outgoing_e0 {
            let runtime = dtn.as_mut().ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "E0 store-and-forward runtime is not configured",
                ))
            })?;
            let (count, _bytes) = runtime.enqueue_message(
                &message,
                handle_for(&self.local_id)?,
                handle_for(destination)?,
                now_ms,
            )?;
            u32::try_from(count).unwrap_or(u32::MAX)
        } else {
            let _encoded_len = message.encode()?.len();
            1_u32
        };
        self.push_record(MessageRecord {
            id,
            direction: String::from("receipt"),
            source: self.local_id.clone(),
            destination: destination.to_string(),
            body,
            envelope: envelope.to_string(),
            status: String::from("queued"),
            fragments,
            created_ms: now_ms,
            expires_ms,
        });
        Ok(())
    }

    /// Applies one inbound receipt control message to outbound records.
    fn apply_receipt(&mut self, peer: Option<&str>, source: &str, destination: &str, body: &[u8]) {
        if !self.is_local_recipient(destination) {
            return;
        }
        let Some(rest) = body.strip_prefix(RECEIPT_PREFIX) else {
            return;
        };
        let Ok(text) = core::str::from_utf8(rest) else {
            return;
        };
        let Some(line) = text.lines().next() else {
            return;
        };
        let Some((kind, target)) = line.split_once(':') else {
            return;
        };
        if target.is_empty()
            || target.len() > 64
            || !target.bytes().all(|byte| byte.is_ascii_hexdigit())
        {
            return;
        }
        let matching_indexes: Vec<usize> = self
            .messages
            .iter()
            .enumerate()
            .filter(|(_, record)| {
                record.direction == "outbound"
                    && record.id == target
                    && self.receipt_allowed(record, peer, source)
            })
            .map(|(index, _)| index)
            .collect();
        for index in matching_indexes {
            let Some(record) = self.messages.get_mut(index) else {
                continue;
            };
            if matches!(record.status.as_str(), "expired" | "failed") {
                continue;
            }
            let next = match kind {
                "D" => {
                    if matches!(record.status.as_str(), "read" | "delivered") {
                        None
                    } else {
                        Some("delivered")
                    }
                }
                "R" => {
                    if record.status == "read" {
                        None
                    } else {
                        Some("read")
                    }
                }
                _ => None,
            };
            if let Some(status) = next {
                record.status = String::from(status);
                self.dirty = true;
                self.emit("status", target);
            }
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
        let before = self.statuses();
        let limit_frames = if max_frames == 0 {
            DEFAULT_TRANSMIT_BATCH
        } else {
            max_frames.min(MAX_TRANSMIT_BATCH)
        };
        let mut changed = self.expire_peer_envelopes(now_ms);
        let mut limit = usize::try_from(limit_frames).unwrap_or(256);
        for record in &mut self.messages {
            if matches!(record.status.as_str(), "queued" | "relay_queued")
                && record.expires_ms <= now_ms
            {
                record.status = String::from("expired");
                changed = true;
            }
        }
        let mut frames = Vec::new();
        if let Some(runtime) = dtn.as_mut() {
            let has_e0_candidates = self.messages.iter().any(|record| {
                record.envelope == "e0"
                    && matches!(
                        record.status.as_str(),
                        "queued" | "relay_queued" | "transmitting"
                    )
            });
            while has_e0_candidates && frames.len() < limit {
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
                changed = true;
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
        for index in 0..self.messages.len() {
            if frames.len() >= usize::try_from(limit_frames).unwrap_or(256) {
                break;
            }
            let record = &self.messages[index];
            if record.envelope != "e3"
                || !matches!(record.status.as_str(), "queued" | "relay_queued")
                || self.withheld(record)
            {
                continue;
            }
            let wire = self.body_for_wire(record)?;
            let message = chat::restore_id(chat::rebuild(record, &wire)?, &record.id);
            let bytes = message.encode()?;
            let record = &mut self.messages[index];
            frames.push(MessageFrame {
                message_id: record.id.clone(),
                source: record.source.clone(),
                destination: record.destination.clone(),
                envelope: String::from("e3"),
                bytes,
            });
            record.status = String::from("transmitted");
            changed = true;
        }
        let remaining = dtn
            .as_ref()
            .and_then(|runtime| runtime.accounting().ok())
            .map_or(0, |accounting| {
                u32::try_from(accounting.entries).unwrap_or(u32::MAX)
            });
        if changed {
            self.dirty = true;
            self.emit_status_changes(before);
        }
        self.persist_if_dirty()?;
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
        self.ingest_inner(None, frames, now_ms, dtn)
    }

    fn ingest_inner(
        &mut self,
        peer: Option<&str>,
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
        self.expire_peer_envelopes(now_ms);
        let _expired_reassembly = self.reassembler.expire(now_ms);
        self.prune_pending_fragments(now_ms);
        for frame in frames {
            match self.ingest_one(peer, frame, now_ms, dtn) {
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
        self.persist_if_dirty()?;
        Ok(response)
    }

    /// Processes one inbound frame.
    fn ingest_one(
        &mut self,
        link_peer: Option<&str>,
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
        // A forwarder vouches only for itself, so relayed frames carry no
        // authenticated sender.
        let peer = link_peer.filter(|_| !frame.message_id.starts_with(chat::RELAYED_MARK));
        if link_peer.is_some_and(|link| self.inbound_refused(Some(link), &frame.source))
            || self.inbound_refused(peer, &frame.source)
        {
            return Err(String::from("sender is blocked"));
        }
        let envelope = frame.envelope.trim().to_ascii_lowercase();
        if !matches!(envelope.as_str(), "e0" | "e1" | "e2" | "e3") {
            return Err(format!("unsupported frame envelope {}", frame.envelope));
        }
        if envelope == "e0" {
            let parcel = Parcel::decode(&frame.bytes)
                .map_err(|error| format!("invalid E0 parcel frame: {error}"))?;
            let _message_id = fragment_message_id(&parcel)
                .map_err(|error| format!("invalid E0 fragment header: {error}"))?;
            let pending_key = fragment_pending_key(&parcel)
                .ok_or_else(|| String::from("invalid E0 fragment header"))?;
            let expires_ms = pending_key.expiry_secs.saturating_mul(1_000);
            if parcel.envelope.expiry_ms <= now_ms || expires_ms <= now_ms {
                return Err(String::from("E0 fragment already expired"));
            }
            if self
                .pending_fragments
                .get(&pending_key)
                .is_some_and(|pending| pending.peer.as_deref() != peer)
            {
                return Err(String::from("E0 fragment sender mismatch"));
            }
            let existed = self.pending_fragments.contains_key(&pending_key);
            let reassembler_full = self.reassembler.pending_messages() >= MAX_REASSEMBLY_MESSAGES;
            let evicted_key = if existed || !reassembler_full {
                None
            } else {
                self.pending_fragments
                    .iter()
                    .min_by_key(|(key, _)| (key.expiry_secs, key.creation_secs))
                    .map(|(key, _)| *key)
            };
            let pending_before = self.reassembler.pending_messages();
            let completed_result = self.reassembler.push(&parcel, now_ms);
            let pending_after = self.reassembler.pending_messages();
            if let Some(victim_key) = evicted_key
                && (completed_result.is_ok() || pending_after < pending_before)
            {
                let _evicted = self.pending_fragments.remove(&victim_key);
            }
            let completed =
                completed_result.map_err(|error| format!("E0 reassembly rejected: {error}"))?;
            let Some(done) = completed else {
                // Record fragment metadata only after the reassembler accepts the
                // fragment; rejected or quota-overflow frames leave no state.
                let _entry = self
                    .pending_fragments
                    .entry(pending_key)
                    .or_insert_with(|| PendingFragment {
                        source: frame.source.clone(),
                        destination: frame.destination.clone(),
                        expires_ms,
                        peer: peer.map(ToString::to_string),
                    });
                return Ok(IngestOutcome::Accepted);
            };
            let completed_key = completed_pending_key(&done);
            let (source, destination) = self.pending_fragments.remove(&completed_key).map_or_else(
                || (frame.source.clone(), frame.destination.clone()),
                |pending| (pending.source, pending.destination),
            );
            let body = String::from_utf8(done.body)
                .map_err(|_| String::from("E0 message body is not UTF-8"))?;
            let message = EnvelopeMessage::new(
                source.clone(),
                destination.clone(),
                done.creation,
                done.expiry,
                done.priority,
                body.into_bytes(),
            )
            .and_then(|message| message.with_id(done.id))
            .map_err(|error| format!("invalid reassembled message: {error}"))?;
            self.complete_frame(
                peer,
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
            if frame.source != message.source || frame.destination != message.destination {
                return Err(String::from("frame envelope metadata mismatch"));
            }
            self.complete_frame(
                peer,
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
    #[allow(
        clippy::too_many_arguments,
        reason = "completed frames carry sender, addressing, and runtime context"
    )]
    fn complete_frame(
        &mut self,
        peer: Option<&str>,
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
        let created_ms = message.creation.secs().saturating_mul(1_000);
        let expires_ms = message.expiry.secs().saturating_mul(1_000);
        if message.body.starts_with(RECEIPT_PREFIX) {
            self.apply_receipt(peer, &source, &destination, &message.body);
            return Ok(IngestOutcome::Accepted);
        }
        let body = String::from_utf8(message.body.clone())
            .map_err(|_| String::from("message body is not UTF-8"))?;
        if self.is_local_recipient(&destination) {
            let (header, text) = Self::split_body(&body)?;
            let conversation = peer.map_or_else(
                || chat::unverified_conversation(&source),
                ToString::to_string,
            );
            let Some((local, wire_id)) = self.admit_id(&id, &conversation)? else {
                return Ok(IngestOutcome::Accepted);
            };
            if let Some(peer) = peer {
                self.learn_peer_envelope(peer, &inbound_envelope, now_ms);
            }
            if chat::as_endpoint(&source).is_none() || peer.is_none() {
                self.learn_peer_envelope(&source, &inbound_envelope, now_ms);
            }
            self.store_message(
                MessageRecord {
                    id: local,
                    direction: String::from("inbound"),
                    source: source.clone(),
                    destination,
                    body: text,
                    envelope: inbound_envelope,
                    status: String::from("received"),
                    fragments: 1,
                    created_ms,
                    expires_ms,
                },
                MessageMeta {
                    conversation,
                    endpoint: peer.unwrap_or_default().to_string(),
                    wire_id,
                    received_ms: now_ms,
                    reply_to: header.reply_to,
                    attachments: header.attachments,
                    ..MessageMeta::default()
                },
            );
            let reply_to = peer.unwrap_or(&source);
            if let Err(_error) = self.enqueue_receipt(b'D', &id, reply_to, now_ms, dtn) {
                // Delivery still succeeds; the receipt is best-effort and
                // will not block inbound message custody.
            }
            return Ok(IngestOutcome::Received);
        }
        if self.messages.iter().any(|record| record.id == id) {
            return Ok(IngestOutcome::Accepted);
        }
        if !body.starts_with('\0') && (chat::as_endpoint(&source).is_none() || peer.is_none()) {
            self.learn_peer_envelope(&source, &inbound_envelope, now_ms);
        }
        if !self.relay_enabled || self.relay_refused(&destination) {
            return Ok(IngestOutcome::Accepted);
        }
        let outbound_e0 = self.uses_e0(&destination);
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
            .and_then(|forward| forward.with_id(message.id))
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
        Ok(IngestOutcome::Relayed)
    }

    /// Expires learned peer envelope entries older than the retention TTL.
    fn expire_peer_envelopes(&mut self, now_ms: u64) -> bool {
        let before = self.peer_envelopes.len();
        // Loaded entries are seeded without a wall-clock observation time; treat
        // them as observed now rather than expiring them on the first tick.
        for seen_at in self.peer_envelope_seen.values_mut() {
            if *seen_at == 0 && now_ms != 0 {
                *seen_at = now_ms;
            }
        }
        let seen = &self.peer_envelope_seen;
        self.peer_envelopes.retain(|peer, _| {
            seen.get(peer)
                .is_some_and(|seen_at| seen_at.saturating_add(PEER_ENVELOPE_TTL_MS) > now_ms)
        });
        self.peer_envelope_seen
            .retain(|peer, _| self.peer_envelopes.contains_key(peer));
        let changed = self.peer_envelopes.len() != before;
        if changed {
            self.dirty = true;
        }
        changed
    }

    /// Learns one validated peer envelope while keeping the map bounded.
    fn learn_peer_envelope(&mut self, peer: &str, envelope: &str, now_ms: u64) {
        if peer.is_empty() || peer.len() > 256 || peer.chars().any(char::is_control) {
            return;
        }
        self.expire_peer_envelopes(now_ms);
        if !self.peer_envelopes.contains_key(peer)
            && self.peer_envelopes.len() >= MAX_PEER_ENVELOPES
        {
            let oldest = self
                .peer_envelope_seen
                .iter()
                .min_by_key(|(_, seen)| **seen)
                .map(|(key, _)| key.clone())
                .or_else(|| self.peer_envelopes.keys().next().cloned());
            if let Some(evicted_peer) = oldest {
                let _removed_envelope = self.peer_envelopes.remove(&evicted_peer);
                let _removed_seen = self.peer_envelope_seen.remove(&evicted_peer);
                self.dirty = true;
            }
        }
        let previous_envelope = self
            .peer_envelopes
            .insert(peer.to_string(), envelope.to_string());
        if previous_envelope.as_deref() != Some(envelope) {
            self.dirty = true;
        }
        let _previous_seen = self.peer_envelope_seen.insert(peer.to_string(), now_ms);
    }

    /// Drops fragment metadata for partial messages that have expired.
    fn prune_pending_fragments(&mut self, now_ms: u64) {
        self.pending_fragments
            .retain(|_, pending| pending.expires_ms > now_ms);
    }

    /// Pushes one bounded record, pruning oldest rows when full.
    fn push_record(&mut self, record: MessageRecord) {
        if record.direction == "receipt" {
            self.messages
                .retain(|entry| !(entry.direction == "receipt" && entry.status == "transmitted"));
        }
        if record.direction == "relay"
            && self
                .messages
                .iter()
                .filter(|entry| entry.direction == "relay")
                .count()
                >= chat::MAX_RELAY_RECORDS
            && let Some(oldest) = self
                .messages
                .iter()
                .position(|entry| entry.direction == "relay")
        {
            let _evicted = self.messages.remove(oldest);
        }
        // Relay custody gives way before the user's own history.
        let mut retained: usize = self.messages.iter().map(|entry| entry.body.len()).sum();
        retained = retained.saturating_add(record.body.len());
        while !self.messages.is_empty()
            && (self.messages.len() >= MAX_MESSAGE_RECORDS || retained > chat::MAX_RETAINED_BYTES)
        {
            let victim = self
                .messages
                .iter()
                .position(|entry| entry.direction == "relay")
                .unwrap_or(0);
            retained = retained.saturating_sub(self.messages.remove(victim).body.len());
        }
        self.messages.push(record);
        self.prune_read_receipts();
        self.dirty = true;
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

/// Extracts the absolute expiry from a validated E0 fragment header.
fn fragment_pending_key(parcel: &Parcel) -> Option<PendingFragmentKey> {
    const MESSAGE_ID_OFFSET: usize = 0;
    const CREATION_OFFSET: usize = 20;
    const EXPIRY_OFFSET: usize = 28;
    const PRIORITY_OFFSET: usize = 36;
    const HEADER_BYTES: usize = 37;
    let payload = &parcel.payload;
    if payload.len() < HEADER_BYTES {
        return None;
    }
    let message_id: [u8; 16] = payload
        .get(MESSAGE_ID_OFFSET..MESSAGE_ID_OFFSET + 16)?
        .try_into()
        .ok()?;
    let creation_secs = u64::from_be_bytes(
        payload
            .get(CREATION_OFFSET..CREATION_OFFSET + 8)?
            .try_into()
            .ok()?,
    );
    let expiry_secs = u64::from_be_bytes(
        payload
            .get(EXPIRY_OFFSET..EXPIRY_OFFSET + 8)?
            .try_into()
            .ok()?,
    );
    let priority = payload.get(PRIORITY_OFFSET).copied()?;
    Some(PendingFragmentKey {
        message_id,
        source_handle: *parcel.envelope.source.as_bytes(),
        destination_handle: *parcel.envelope.destination.as_bytes(),
        creation_secs,
        expiry_secs,
        priority,
    })
}

/// Builds the pending-fragment key for a completed reassembled message.
const fn completed_pending_key(done: &net_dtn::ReassembledMessage) -> PendingFragmentKey {
    PendingFragmentKey {
        message_id: *done.id.as_bytes(),
        source_handle: *done.source_handle.as_bytes(),
        destination_handle: *done.destination_handle.as_bytes(),
        creation_secs: done.creation.secs(),
        expiry_secs: done.expiry.secs(),
        priority: done.priority.to_u8(),
    }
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "messaging regression tests assert bounded map retention and expiry"
    )]

    use alloc::vec;

    use net_dtn::{BundlePriority, EnvelopeMessage, TaiTime, fragment_message_for_e0};

    use super::*;

    fn e0_frame(sequence: u64, body: Vec<u8>) -> MessageFrame {
        let message = EnvelopeMessage::new(
            "moon",
            "desktop",
            TaiTime::new(1),
            TaiTime::new(3_600),
            BundlePriority::Normal,
            body,
        )
        .unwrap();
        let parcels = fragment_message_for_e0(
            &message,
            handle_for("moon").unwrap(),
            handle_for("desktop").unwrap(),
            sequence,
        )
        .unwrap();
        let first = parcels.first().unwrap();
        MessageFrame {
            message_id: String::from("frag"),
            source: String::from("moon"),
            destination: String::from("desktop"),
            envelope: String::from("e0"),
            bytes: first.encode().unwrap(),
        }
    }

    #[test]
    fn pending_fragments_follow_reassembler_quota_and_expiry() {
        let mut runtime = MessagingRuntime::open("desktop", None, false).unwrap();
        for sequence in 0..u64::try_from(MAX_REASSEMBLY_MESSAGES + 32).unwrap() {
            let mut body = vec![7_u8; 300];
            body[..8].copy_from_slice(&sequence.to_be_bytes());
            let _response = runtime
                .ingest_frames(&[e0_frame(sequence, body)], 1_000, &mut None)
                .unwrap();
        }
        assert_eq!(
            runtime.reassembler.pending_messages(),
            MAX_REASSEMBLY_MESSAGES
        );
        assert_eq!(runtime.pending_fragments.len(), MAX_REASSEMBLY_MESSAGES);

        let _response = runtime.ingest_frames(&[], 3_600_000, &mut None).unwrap();
        assert_eq!(runtime.reassembler.pending_messages(), 0);
        assert!(runtime.pending_fragments.is_empty());
    }

    #[test]
    fn peer_envelopes_are_bounded_and_expire() {
        let mut runtime = MessagingRuntime::open("desktop", None, false).unwrap();
        let now_ms = 1_000_000;
        for index in 0..(MAX_PEER_ENVELOPES + 32) {
            let source = format!("peer-{index}");
            let message = EnvelopeMessage::new(
                source.clone(),
                "desktop",
                TaiTime::new(1_000),
                TaiTime::new(2_000),
                BundlePriority::Normal,
                format!("body-{index}").into_bytes(),
            )
            .unwrap();
            let frame = MessageFrame {
                message_id: String::from("direct"),
                source,
                destination: String::from("desktop"),
                envelope: String::from("e3"),
                bytes: message.encode().unwrap(),
            };
            let _response = runtime.ingest_frames(&[frame], now_ms, &mut None).unwrap();
        }
        assert_eq!(runtime.peer_envelopes.len(), MAX_PEER_ENVELOPES);
        assert_eq!(runtime.peer_envelope_seen.len(), MAX_PEER_ENVELOPES);

        let _response = runtime
            .ingest_frames(&[], now_ms.saturating_add(PEER_ENVELOPE_TTL_MS), &mut None)
            .unwrap();
        assert!(runtime.peer_envelopes.is_empty());
        assert!(runtime.peer_envelope_seen.is_empty());

        let invalid = MessageFrame {
            message_id: String::from("bad"),
            source: String::from("poison"),
            destination: String::from("desktop"),
            envelope: String::from("e3"),
            bytes: vec![0_u8; 8],
        };
        let response = runtime
            .ingest_frames(&[invalid], now_ms, &mut None)
            .unwrap();
        assert_eq!(response.rejected, 1);
        assert!(!runtime.peer_envelopes.contains_key("poison"));
    }

    #[test]
    fn loaded_peer_envelopes_survive_restart_with_unix_clock() {
        let dir = std::env::temp_dir().join(format!(
            "quantlinks-messaging-reload-{}",
            std::process::id()
        ));
        let _removed = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("messaging.json");
        let stored = StoredMessaging {
            local_id: String::from("desktop"),
            messages: Vec::new(),
            peer_envelopes: BTreeMap::from([(String::from("field-peer"), String::from("e0"))]),
            sent_fragments: BTreeMap::new(),
            read_receipts: BTreeSet::new(),
            chat: ChatState::default(),
        };
        fs::write(&path, serde_json::to_vec(&stored).unwrap()).unwrap();
        let mut runtime = MessagingRuntime::open("desktop", Some(path), false).unwrap();
        let now_ms = 1_700_000_000_000_u64;
        let _changed = runtime.expire_peer_envelopes(now_ms);
        assert_eq!(
            runtime.peer_envelopes.get("field-peer").map(String::as_str),
            Some("e0")
        );
        let _cleanup_removed = fs::remove_dir_all(&dir);
    }
    #[test]
    fn delivery_and_read_receipts_advance_outbound_status() {
        let mut alice = MessagingRuntime::open("alice", None, false).unwrap();
        let mut bob = MessagingRuntime::open("bob", None, false).unwrap();
        let sent = alice
            .send_message("bob", "hello bob", 0, 1_000, &mut None)
            .unwrap();
        assert_eq!(sent.status, "queued");
        let frames = alice
            .transmit_messages(2_000, 16, &mut None)
            .unwrap()
            .frames;
        assert_eq!(frames.len(), 1);
        let outcome = bob.ingest_frames(&frames, 3_000, &mut None).unwrap();
        assert_eq!(outcome.received, 1);
        let bob_listing = bob
            .list_messages(3_100, &mut None, 0, Path::new("<memory>"), 0, 0, 0)
            .unwrap();
        assert_eq!(bob_listing.messages.len(), 1);
        assert_eq!(bob_listing.messages[0].body, "hello bob");
        let listed_frames = bob.transmit_messages(3_150, 16, &mut None).unwrap().frames;
        assert_eq!(
            listed_frames.len(),
            1,
            "listing the inbox must not queue a read receipt"
        );
        let _delivered = alice
            .ingest_frames(&listed_frames, 3_160, &mut None)
            .unwrap();
        let marked = bob
            .mark_messages_read(&[bob_listing.messages[0].id.clone()], 3_180, &mut None)
            .unwrap();
        assert_eq!(marked.marked, 1);
        let read_frames = bob.transmit_messages(3_200, 16, &mut None).unwrap().frames;
        assert_eq!(read_frames.len(), 1, "expected a read receipt after mark");
        let _ignored = alice.ingest_frames(&read_frames, 3_300, &mut None).unwrap();
        let alice_listing = alice
            .list_messages(3_400, &mut None, 0, Path::new("<memory>"), 0, 0, 0)
            .unwrap();
        let sent_record = alice_listing
            .messages
            .iter()
            .find(|entry| entry.id == sent.message_id)
            .unwrap();
        assert_eq!(sent_record.status, "read");

        let mut alice_ep = MessagingRuntime::open("alice", None, false).unwrap();
        let sent_ep = alice_ep
            .send_message(
                "4c5aa28c9c651f6e35be1ff86b158aaf",
                "hello endpoint",
                0,
                4_000,
                &mut None,
            )
            .unwrap();
        let endpoint_frames = alice_ep
            .transmit_messages(4_100, 16, &mut None)
            .unwrap()
            .frames;
        let mut bob_ep = MessagingRuntime::open("bob", None, false).unwrap();
        bob_ep.set_local_endpoint(Some(String::from("4c5aa28c9c651f6e35be1ff86b158aaf")));
        assert_eq!(
            bob_ep
                .ingest_frames(&endpoint_frames, 4_200, &mut None)
                .unwrap()
                .received,
            1
        );
        let receipt_frames = bob_ep
            .transmit_messages(4_300, 16, &mut None)
            .unwrap()
            .frames;
        // An unauthenticated receipt cannot confirm an endpoint-addressed message.
        let _forged = alice_ep
            .ingest_frames(&receipt_frames, 4_350, &mut None)
            .unwrap();
        assert_eq!(alice_ep.records()[0].status, "transmitted");
        let _applied = alice_ep
            .ingest_from(
                "4c5aa28c9c651f6e35be1ff86b158aaf",
                &receipt_frames,
                4_400,
                &mut None,
            )
            .unwrap();
        let endpoint_listing = alice_ep
            .list_messages(4_500, &mut None, 0, Path::new("<memory>"), 0, 0, 0)
            .unwrap();
        let endpoint_record = endpoint_listing
            .messages
            .iter()
            .find(|entry| entry.id == sent_ep.message_id)
            .unwrap();
        assert_eq!(endpoint_record.status, "delivered");
        // Receipt control records never surface as user messages.
        assert!(
            alice_listing
                .messages
                .iter()
                .all(|entry| !entry.body.starts_with('\0'))
        );
        let rejected = alice.send_message("bob", "\0QLRECEIPT1\nD:00", 0, 3_500, &mut None);
        assert!(rejected.is_err());
    }

    #[test]
    fn read_receipts_are_pruned_with_the_message_window() {
        let mut runtime = MessagingRuntime::open("desktop", None, false).unwrap();
        let total = MAX_MESSAGE_RECORDS + 32;
        for index in 0..total {
            let id = format!("message-{index}");
            let _inserted = runtime.read_receipts.insert(id.clone());
            runtime.push_record(MessageRecord {
                id,
                direction: String::from("inbound"),
                source: String::from("peer"),
                destination: String::from("desktop"),
                body: String::from("body"),
                envelope: String::from("e3"),
                status: String::from("received"),
                fragments: 1,
                created_ms: 1_000,
                expires_ms: 100_000,
            });
        }
        assert_eq!(runtime.messages.len(), MAX_MESSAGE_RECORDS);
        assert_eq!(runtime.read_receipts.len(), MAX_MESSAGE_RECORDS);
        assert!(
            runtime
                .read_receipts
                .iter()
                .all(|id| runtime.messages.iter().any(|record| &record.id == id)),
            "read_receipts must not retain ids whose message records were pruned"
        );
    }
}
