// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Conversation identity, per-message state, events, and tombstones layered
//! over the messaging runtime.
#![allow(
    dead_code,
    clippy::pedantic,
    clippy::nursery,
    clippy::as_conversions,
    clippy::shadow_same,
    clippy::redundant_pub_crate,
    clippy::let_underscore_untyped,
    clippy::let_underscore_must_use,
    unused_qualifications,
    reason = "internal conversation plumbing shares crate-visible helpers with the chat workflow"
)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use net_api::{IngestMessageFramesResponse, MessageFrame, MessageRecord, SendMessageResponse};
use net_dtn::{BundleId, BundlePriority, EnvelopeMessage, TaiTime};
use serde::{Deserialize, Serialize};

use super::{MessagingRuntime, handle_for, message_id_hex};
use crate::error::DaemonError;
use crate::workloads::DtnRuntime;
use crate::workspace::ContactStore;

/// Conversation holding messages this node sent to itself.
pub(crate) const SELF_CONVERSATION: &str = "self";
/// Prefix of conversations whose peer was never authenticated.
pub(crate) const UNVERIFIED_PREFIX: &str = "unverified:";
/// Marks a frame forwarded on behalf of another sender.
pub(crate) const RELAYED_MARK: &str = "relayed:";
/// Reserved prefix for messages carrying structured chat metadata.
const CHAT_PREFIX: &str = "\u{0}QLCHAT1\n";
/// Maximum structured header bytes on the wire.
pub(crate) const MAX_CHAT_HEADER_BYTES: usize = 8 * 1024;
/// Maximum attachments described by one message.
pub(crate) const MAX_CHAT_ATTACHMENTS: usize = 8;
/// Maximum attachment name bytes.
pub(crate) const MAX_CHAT_ATTACHMENT_NAME: usize = net_resource::MAX_DESCRIPTOR_NAME_BYTES;
/// Maximum attachment MIME bytes.
pub(crate) const MAX_CHAT_MIME: usize = net_resource::MAX_DESCRIPTOR_MIME_BYTES;
/// Maximum attachment or transfer identifier bytes.
pub(crate) const MAX_CHAT_REF: usize = 128;
const MAX_TOMBSTONES: usize = 2048;
pub(crate) const MAX_EVENTS: usize = 1024;
/// Retained relay records before the oldest is dropped.
pub(crate) const MAX_RELAY_RECORDS: usize = 256;
/// Soft budget for retained bodies, below the persisted state limit.
pub(super) const MAX_RETAINED_BYTES: usize = 3 * 1024 * 1024;

/// One attachment reference carried with a message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ChatAttachment {
    /// Identifier chosen by the sender.
    #[serde(rename = "ref")]
    pub(crate) reference: String,
    pub(crate) name: String,
    pub(crate) mime: String,
    pub(crate) size: u64,
    /// Local transfer record, never sent on the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) transfer_id: String,
    /// Local attachment record, never sent on the wire.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) attachment_id: String,
}

/// Structured metadata that travels with a message body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct ChatHeader {
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) reply_to: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) attachments: Vec<ChatAttachment>,
}

fn bounded(value: &str, max: usize) -> bool {
    value.len() <= max && !value.chars().any(char::is_control)
}

fn is_message_id(value: &str) -> bool {
    value.len() == 32
        && value
            .bytes()
            .all(|c| matches!(c, b'0'..=b'9' | b'a'..=b'f'))
}

impl ChatHeader {
    fn is_empty(&self) -> bool {
        self.reply_to.is_empty() && self.attachments.is_empty()
    }

    fn validate(&self) -> Result<(), String> {
        if !self.reply_to.is_empty() && !is_message_id(&self.reply_to) {
            return Err(String::from("invalid reply reference"));
        }
        if self.attachments.len() > MAX_CHAT_ATTACHMENTS {
            return Err(String::from("too many attachments"));
        }
        for entry in &self.attachments {
            if !net_resource::valid_file_name(&entry.name)
                || !net_resource::valid_mime(&entry.mime)
                || entry.size == 0
                || !bounded(&entry.reference, MAX_CHAT_REF)
            {
                return Err(String::from("invalid attachment description"));
            }
        }
        Ok(())
    }

    /// Encodes the wire body for `text`.
    pub(crate) fn encode(&self, text: &str) -> Result<String, DaemonError> {
        if self.is_empty() {
            return Ok(text.to_owned());
        }
        self.validate().map_err(DaemonError::InvalidConfig)?;
        let mut wire = self.clone();
        for entry in &mut wire.attachments {
            entry.attachment_id.clear();
            entry.transfer_id.clear();
        }
        let header = serde_json::to_string(&wire)
            .map_err(|_| DaemonError::Operation(String::from("cannot encode chat metadata")))?;
        if header.len() > MAX_CHAT_HEADER_BYTES {
            return Err(DaemonError::InvalidConfig(String::from(
                "attachment descriptions are too long",
            )));
        }
        Ok(format!("{CHAT_PREFIX}{header}\n{text}"))
    }

    /// Splits a wire body into metadata and text.
    fn decode(body: &str) -> Result<(Self, String), String> {
        let Some(rest) = body.strip_prefix(CHAT_PREFIX) else {
            if body.starts_with('\0') {
                return Err(String::from("unsupported control message"));
            }
            return Ok((Self::default(), body.to_owned()));
        };
        let (header, text) = rest
            .split_once('\n')
            .ok_or_else(|| String::from("malformed chat message"))?;
        if header.len() > MAX_CHAT_HEADER_BYTES {
            return Err(String::from("chat metadata too large"));
        }
        let mut parsed: Self =
            serde_json::from_str(header).map_err(|_| String::from("malformed chat metadata"))?;
        parsed.validate()?;
        for entry in &mut parsed.attachments {
            entry.attachment_id.clear();
            entry.transfer_id.clear();
        }
        if text.is_empty() && parsed.attachments.is_empty() {
            return Err(String::from("empty chat message"));
        }
        Ok((parsed, text.to_owned()))
    }
}

/// Daemon-side state stored beside each message record.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct MessageMeta {
    pub(crate) conversation: String,
    /// Authenticated remote endpoint, empty when unknown.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) endpoint: String,
    /// Identifier on the wire when it differs from the local one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) wire_id: String,
    pub(crate) seq: u64,
    pub(crate) received_ms: u64,
    pub(crate) read: bool,
    /// Wire reply reference.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub(crate) reply_to: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) attachments: Vec<ChatAttachment>,
    /// Held back from transmission while attachments start.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) held: bool,
}

/// Persisted conversation state.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct ChatState {
    pub(super) meta: BTreeMap<String, MessageMeta>,
    pub(super) tombstones: VecDeque<String>,
    pub(super) next_seq: u64,
}

/// One change to the inbox.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct ChatEvent {
    pub(crate) seq: u64,
    pub(crate) kind: &'static str,
    pub(crate) conversation_id: String,
    pub(crate) message_id: String,
    pub(crate) direction: String,
    pub(crate) status: String,
}

/// Volatile event log and policy handle.
#[derive(Default)]
pub(super) struct ChatLive {
    pub(super) policy: Option<Arc<Mutex<ContactStore>>>,
    events: VecDeque<ChatEvent>,
    event_seq: u64,
    epoch: String,
    /// Endpoints whose queued direct frames wait for a live session.
    pub(super) waiting: BTreeSet<String>,
}

/// A message with its conversation state.
#[derive(Debug, Clone)]
pub(crate) struct ChatMessage {
    pub(crate) record: MessageRecord,
    pub(crate) meta: MessageMeta,
    pub(crate) receipt_sent: bool,
}

impl ChatMessage {
    pub(crate) fn wire_id(&self) -> &str {
        if self.meta.wire_id.is_empty() {
            &self.record.id
        } else {
            &self.meta.wire_id
        }
    }

    pub(crate) fn unread(&self) -> bool {
        self.record.direction == "inbound" && !self.meta.read
    }
}

/// Normalizes a 32-hex endpoint.
pub(crate) fn as_endpoint(value: &str) -> Option<String> {
    let value = value.trim();
    (value.len() == 32 && value.bytes().all(|c| c.is_ascii_hexdigit()))
        .then(|| value.to_ascii_lowercase())
}

pub(crate) fn unverified_conversation(name: &str) -> String {
    format!("{UNVERIFIED_PREFIX}{name}")
}

pub(super) fn unique(message: EnvelopeMessage) -> Result<EnvelopeMessage, DaemonError> {
    let nonce = net_crypto::random_array::<8>()
        .map_err(|_| DaemonError::Operation(String::from("randomness unavailable")))?;
    Ok(message.with_nonce(nonce)?)
}

pub(super) fn parse_id(id: &str) -> Option<BundleId> {
    if !is_message_id(id) {
        return None;
    }
    let mut bytes: [u8; 16] = core::array::from_fn(|_| 0);
    for (index, slot) in bytes.iter_mut().enumerate() {
        *slot = u8::from_str_radix(id.get(index * 2..index * 2 + 2)?, 16).ok()?;
    }
    Some(BundleId::from_bytes(bytes))
}

/// Restores the stored identifier of a record rebuilt for transmission.
pub(super) fn restore_id(message: EnvelopeMessage, id: &str) -> EnvelopeMessage {
    match parse_id(id) {
        Some(parsed) if parsed != message.id => message.clone().with_id(parsed).unwrap_or(message),
        _ => message,
    }
}

fn tombstone(conversation: &str, wire_id: &str) -> String {
    format!("{wire_id}|{conversation}")
}

fn remote_name(record: &MessageRecord) -> &str {
    if record.direction == "outbound" {
        &record.destination
    } else {
        &record.source
    }
}

/// Whether policy hides this message.
pub(crate) fn hidden(policy: &ContactStore, record: &MessageRecord, meta: &MessageMeta) -> bool {
    if meta.conversation == SELF_CONVERSATION {
        return false;
    }
    let name = remote_name(record);
    if policy.is_name_blocked(name) {
        return true;
    }
    if meta.endpoint.is_empty() {
        as_endpoint(name).is_some_and(|id| policy.is_blocked(&id))
    } else {
        policy.is_blocked(&meta.endpoint)
    }
}

impl ChatLive {
    pub(super) fn new() -> Self {
        Self {
            epoch: net_crypto::random_array::<8>()
                .map(|bytes| format!("{:016x}", u64::from_be_bytes(bytes)))
                .unwrap_or_default(),
            ..Self::default()
        }
    }

    fn policy(&self) -> Option<MutexGuard<'_, ContactStore>> {
        self.policy
            .as_ref()
            .map(|policy| policy.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl MessagingRuntime {
    /// Attaches the identity policy enforced on every send and receive.
    /// Lock order: messaging, then contacts.
    pub(crate) fn attach_policy(&mut self, policy: Arc<Mutex<ContactStore>>) {
        self.live.policy = Some(policy);
    }

    pub(crate) fn local_endpoint(&self) -> Option<&str> {
        self.local_endpoint.as_deref()
    }

    pub(crate) fn uses_e0(&self, destination: &str) -> bool {
        self.auto_e0
            || self
                .peer_envelopes
                .get(destination)
                .is_some_and(|envelope| envelope == "e0")
    }

    pub(super) fn meta_of(&self, id: &str) -> MessageMeta {
        self.chat.meta.get(id).cloned().unwrap_or_default()
    }

    /// Assigns conversation state to records stored before it existed.
    pub(super) fn migrate_chat(&mut self) {
        let local = self.local_id.clone();
        for record in &self.messages {
            if !matches!(record.direction.as_str(), "inbound" | "outbound") {
                continue;
            }
            if self.chat.meta.contains_key(&record.id) {
                continue;
            }
            self.chat.next_seq += 1;
            let mut meta = MessageMeta {
                seq: self.chat.next_seq,
                received_ms: record.created_ms,
                // History from before per-message read state counts as seen.
                read: true,
                ..MessageMeta::default()
            };
            if record.direction == "inbound"
                && record.source == local
                && record.destination == local
            {
                meta.conversation = SELF_CONVERSATION.to_owned();
            } else {
                meta.conversation = unverified_conversation(remote_name(record));
            }
            self.chat.meta.insert(record.id.clone(), meta);
            self.dirty = true;
        }
        // A crash while attachments were starting leaves nothing to resume.
        for record in &mut self.messages {
            if let Some(meta) = self.chat.meta.get_mut(&record.id)
                && meta.held
            {
                meta.held = false;
                record.status = String::from("failed");
                self.dirty = true;
            }
        }
    }

    pub(super) fn emit(&mut self, kind: &'static str, id: &str) {
        let Some(meta) = self.chat.meta.get(id) else {
            return;
        };
        let Some(record) = self.messages.iter().find(|record| record.id == id) else {
            return;
        };
        let (conversation, direction, status) = (
            meta.conversation.clone(),
            record.direction.clone(),
            record.status.clone(),
        );
        self.push_event(kind, &conversation, id, &direction, &status);
    }

    pub(crate) fn push_event(
        &mut self,
        kind: &'static str,
        conversation: &str,
        id: &str,
        direction: &str,
        status: &str,
    ) {
        self.live.event_seq += 1;
        if self.live.events.len() >= MAX_EVENTS {
            self.live.events.pop_front();
        }
        self.live.events.push_back(ChatEvent {
            seq: self.live.event_seq,
            kind,
            conversation_id: conversation.to_owned(),
            message_id: id.to_owned(),
            direction: direction.to_owned(),
            status: status.to_owned(),
        });
    }

    pub(crate) fn event_position(&self) -> (String, u64) {
        (self.live.epoch.clone(), self.live.event_seq)
    }

    /// Events after `after`, and whether some were already discarded.
    pub(crate) fn events_after(&self, after: u64, limit: usize) -> (Vec<ChatEvent>, bool) {
        let oldest = self
            .live
            .events
            .front()
            .map_or(self.live.event_seq + 1, |event| event.seq);
        let gap = after.saturating_add(1) < oldest || after > self.live.event_seq;
        let events = self
            .live
            .events
            .iter()
            .filter(|event| event.seq > after)
            .take(limit)
            .cloned()
            .collect();
        (events, gap)
    }

    pub(super) fn statuses(&self) -> Vec<(String, String)> {
        self.messages
            .iter()
            .filter(|record| {
                record.direction == "outbound"
                    && matches!(record.status.as_str(), "queued" | "transmitting")
            })
            .map(|record| (record.id.clone(), record.status.clone()))
            .collect()
    }

    pub(super) fn emit_status_changes(&mut self, before: Vec<(String, String)>) {
        for (id, status) in before {
            if self
                .messages
                .iter()
                .any(|record| record.id == id && record.status != status)
            {
                self.emit("status", &id);
            }
        }
    }

    /// Resolves an outbound destination and enforces blocks.
    pub(super) fn resolve_destination(&self, destination: &str) -> Result<String, DaemonError> {
        let refused = || DaemonError::PolicyRefused(String::from("this identity is blocked"));
        let Some(policy) = self.live.policy() else {
            return Ok(destination.to_owned());
        };
        if let Some(endpoint) = as_endpoint(destination) {
            if policy.is_blocked(&endpoint) {
                return Err(refused());
            }
            return Ok(endpoint);
        }
        if policy.is_name_blocked(destination) {
            return Err(refused());
        }
        // Only the key the local user gave a contact selects its endpoint.
        if let Some(endpoint) = policy
            .find(destination)
            .and_then(crate::workspace::ContactRecord::identity)
        {
            if policy.is_blocked(&endpoint) {
                return Err(refused());
            }
            return Ok(endpoint);
        }
        Ok(destination.to_owned())
    }

    pub(super) fn store_message(&mut self, record: MessageRecord, mut meta: MessageMeta) {
        self.chat.next_seq += 1;
        meta.seq = self.chat.next_seq;
        let id = record.id.clone();
        self.chat.meta.insert(id.clone(), meta);
        self.push_record(record);
        self.emit("message", &id);
    }

    pub(super) fn outbound_meta(destination: &str, now_ms: u64) -> MessageMeta {
        let endpoint = as_endpoint(destination).unwrap_or_default();
        MessageMeta {
            conversation: if endpoint.is_empty() {
                unverified_conversation(destination)
            } else {
                endpoint.clone()
            },
            endpoint,
            received_ms: now_ms,
            read: true,
            ..MessageMeta::default()
        }
    }

    /// Queues a message with structured metadata. A held message waits for
    /// [`Self::release_held`].
    #[allow(clippy::too_many_arguments, reason = "one internal send primitive")]
    pub(crate) fn send_chat(
        &mut self,
        destination: &str,
        text: &str,
        header: ChatHeader,
        hold: bool,
        expires_in_secs: u64,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<SendMessageResponse, DaemonError> {
        self.send_inner(
            destination,
            text,
            header,
            hold,
            expires_in_secs,
            now_ms,
            dtn,
        )
    }

    /// Lets a held message go out with its final attachment references, or
    /// discards it when `attachments` is `None`.
    pub(crate) fn release_held(
        &mut self,
        id: &str,
        attachments: Option<Vec<ChatAttachment>>,
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<(), DaemonError> {
        let Some(index) = self.messages.iter().position(|record| record.id == id) else {
            return Err(DaemonError::Operation(String::from("message not found")));
        };
        let Some(attachments) = attachments else {
            self.emit("deleted", id);
            self.messages.remove(index);
            self.prune_read_receipts();
            self.dirty = true;
            return self.persist_if_dirty();
        };
        let mut meta = self.meta_of(id);
        meta.attachments = attachments;
        meta.held = false;
        let record = self.messages[index].clone();
        let wire = wire_body(&record, &meta)?;
        let message = restore_id(rebuild(&record, &wire)?, id);
        if message_id_hex(message.id) != id {
            return Err(DaemonError::Operation(String::from(
                "held message changed before release",
            )));
        }
        let mut fragments = record.fragments;
        if record.envelope == "e0" {
            let runtime = dtn.as_mut().ok_or_else(|| {
                DaemonError::Operation(String::from(
                    "E0 store-and-forward runtime is not configured",
                ))
            })?;
            let (count, _) = runtime.enqueue_message(
                &message,
                handle_for(&record.source)?,
                handle_for(&record.destination)?,
                now_ms,
            )?;
            fragments = u32::try_from(count).unwrap_or(u32::MAX);
        }
        self.messages[index].fragments = fragments;
        self.chat.meta.insert(id.to_owned(), meta);
        self.dirty = true;
        self.emit("status", id);
        self.persist_if_dirty()
    }

    /// Ingests frames that arrived over an authenticated link from `peer`.
    pub(crate) fn ingest_from(
        &mut self,
        peer: &str,
        frames: &[MessageFrame],
        now_ms: u64,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<IngestMessageFramesResponse, DaemonError> {
        let peer = as_endpoint(peer)
            .ok_or_else(|| DaemonError::InvalidConfig(String::from("invalid sender endpoint")))?;
        self.ingest_inner(Some(&peer), frames, now_ms, dtn)
    }

    pub(super) fn inbound_refused(&self, peer: Option<&str>, claimed: &str) -> bool {
        let Some(policy) = self.live.policy() else {
            return false;
        };
        match peer {
            Some(peer) => policy.is_blocked(peer),
            None => {
                policy.is_name_blocked(claimed)
                    || as_endpoint(claimed).is_some_and(|id| policy.is_blocked(&id))
            }
        }
    }

    pub(super) fn relay_refused(&self, destination: &str) -> bool {
        self.live.policy().is_some_and(|policy| {
            policy.is_name_blocked(destination)
                || as_endpoint(destination).is_some_and(|id| policy.is_blocked(&id))
        })
    }

    /// Finds the local id for an inbound message, or `None` for a duplicate.
    /// Returns `(local_id, wire_id)`.
    pub(super) fn admit_id(
        &self,
        id: &str,
        conversation: &str,
    ) -> Result<Option<(String, String)>, String> {
        if self.chat.tombstones.contains(&tombstone(conversation, id)) {
            return Ok(None);
        }
        if !self.messages.iter().any(|record| record.id == id) {
            return Ok(Some((id.to_owned(), String::new())));
        };
        if self
            .chat
            .meta
            .get(id)
            .is_some_and(|meta| meta.conversation == conversation)
        {
            return Ok(None);
        }
        // Another conversation owns this id; keep both apart.
        let scoped = BundleId::derive(
            "chat-scoped-message",
            tombstone(conversation, id).as_bytes(),
        )
        .map_err(|error| error.to_string())?;
        let local = message_id_hex(scoped);
        if self.messages.iter().any(|record| record.id == local) {
            return Ok(None);
        }
        Ok(Some((local, id.to_owned())))
    }

    pub(super) fn split_body(body: &str) -> Result<(ChatHeader, String), String> {
        ChatHeader::decode(body)
    }

    pub(super) fn receipt_target(&self, record: &MessageRecord) -> (String, String) {
        let meta = self.meta_of(&record.id);
        let target = if meta.wire_id.is_empty() {
            record.id.clone()
        } else {
            meta.wire_id
        };
        let destination = if meta.endpoint.is_empty() {
            record.source.clone()
        } else {
            meta.endpoint
        };
        (target, destination)
    }

    pub(super) fn receipt_allowed(
        &self,
        record: &MessageRecord,
        peer: Option<&str>,
        source: &str,
    ) -> bool {
        match self.chat.meta.get(&record.id) {
            Some(meta) if !meta.endpoint.is_empty() => peer == Some(meta.endpoint.as_str()),
            _ if as_endpoint(&record.destination).is_some() => {
                peer.is_some_and(|peer| record.destination.eq_ignore_ascii_case(peer))
            }
            // Name-addressed messages have no stronger check available.
            _ => record.destination.eq_ignore_ascii_case(source),
        }
    }

    pub(super) fn is_self(&self, id: &str) -> bool {
        self.chat
            .meta
            .get(id)
            .is_some_and(|meta| meta.conversation == SELF_CONVERSATION)
    }

    pub(super) fn set_read(&mut self, id: &str) -> bool {
        match self.chat.meta.get_mut(id) {
            Some(meta) if !meta.read => {
                meta.read = true;
                self.dirty = true;
                self.emit("read", id);
                true
            }
            _ => false,
        }
    }

    pub(super) fn bury(&mut self, id: &str) {
        let Some(meta) = self.chat.meta.get(id) else {
            return;
        };
        let wire = if meta.wire_id.is_empty() {
            id
        } else {
            meta.wire_id.as_str()
        };
        let entry = tombstone(&meta.conversation, wire);
        if self.chat.tombstones.len() >= MAX_TOMBSTONES {
            self.chat.tombstones.pop_front();
        }
        self.chat.tombstones.push_back(entry);
        self.emit("deleted", id);
    }

    pub(super) fn visible(&self) -> Vec<MessageRecord> {
        let policy = self.live.policy();
        self.messages
            .iter()
            .filter(|record| matches!(record.direction.as_str(), "inbound" | "outbound"))
            .filter(|record| match (&policy, self.chat.meta.get(&record.id)) {
                (Some(policy), Some(meta)) => !hidden(policy, record, meta),
                _ => true,
            })
            .cloned()
            .collect()
    }

    /// Every visible inbox message in arrival order.
    pub(crate) fn chat_messages(&self) -> Vec<ChatMessage> {
        self.visible()
            .into_iter()
            .map(|record| ChatMessage {
                meta: self.meta_of(&record.id),
                receipt_sent: self.read_receipts.contains(&record.id),
                record,
            })
            .collect()
    }

    pub(crate) fn unread_total(&self) -> usize {
        let policy = self.live.policy();
        self.messages
            .iter()
            .filter(|record| record.direction == "inbound")
            .filter(|record| {
                self.chat.meta.get(&record.id).is_some_and(|meta| {
                    !meta.read
                        && !policy
                            .as_ref()
                            .is_some_and(|policy| hidden(policy, record, meta))
                })
            })
            .count()
    }

    /// Ids of every stored message in a conversation, hidden ones included.
    pub(crate) fn conversation_ids(&self, conversation: &str) -> Vec<String> {
        self.messages
            .iter()
            .filter(|record| {
                self.chat
                    .meta
                    .get(&record.id)
                    .is_some_and(|meta| meta.conversation == conversation)
            })
            .map(|record| record.id.clone())
            .collect()
    }

    /// Messages held in custody for other nodes.
    pub(crate) fn custody(&self) -> Vec<MessageRecord> {
        self.messages
            .iter()
            .filter(|record| record.direction == "relay")
            .cloned()
            .collect()
    }

    pub(crate) fn relay_enabled(&self) -> bool {
        self.relay_enabled
    }

    /// Retries read receipts that could not be queued earlier.
    pub(crate) fn retry_receipts(&mut self, now_ms: u64, dtn: &mut Option<DtnRuntime>) {
        let due: Vec<String> = self
            .messages
            .iter()
            .filter(|record| record.direction == "inbound")
            .filter(|record| !self.read_receipts.contains(&record.id))
            .filter(|record| {
                self.chat.meta.get(&record.id).is_some_and(|meta| {
                    meta.read && !meta.endpoint.is_empty() && record.expires_ms > now_ms
                })
            })
            .map(|record| record.id.clone())
            .take(32)
            .collect();
        if !due.is_empty() {
            drop(self.mark_messages_read(&due, now_ms, dtn));
        }
    }

    /// Stops queued traffic to a blocked endpoint.
    pub(crate) fn drop_outbound_to(&mut self, endpoint: &str) {
        let mut changed = Vec::new();
        let before = self.messages.len();
        self.messages
            .retain(|record| !(record.direction == "receipt" && record.destination == endpoint));
        if self.messages.len() != before {
            self.dirty = true;
        }
        for record in &mut self.messages {
            if record.destination.eq_ignore_ascii_case(endpoint)
                && matches!(
                    record.status.as_str(),
                    "queued" | "transmitting" | "relay_queued"
                )
            {
                record.status = String::from("failed");
                changed.push(record.id.clone());
                self.dirty = true;
            }
        }
        for id in changed {
            self.emit("status", &id);
        }
        self.push_event("blocked", endpoint, "", "", "");
        drop(self.persist_if_dirty());
    }

    /// Marks relayed frames and holds direct frames for absent peers.
    pub(crate) fn transmit_live(
        &mut self,
        waiting: BTreeSet<String>,
        now_ms: u64,
        max_frames: u32,
        dtn: &mut Option<DtnRuntime>,
    ) -> Result<Vec<MessageFrame>, DaemonError> {
        self.live.waiting = waiting;
        let result = self.transmit_messages(now_ms, max_frames, dtn);
        self.live.waiting.clear();
        let mut frames = result?.frames;
        for frame in &mut frames {
            if self
                .messages
                .iter()
                .any(|record| record.id == frame.message_id && record.direction == "relay")
            {
                frame.message_id = format!("{RELAYED_MARK}{}", frame.message_id);
            }
        }
        Ok(frames)
    }

    pub(crate) fn default_ttl(dtn: Option<&DtnRuntime>) -> u64 {
        Self::resolve_ttl(0, dtn)
    }

    /// Whether any stored message has this local id.
    pub(crate) fn has_message(&self, id: &str) -> bool {
        self.chat.meta.contains_key(id)
    }

    /// Marks queued messages past their expiry.
    pub(crate) fn expire_queued(&mut self, now_ms: u64) {
        let due: Vec<String> = self
            .messages
            .iter()
            .filter(|record| {
                record.status == "queued"
                    && record.expires_ms <= now_ms
                    && !self.chat.meta.get(&record.id).is_some_and(|meta| meta.held)
            })
            .map(|record| record.id.clone())
            .collect();
        if due.is_empty() {
            return;
        }
        for record in &mut self.messages {
            if due.contains(&record.id) {
                record.status = String::from("expired");
            }
        }
        self.dirty = true;
        for id in due {
            self.emit("status", &id);
        }
        drop(self.persist_if_dirty());
    }

    /// Builds direct frames for undelivered outbound messages so they can be
    /// carried by hand. Returns `(own, forwarded)`.
    pub(crate) fn export_frames(
        &mut self,
        only: Option<&str>,
        include_sent: bool,
        now_ms: u64,
        limit: usize,
    ) -> Result<(Vec<MessageFrame>, Vec<MessageFrame>), DaemonError> {
        self.expire_queued(now_ms);
        let (mut own, mut forwarded) = (Vec::new(), Vec::new());
        let before = self.statuses();
        for index in 0..self.messages.len() {
            if own.len() + forwarded.len() >= limit {
                break;
            }
            let record = self.messages[index].clone();
            let wanted = match record.status.as_str() {
                "queued" | "relay_queued" | "transmitting" => true,
                "transmitted" => include_sent && record.direction == "outbound",
                _ => false,
            };
            if !wanted
                || record.expires_ms <= now_ms
                || self.chat.meta.get(&record.id).is_some_and(|meta| meta.held)
                || self.relay_refused(&record.destination)
            {
                continue;
            }
            if let Some(only) = only {
                let conversation = self
                    .chat
                    .meta
                    .get(&record.id)
                    .map_or(record.destination.as_str(), |meta| {
                        meta.conversation.as_str()
                    });
                if conversation != only || record.direction == "relay" {
                    continue;
                }
            }
            let wire = self.body_for_wire(&record)?;
            let message = restore_id(rebuild(&record, &wire)?, &record.id);
            let frame = MessageFrame {
                message_id: record.id.clone(),
                source: record.source.clone(),
                destination: record.destination.clone(),
                envelope: String::from("e3"),
                bytes: message.encode()?,
            };
            if record.direction == "relay" {
                forwarded.push(frame);
            } else {
                own.push(frame);
            }
            // Leftover E0 fragments of a carried message are discarded later.
            self.messages[index].status = String::from("transmitted");
            self.dirty = true;
        }
        self.emit_status_changes(before);
        self.persist_if_dirty()?;
        Ok((own, forwarded))
    }

    pub(super) fn withheld(&self, record: &MessageRecord) -> bool {
        self.chat.meta.get(&record.id).is_some_and(|meta| meta.held)
            || (record.direction != "relay" && self.live.waiting.contains(&record.destination))
    }

    pub(super) fn body_for_wire(&self, record: &MessageRecord) -> Result<String, DaemonError> {
        match self.chat.meta.get(&record.id) {
            Some(meta) => wire_body(record, meta),
            None => Ok(record.body.clone()),
        }
    }
}

fn wire_body(record: &MessageRecord, meta: &MessageMeta) -> Result<String, DaemonError> {
    ChatHeader {
        reply_to: meta.reply_to.clone(),
        attachments: meta.attachments.clone(),
    }
    .encode(&record.body)
}

pub(super) fn rebuild(record: &MessageRecord, wire: &str) -> Result<EnvelopeMessage, DaemonError> {
    let expiry_secs = record.expires_ms.div_ceil(1_000).max(2);
    let created_secs = record
        .created_ms
        .div_ceil(1_000)
        .min(expiry_secs.saturating_sub(1))
        .max(1);
    Ok(EnvelopeMessage::new(
        record.source.clone(),
        record.destination.clone(),
        TaiTime::new(created_secs),
        TaiTime::new(expiry_secs),
        BundlePriority::Normal,
        wire.as_bytes().to_vec(),
    )?)
}
