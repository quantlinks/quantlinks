// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Conversations over the messaging runtime: sending, read state, events,
//! drafts, deletion, and hand-carried exchange bundles.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::{Arc, Mutex};

use net_api::MessageFrame;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::contacts::{label, short};
use super::util::*;
use super::{Ctx, Feature, Reply, unknown};
use crate::frame_transport::{decode_frame_wire, encode_frame_wire};
use crate::messaging::chat::{
    ChatAttachment, ChatHeader, ChatMessage, MAX_CHAT_ATTACHMENT_NAME, MAX_CHAT_ATTACHMENTS,
    MAX_CHAT_MIME, MAX_CHAT_REF, MAX_EVENTS, MAX_RELAY_RECORDS, SELF_CONVERSATION,
    UNVERIFIED_PREFIX, as_endpoint, unverified_conversation,
};
use crate::messaging::{
    DEFAULT_TRANSMIT_BATCH, MAX_MESSAGE_RECORDS, MAX_TRANSMIT_BATCH, MessagingRuntime,
};
use crate::workloads::DtnRuntime;
use crate::workspace::{ContactRecord, ContactStore, MAX_ATTACHMENT_BYTES, MAX_ATTACHMENTS};

const STATE: &str = "chat";
const BUNDLE_AREA: &str = "chat-bundles";
const BUNDLE_KEY: &str = "last";
const BUNDLE_DOMAIN: &str = "chat.exchange.v1";
const BUNDLE_FORMAT: &str = "quantlinks-chat-bundle";
/// Text limit that leaves room for metadata inside one transport frame.
const MAX_TEXT_BYTES: usize = 48 * 1024;
const MIN_EXPIRY_SECS: u64 = 60;
const MAX_EXPIRY_SECS: u64 = 30 * 24 * 60 * 60;
const MAX_KEY_BYTES: usize = 128;
const MAX_SENT_KEYS: usize = 256;
const MAX_THREADS: usize = 512;
const MAX_DRAFT_TOTAL: usize = 4 * 1024 * 1024;
const DEFAULT_PAGE: usize = 100;
const MAX_PAGE: usize = 500;
const MAX_BUNDLE_BYTES: usize = 12 * 1024 * 1024;
const MAX_QUERY_BYTES: usize = 256;
const EXCERPT_CHARS: usize = 140;
const MAINTENANCE_MS: u64 = 15_000;

// ---- state ----

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Draft {
    text: String,
    reply_to: String,
    attachment_ids: Vec<String>,
    updated_ms: u64,
}

impl Draft {
    fn is_empty(&self) -> bool {
        self.text.is_empty() && self.reply_to.is_empty() && self.attachment_ids.is_empty()
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Thread {
    draft: Draft,
    /// Delivery lifetime for this thread; 0 uses the node default.
    expiry_secs: u64,
    /// Deleted by the user and hidden until something new happens.
    hidden: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Sent {
    key: String,
    fingerprint: String,
    result: Value,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    threads: BTreeMap<String, Thread>,
    sent: VecDeque<Sent>,
    /// Attachment releases that failed and will be retried.
    releases: Vec<(Vec<String>, bool)>,
}

#[derive(Default)]
struct Live {
    seen: u64,
    maintained: u64,
}

struct Chat {
    doc: Mutex<Doc>,
    live: Mutex<Live>,
    /// Serializes sends so one idempotency key creates one message.
    sending: Mutex<()>,
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let doc = ctx.load(STATE).unwrap_or_else(|error| {
        ctx.log("warn", &format!("chat drafts were reset: {error}"));
        Doc::default()
    });
    Ok(vec![Arc::new(Chat {
        doc: Mutex::new(doc),
        live: Mutex::default(),
        sending: Mutex::default(),
    })])
}

fn with<T>(
    ctx: &Ctx,
    run: impl FnOnce(&mut MessagingRuntime, &mut Option<DtnRuntime>) -> WfResult<T>,
) -> WfResult<T> {
    ctx.daemon.with_services(|services| {
        let (messaging, dtn) = services.messaging_parts();
        run(messaging, dtn)
    })
}

fn store(ctx: &Ctx) -> ContactStore {
    locked(&ctx.daemon.contacts).clone()
}

// ---- conversations ----

/// Resolves a conversation id, an endpoint, or the exact key of a contact.
fn resolve(ctx: &Ctx, raw: &str) -> WfResult<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err(invalid("conversation_id is required"));
    }
    if raw == SELF_CONVERSATION {
        return Ok(raw.to_owned());
    }
    if let Some(id) = as_endpoint(raw) {
        return Ok(if id == ctx.me() {
            SELF_CONVERSATION.into()
        } else {
            id
        });
    }
    if let Some(name) = raw.strip_prefix(UNVERIFIED_PREFIX) {
        if name.trim().is_empty() || name.len() > 256 || name.chars().any(char::is_control) {
            return Err(invalid("invalid conversation id"));
        }
        return Ok(raw.to_owned());
    }
    match locked(&ctx.daemon.contacts).find(raw) {
        Some(contact) => Ok(contact
            .identity()
            .unwrap_or_else(|| unverified_conversation(&contact.peer))),
        None => Err(invalid("unknown conversation id; use a contact endpoint")),
    }
}

fn conversation_arg(ctx: &Ctx, args: &Value) -> WfResult<String> {
    let raw = opt_arg(args, "conversation_id");
    resolve(
        ctx,
        if raw.is_empty() {
            arg(args, "peer")?
        } else {
            raw
        },
    )
}

fn kind(conversation: &str) -> &'static str {
    if conversation == SELF_CONVERSATION {
        "self"
    } else if conversation.starts_with(UNVERIFIED_PREFIX) {
        "unverified"
    } else {
        "direct"
    }
}

fn is_blocked(contacts: &ContactStore, conversation: &str) -> bool {
    match conversation.strip_prefix(UNVERIFIED_PREFIX) {
        Some(name) => {
            contacts.is_name_blocked(name)
                || as_endpoint(name).is_some_and(|id| contacts.is_blocked(&id))
        }
        None => conversation != SELF_CONVERSATION && contacts.is_blocked(conversation),
    }
}

fn contact_for<'a>(contacts: &'a ContactStore, conversation: &str) -> Option<&'a ContactRecord> {
    match conversation.strip_prefix(UNVERIFIED_PREFIX) {
        Some(name) => contacts.find(name).filter(|c| c.identity().is_none()),
        None if conversation == SELF_CONVERSATION => None,
        None => contacts.find_identity(conversation),
    }
}

/// Address used on the wire for a conversation.
fn destination(ctx: &Ctx, contacts: &ContactStore, conversation: &str) -> WfResult<String> {
    if is_blocked(contacts, conversation) {
        return Err(denied("this identity is blocked"));
    }
    if conversation == SELF_CONVERSATION {
        let me = ctx.me();
        return if me.is_empty() {
            with(ctx, |m, _| Ok(m.local_id().to_owned()))
        } else {
            Ok(me)
        };
    }
    let Some(name) = conversation.strip_prefix(UNVERIFIED_PREFIX) else {
        return Ok(conversation.to_owned());
    };
    if as_endpoint(name).is_some() || contacts.find(name).is_some_and(|c| c.identity().is_some()) {
        return Err(invalid(
            "this unverified thread is read-only; write to the contact's verified conversation",
        ));
    }
    Ok(name.to_owned())
}

fn claimed(message: &ChatMessage) -> &str {
    if message.record.direction == "outbound" {
        &message.record.destination
    } else {
        &message.record.source
    }
}

fn excerpt(message: &ChatMessage) -> String {
    let source = if message.record.body.trim().is_empty() {
        message
            .meta
            .attachments
            .iter()
            .map(|a| a.name.as_str())
            .collect::<Vec<_>>()
            .join(", ")
    } else {
        message
            .record
            .body
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    source.chars().take(EXCERPT_CHARS).collect()
}

fn outgoing(message: &ChatMessage) -> bool {
    message.record.direction == "outbound" || message.meta.conversation == SELF_CONVERSATION
}

fn status(message: &ChatMessage) -> &str {
    if message.meta.held {
        "preparing"
    } else if message.meta.conversation == SELF_CONVERSATION {
        "delivered"
    } else {
        &message.record.status
    }
}

// ---- attachments ----

/// Attachments linked to messages, as reported by the transfers feature.
struct Files {
    linked: BTreeMap<String, Vec<Value>>,
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool).unwrap_or(false)
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn nullable(value: &str) -> Value {
    if value.is_empty() {
        Value::Null
    } else {
        json!(value)
    }
}

impl Files {
    fn load(ctx: &Ctx, messages: &[ChatMessage]) -> Self {
        let mut linked = BTreeMap::new();
        if ctx.feature("transfers").is_some() && !messages.is_empty() {
            let ids: Vec<&str> = messages.iter().map(|m| m.record.id.as_str()).collect();
            if let Ok(reply) =
                ctx.invoke("transfers.message.list", json!({ "message_ids": ids }), &[])
                && let Some(map) = reply.value.get("messages").and_then(Value::as_object)
            {
                for (id, items) in map {
                    if let Some(items) = items.as_array().filter(|items| !items.is_empty()) {
                        linked.insert(id.clone(), items.clone());
                    }
                }
            }
        }
        Self { linked }
    }

    fn views(&self, message: &ChatMessage) -> Vec<Value> {
        let inbound = !outgoing(message);
        let items: Vec<&Value> = self
            .linked
            .get(&message.record.id)
            .into_iter()
            .flatten()
            .filter(|item| {
                // Received files count only from the authenticated sender.
                let peer = opt_arg(item, "peer");
                !inbound || peer.is_empty() || peer == message.meta.endpoint
            })
            .collect();
        let mut used = vec![false; items.len()];
        let mut picks: Vec<Option<usize>> = vec![None; message.meta.attachments.len()];
        for exact in [true, false] {
            for (slot, entry) in message.meta.attachments.iter().enumerate() {
                if picks[slot].is_some() {
                    continue;
                }
                let found = items.iter().enumerate().position(|(index, item)| {
                    if used[index] {
                        return false;
                    }
                    if !inbound && exact {
                        return !entry.transfer_id.is_empty()
                            && opt_arg(item, "transfer_id") == entry.transfer_id;
                    }
                    if !inbound {
                        return opt_arg(item, "attachment_id") == entry.attachment_id;
                    }
                    number(item, "size") == entry.size
                        && (!exact || opt_arg(item, "name") == entry.name)
                });
                if let Some(index) = found {
                    used[index] = true;
                    picks[slot] = Some(index);
                }
            }
        }
        let mut out: Vec<Value> = message
            .meta
            .attachments
            .iter()
            .zip(picks)
            .map(|(entry, pick)| match pick {
                Some(index) => attachment_view(items[index], &entry.reference),
                None => {
                    let state = if message.meta.held {
                        "pending"
                    } else if inbound {
                        "unavailable"
                    } else {
                        "removed"
                    };
                    json!({
                        "ref": entry.reference,
                        "attachment_id": null,
                        "transfer_id": null,
                        "request_id": null,
                        "name": entry.name,
                        "mime": entry.mime,
                        "size": entry.size,
                        "purpose": "attachment",
                        "state": state,
                        "removed": state == "removed",
                        "available": false,
                        "can_accept": false,
                        "can_cancel": false,
                        "bytes_transferred": 0,
                        "reason": null,
                    })
                }
            })
            .collect();
        // Files linked to messages that carry no structured description.
        out.extend(
            items
                .iter()
                .zip(used)
                .filter(|(_, used)| !used)
                .map(|(item, _)| attachment_view(item, "")),
        );
        out
    }
}

fn attachment_view(item: &Value, reference: &str) -> Value {
    let removed = flag(item, "removed");
    let available = flag(item, "available") && !removed;
    let transfer = opt_arg(item, "transfer_id");
    let size = number(item, "size");
    let state = match opt_arg(item, "state") {
        _ if removed => "removed",
        "complete" => "available",
        _ if transfer.is_empty() => "available",
        other => other,
    };
    json!({
        "ref": reference,
        "attachment_id": if removed { Value::Null } else { nullable(opt_arg(item, "attachment_id")) },
        "transfer_id": nullable(transfer),
        "request_id": nullable(opt_arg(item, "request_id")),
        "name": opt_arg(item, "name"),
        "mime": opt_arg(item, "mime"),
        "size": size,
        "purpose": send_purpose(opt_arg(item, "purpose")),
        "state": state,
        "removed": removed,
        "available": available,
        "can_accept": flag(item, "can_accept"),
        "can_cancel": flag(item, "can_cancel"),
        "bytes_transferred": if transfer.is_empty() { size } else { number(item, "bytes_transferred") },
        "reason": nullable(opt_arg(item, "reason")),
    })
}

fn send_purpose(purpose: &str) -> &'static str {
    match purpose {
        "voice_note" => "voice_note",
        "video_note" => "video_note",
        _ => "attachment",
    }
}

/// Looks up a stored attachment that can still be sent.
fn stored_attachment(ctx: &Ctx, id: &str) -> WfResult<Value> {
    if id.is_empty() || id.len() > MAX_CHAT_REF {
        return Err(invalid("invalid attachment id"));
    }
    if ctx.feature("transfers").is_none() {
        return Err(unavailable("file transfers are not available"));
    }
    let file = ctx
        .invoke("transfers.files.get", json!({ "attachment_id": id }), &[])
        .map_err(|_| missing(format!("attachment {id} not found")))?
        .value;
    if flag(&file, "removed") {
        return Err(missing(format!("attachment {id} was removed")));
    }
    let size = number(&file, "size");
    if size == 0 {
        return Err(invalid("empty files cannot be sent"));
    }
    if size > MAX_ATTACHMENT_BYTES as u64 {
        return Err(invalid("attachment exceeds the size limit"));
    }
    Ok(file)
}

fn check_count(ids: &[String]) -> WfResult<()> {
    if ids.len() > MAX_CHAT_ATTACHMENTS {
        return Err(invalid(format!(
            "a message carries at most {MAX_CHAT_ATTACHMENTS} attachments"
        )));
    }
    if ids.iter().collect::<BTreeSet<_>>().len() != ids.len() {
        return Err(invalid("the same attachment is listed twice"));
    }
    Ok(())
}

/// Checks that every attachment can be sent before anything is created.
fn validate_attachments(
    ctx: &Ctx,
    ids: &[String],
) -> WfResult<Vec<(ChatAttachment, &'static str)>> {
    check_count(ids)?;
    let mut out = Vec::new();
    for id in ids {
        let file = stored_attachment(ctx, id)?;
        let name = opt_arg(&file, "name")
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !net_resource::valid_file_name(&name) {
            return Err(invalid("attachment name is invalid"));
        }
        let mime = opt_arg(&file, "mime");
        let mime = if net_resource::valid_mime(mime) {
            mime
        } else {
            "application/octet-stream"
        };
        let bytes = ctx
            .invoke("transfers.read", json!({ "attachment_id": id }), &[])
            .map_err(|_| missing(format!("the contents of attachment {id} are missing")))?
            .payload;
        if bytes.is_empty() {
            return Err(invalid("empty files cannot be sent"));
        }
        out.push((
            ChatAttachment {
                reference: id.clone(),
                name,
                mime: mime.to_owned(),
                size: bytes.len() as u64,
                transfer_id: String::new(),
                attachment_id: id.clone(),
            },
            send_purpose(opt_arg(&file, "purpose")),
        ));
    }
    Ok(out)
}

// ---- views ----

struct World {
    contacts: ContactStore,
    messages: Vec<ChatMessage>,
    presence: BTreeMap<String, &'static str>,
    files: Files,
    default_ttl: u64,
}

impl World {
    fn load(ctx: &Ctx) -> WfResult<Self> {
        let (messages, default_ttl) = with(ctx, |m, dtn| {
            Ok((
                m.chat_messages(),
                MessagingRuntime::default_ttl(dtn.as_ref()),
            ))
        })?;
        let mut presence: BTreeMap<String, &'static str> = locked(&ctx.daemon.mesh_links)
            .session_endpoints()
            .into_iter()
            .map(|id| (id.to_string(), "online"))
            .collect();
        for view in ctx.peers() {
            presence.entry(view.peer).or_insert(view.state);
        }
        Ok(Self {
            contacts: store(ctx),
            messages,
            presence,
            files: Files {
                linked: BTreeMap::new(),
            },
            default_ttl,
        })
    }

    fn attach(&mut self, ctx: &Ctx) {
        self.files = Files::load(ctx, &self.messages);
    }

    fn thread(&self, conversation: &str) -> Vec<&ChatMessage> {
        self.messages
            .iter()
            .filter(|m| m.meta.conversation == conversation)
            .collect()
    }

    fn sender_label(&self, message: &ChatMessage) -> String {
        if outgoing(message) {
            return message.record.source.clone();
        }
        match contact_for(&self.contacts, &message.meta.conversation) {
            Some(contact) => label(contact),
            None => claimed(message).to_owned(),
        }
    }

    fn message(&self, message: &ChatMessage) -> Value {
        let conversation = &message.meta.conversation;
        let reply = if message.meta.reply_to.is_empty() {
            Value::Null
        } else {
            self.messages
                .iter()
                .find(|m| &m.meta.conversation == conversation && m.wire_id() == message.meta.reply_to)
                .map_or_else(
                    || json!({ "id": null, "missing": true, "excerpt": "", "sender_label": "", "outgoing": false }),
                    |target| {
                        json!({
                            "id": target.record.id,
                            "missing": false,
                            "excerpt": excerpt(target),
                            "sender_label": self.sender_label(target),
                            "outgoing": outgoing(target),
                        })
                    },
                )
        };
        let inbound = !outgoing(message);
        let known = contact_for(&self.contacts, conversation).is_some();
        json!({
            "id": message.record.id,
            "conversation_id": conversation,
            "seq": message.meta.seq,
            "direction": if inbound { "inbound" } else { "outbound" },
            "outgoing": !inbound,
            "sender": if inbound { message.meta.endpoint.as_str() } else { "" },
            "sender_label": self.sender_label(message),
            "claimed_name": if inbound { message.record.source.as_str() } else { "" },
            "authenticated": kind(conversation) != "unverified",
            "text": message.record.body,
            "status": status(message),
            "envelope": message.record.envelope,
            "created_ms": message.record.created_ms,
            "received_ms": message.meta.received_ms,
            "expires_ms": message.record.expires_ms,
            "read": !message.unread(),
            "receipt_sent": inbound && message.receipt_sent,
            "reply": reply,
            "attachments": self.files.views(message),
            "can_add_contact": inbound && !known && !message.meta.endpoint.is_empty(),
            "can_block": inbound,
        })
    }

    fn conversation(&self, ctx: &Ctx, id: &str, thread: &Thread) -> Value {
        let messages = self.thread(id);
        let contact = contact_for(&self.contacts, id);
        let kind = kind(id);
        let claimed_name = messages
            .iter()
            .rev()
            .find(|m| !outgoing(m))
            .map(|m| claimed(m).to_owned())
            .or_else(|| contact.map(|c| c.claimed_name.clone()))
            .or_else(|| id.strip_prefix(UNVERIFIED_PREFIX).map(str::to_owned))
            .unwrap_or_default();
        let title = match contact {
            Some(contact) => label(contact),
            None if kind == "self" => String::from("Notes"),
            None if !claimed_name.is_empty() => claimed_name.clone(),
            None => short(id),
        };
        let blocked = is_blocked(&self.contacts, id);
        let can_send = destination(ctx, &self.contacts, id).is_ok();
        let last = messages.last();
        let presence = if kind == "direct" {
            self.presence.get(id).copied().unwrap_or("offline")
        } else {
            "unknown"
        };
        json!({
            "id": id,
            "kind": kind,
            "authenticated": kind != "unverified",
            "endpoint": if kind == "direct" { id } else { "" },
            "contact_id": contact.map(|c| c.identity().unwrap_or_else(|| c.peer.clone())),
            "is_contact": contact.is_some(),
            "verified": contact.is_some_and(|c| c.verified && c.identity().is_some()),
            "label": title,
            "claimed_name": claimed_name,
            "presence": presence,
            "online": presence == "online",
            "blocked": blocked,
            "can_send": can_send,
            "can_attach": can_send && kind == "direct",
            "can_add_contact": contact.is_none() && kind == "direct" && !blocked,
            "can_block": kind != "self" && !blocked,
            "unread": messages.iter().filter(|m| m.unread()).count(),
            "message_count": messages.len(),
            "last_activity_ms": last.map_or(thread.draft.updated_ms, |m| m.meta.received_ms),
            "last_message": last.map(|m| json!({
                "id": m.record.id,
                "excerpt": excerpt(m),
                "outgoing": outgoing(m),
                "status": status(m),
                "at_ms": m.meta.received_ms,
            })),
            "has_draft": !thread.draft.is_empty(),
            "draft": thread.draft,
            "expiry_secs": thread.expiry_secs,
            "effective_expiry_secs": if thread.expiry_secs > 0 { thread.expiry_secs } else { self.default_ttl },
        })
    }
}

fn cursor(position: &(String, u64)) -> String {
    format!("{}:{}", position.0, position.1)
}

fn current_cursor(ctx: &Ctx) -> WfResult<String> {
    with(ctx, |m, _| Ok(cursor(&m.event_position())))
}

fn check_text(value: &str) -> WfResult<()> {
    if value.len() > MAX_TEXT_BYTES {
        return Err(invalid(format!(
            "message text exceeds {MAX_TEXT_BYTES} bytes"
        )));
    }
    if value.contains('\0') {
        return Err(invalid("message text contains a NUL character"));
    }
    Ok(())
}

fn check_expiry(secs: u64) -> WfResult<u64> {
    if secs == 0 || (MIN_EXPIRY_SECS..=MAX_EXPIRY_SECS).contains(&secs) {
        Ok(secs)
    } else {
        Err(invalid(format!(
            "expiry must be 0 or between {MIN_EXPIRY_SECS} and {MAX_EXPIRY_SECS} seconds"
        )))
    }
}

/// Wire id of a reply target in the same conversation.
fn reply_wire(ctx: &Ctx, conversation: &str, id: &str) -> WfResult<String> {
    if id.is_empty() {
        return Ok(String::new());
    }
    with(ctx, |m, _| {
        m.chat_messages()
            .iter()
            .find(|m| m.record.id == id && m.meta.conversation == conversation)
            .map(|m| m.wire_id().to_owned())
            .ok_or_else(|| missing("the message being replied to is not in this conversation"))
    })
}

fn page(limit: usize) -> usize {
    if limit == 0 {
        DEFAULT_PAGE
    } else {
        limit.min(MAX_PAGE)
    }
}

fn event(ctx: &Ctx, kind: &'static str, conversation: &str) {
    drop(with(ctx, |m, _| {
        m.push_event(kind, conversation, "", "", "");
        Ok(())
    }));
}

// ---- arguments ----

#[derive(Default, Deserialize)]
#[serde(default)]
struct SendArgs {
    conversation_id: String,
    peer: String,
    text: String,
    reply_to: String,
    attachment_ids: Vec<String>,
    expires_in_secs: Option<u64>,
    idempotency_key: String,
    keep_draft: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ListArgs {
    conversation_id: String,
    before: Option<u64>,
    after: Option<u64>,
    limit: usize,
    query: String,
    include_hidden: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MarkArgs {
    conversation_id: String,
    message_ids: Vec<String>,
    up_to_seq: Option<u64>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DeleteArgs {
    conversation_id: String,
    message_id: String,
    message_ids: Vec<String>,
    remove_files: Option<bool>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct DraftArgs {
    conversation_id: String,
    text: String,
    reply_to: String,
    attachment_ids: Vec<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct PollArgs {
    cursor: String,
    limit: usize,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct ExportArgs {
    conversation_id: String,
    include_sent: bool,
    max_messages: u32,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Bundle {
    format: String,
    version: u32,
    created_ms: u64,
    sender_name: String,
    /// Frames written by the signer.
    own: Vec<String>,
    /// Frames the signer carries for others.
    forwarded: Vec<String>,
}

fn encode_frames(frames: &[MessageFrame]) -> WfResult<Vec<String>> {
    frames
        .iter()
        .map(|f| encode_frame_wire(f).map(|b| hex(&b)))
        .collect()
}

fn decode_frames(frames: &[String]) -> WfResult<Vec<MessageFrame>> {
    frames
        .iter()
        .map(|f| {
            unhex(f)
                .and_then(|bytes| decode_frame_wire(&bytes))
                .map_err(|_| invalid("the exchange bundle is damaged"))
        })
        .collect()
}

struct Opened {
    signer: String,
    bundle: Bundle,
    own: Vec<MessageFrame>,
    forwarded: Vec<MessageFrame>,
}

fn open_bundle(args: &Value, payload: &[u8]) -> WfResult<Opened> {
    let bytes = if payload.is_empty() {
        opt_arg(args, "bundle").as_bytes()
    } else {
        payload
    };
    if bytes.is_empty() {
        return Err(invalid("an exchange bundle is required"));
    }
    if bytes.len() > MAX_BUNDLE_BYTES {
        return Err(invalid("the exchange bundle is too large"));
    }
    let signed: Signed =
        serde_json::from_slice(bytes).map_err(|_| invalid("this is not an exchange bundle"))?;
    let (signer, bundle): (String, Bundle) = signed.open(BUNDLE_DOMAIN)?;
    if bundle.format != BUNDLE_FORMAT || bundle.version != 1 {
        return Err(invalid("unsupported exchange bundle"));
    }
    if bundle.own.len() + bundle.forwarded.len() > MAX_TRANSMIT_BATCH as usize {
        return Err(invalid("the exchange bundle holds too many messages"));
    }
    text(&bundle.sender_name, 256, "bundle sender name")?;
    Ok(Opened {
        own: decode_frames(&bundle.own)?,
        forwarded: decode_frames(&bundle.forwarded)?,
        signer,
        bundle,
    })
}

fn bundle_summary(ctx: &Ctx, opened: &Opened) -> Value {
    let contacts = store(ctx);
    let contact = contacts.find_identity(&opened.signer);
    json!({
        "sender": opened.signer,
        "sender_label": contact.map_or_else(|| opened.bundle.sender_name.clone(), label),
        "is_contact": contact.is_some(),
        "is_self": opened.signer == ctx.me(),
        "blocked": contacts.is_blocked(&opened.signer),
        "created_ms": opened.bundle.created_ms,
        "messages": opened.own.len(),
        "forwarded": opened.forwarded.len(),
    })
}

// ---- operations ----

impl Chat {
    fn change<T>(&self, ctx: &Ctx, edit: impl FnOnce(&mut Doc) -> WfResult<T>) -> WfResult<T> {
        let mut doc = locked(&self.doc);
        let mut next = doc.clone();
        let out = edit(&mut next)?;
        next.threads
            .retain(|_, t| !t.draft.is_empty() || t.expiry_secs > 0 || t.hidden);
        if next.threads.len() > MAX_THREADS {
            next.threads
                .retain(|_, t| !t.draft.is_empty() || t.expiry_secs > 0);
        }
        if next.threads.len() > MAX_THREADS {
            return Err(unavailable("too many conversations have saved settings"));
        }
        let drafted: usize = next.threads.values().map(|t| t.draft.text.len()).sum();
        if drafted > MAX_DRAFT_TOTAL {
            return Err(unavailable("saved drafts are full"));
        }
        ctx.save(STATE, &next)?;
        *doc = next;
        Ok(out)
    }

    fn thread(&self, id: &str) -> Thread {
        locked(&self.doc)
            .threads
            .get(id)
            .cloned()
            .unwrap_or_default()
    }

    fn limits(ctx: &Ctx) -> WfResult<Reply> {
        let default_ttl = with(ctx, |_, dtn| {
            Ok(MessagingRuntime::default_ttl(dtn.as_ref()))
        })?;
        let transfers = ctx
            .invoke("transfers.limits.get", json!({}), &[])
            .map(|reply| reply.value)
            .unwrap_or(Value::Null);
        Ok(json!({
            "max_text_bytes": MAX_TEXT_BYTES,
            "max_draft_bytes": MAX_TEXT_BYTES,
            "max_attachments": MAX_CHAT_ATTACHMENTS,
            "min_attachment_bytes": 1,
            "max_attachment_bytes": MAX_ATTACHMENT_BYTES,
            "max_attachment_name_bytes": MAX_CHAT_ATTACHMENT_NAME,
            "max_mime_bytes": MAX_CHAT_MIME,
            "max_stored_attachments": MAX_ATTACHMENTS,
            "min_expiry_secs": MIN_EXPIRY_SECS,
            "max_expiry_secs": MAX_EXPIRY_SECS,
            "default_expiry_secs": default_ttl,
            "expiry_presets_secs": [3_600, 86_400, 604_800, MAX_EXPIRY_SECS],
            "max_idempotency_key_bytes": MAX_KEY_BYTES,
            "max_stored_messages": MAX_MESSAGE_RECORDS,
            "max_custody_messages": MAX_RELAY_RECORDS,
            "default_page": DEFAULT_PAGE,
            "max_page": MAX_PAGE,
            "max_query_bytes": MAX_QUERY_BYTES,
            "max_events": MAX_EVENTS,
            "max_bundle_bytes": MAX_BUNDLE_BYTES,
            "max_bundle_messages": MAX_TRANSMIT_BATCH,
            "remove_files_default": true,
            "transfers": transfers,
        })
        .into())
    }

    fn conversations(&self, ctx: &Ctx, args: &ListArgs) -> WfResult<Reply> {
        let query = text(&args.query, MAX_QUERY_BYTES, "query")?.to_lowercase();
        let cursor = current_cursor(ctx)?;
        let world = World::load(ctx)?;
        let threads = locked(&self.doc).threads.clone();
        let mut ids: BTreeSet<String> = world
            .messages
            .iter()
            .map(|m| m.meta.conversation.clone())
            .collect();
        let me = ctx.me();
        let mut candidates: Vec<String> = world
            .contacts
            .contacts()
            .iter()
            .map(|c| {
                c.identity()
                    .unwrap_or_else(|| unverified_conversation(&c.peer))
            })
            .filter(|id| *id != me)
            .collect();
        candidates.extend(
            threads
                .iter()
                .filter(|(_, t)| !t.draft.is_empty())
                .map(|(id, _)| id.clone()),
        );
        for id in candidates {
            let hidden = threads.get(&id).is_some_and(|t| t.hidden);
            if !is_blocked(&world.contacts, &id) && (!hidden || args.include_hidden) {
                ids.insert(id);
            }
        }
        let mut rows: Vec<Value> = ids
            .iter()
            .map(|id| world.conversation(ctx, id, &threads.get(id).cloned().unwrap_or_default()))
            .filter(|row| {
                query.is_empty()
                    || ["label", "claimed_name", "id"]
                        .iter()
                        .any(|key| opt_arg(row, key).to_lowercase().contains(&query))
                    || world
                        .thread(opt_arg(row, "id"))
                        .iter()
                        .any(|m| matches_query(m, &query))
            })
            .collect();
        rows.sort_by(|a, b| {
            let at = |row: &Value| row["last_activity_ms"].as_u64().unwrap_or(0);
            at(b).cmp(&at(a)).then_with(|| {
                opt_arg(a, "label")
                    .to_lowercase()
                    .cmp(&opt_arg(b, "label").to_lowercase())
            })
        });
        Ok(json!({
            "conversations": rows,
            "unread": world.messages.iter().filter(|m| m.unread()).count(),
            "cursor": cursor,
        })
        .into())
    }

    fn messages(ctx: &Ctx, args: &ListArgs) -> WfResult<Reply> {
        let query = text(&args.query, MAX_QUERY_BYTES, "query")?.to_lowercase();
        let only = if args.conversation_id.is_empty() {
            None
        } else {
            Some(resolve(ctx, &args.conversation_id)?)
        };
        let cursor = current_cursor(ctx)?;
        let mut world = World::load(ctx)?;
        world.attach(ctx);
        let matching: Vec<&ChatMessage> = world
            .messages
            .iter()
            .filter(|m| only.as_ref().is_none_or(|id| &m.meta.conversation == id))
            .filter(|m| args.before.is_none_or(|seq| m.meta.seq < seq))
            .filter(|m| args.after.is_none_or(|seq| m.meta.seq > seq))
            .filter(|m| query.is_empty() || matches_query(m, &query))
            .collect();
        let limit = page(args.limit);
        let more = matching.len() > limit;
        let slice = if args.after.is_some() {
            &matching[..matching.len().min(limit)]
        } else {
            &matching[matching.len().saturating_sub(limit)..]
        };
        Ok(json!({
            "messages": slice.iter().map(|m| world.message(m)).collect::<Vec<_>>(),
            "has_more": more,
            "cursor": cursor,
        })
        .into())
    }

    fn one(ctx: &Ctx, id: &str) -> WfResult<Value> {
        let mut world = World::load(ctx)?;
        world.attach(ctx);
        world
            .messages
            .iter()
            .find(|m| m.record.id == id)
            .map(|m| world.message(m))
            .ok_or_else(|| missing("message not found"))
    }

    fn send(&self, ctx: &Ctx, args: SendArgs) -> WfResult<Reply> {
        let key = text(&args.idempotency_key, MAX_KEY_BYTES, "idempotency_key")?;
        let _serial = locked(&self.sending);
        let conversation = resolve(
            ctx,
            if args.conversation_id.is_empty() {
                &args.peer
            } else {
                &args.conversation_id
            },
        )?;
        let fingerprint = digest_hex(
            json!([
                conversation,
                args.text,
                args.reply_to,
                args.attachment_ids,
                args.expires_in_secs
            ])
            .to_string()
            .as_bytes(),
        )?;
        if !key.is_empty() {
            let prior = locked(&self.doc)
                .sent
                .iter()
                .find(|s| s.key == key)
                .cloned();
            if let Some(prior) = prior {
                if prior.fingerprint != fingerprint {
                    return Err(invalid(
                        "this idempotency_key was already used for a different message",
                    ));
                }
                let mut result = prior.result;
                result["duplicate"] = json!(true);
                result["message"] =
                    Self::one(ctx, opt_arg(&result, "message_id")).unwrap_or(Value::Null);
                return Ok(result.into());
            }
        }
        let target = destination(ctx, &store(ctx), &conversation)?;
        check_text(&args.text)?;
        let body = if args.text.trim().is_empty() {
            ""
        } else {
            args.text.as_str()
        };
        if body.is_empty() && args.attachment_ids.is_empty() {
            return Err(invalid("a message needs text or an attachment"));
        }
        let ttl = match args.expires_in_secs {
            Some(secs) => check_expiry(secs)?,
            None => self.thread(&conversation).expiry_secs,
        };
        let reply_to = reply_wire(ctx, &conversation, &args.reply_to)?;
        let files = validate_attachments(ctx, &args.attachment_ids)?;
        let hold = !files.is_empty();
        if hold {
            if kind(&conversation) != "direct" {
                return Err(invalid(
                    "attachments need a contact with an endpoint identity",
                ));
            }
        }
        let header = ChatHeader {
            reply_to,
            attachments: files.iter().map(|(a, _)| a.clone()).collect(),
        };
        let now = ctx.now();
        let sent = with(ctx, |m, dtn| {
            m.send_chat(&target, body, header, hold, ttl, now, dtn)
        })?;
        let id = sent.message_id.clone();
        let mut created = Vec::new();
        if hold {
            let mut started: Vec<ChatAttachment> = Vec::new();
            let outcome = (|| -> WfResult<()> {
                for (mut entry, purpose) in files {
                    let reply = ctx.invoke(
                        "transfers.send",
                        json!({
                            "peer": target,
                            "name": entry.name,
                            "mime": entry.mime,
                            "purpose": purpose,
                            "message_id": id,
                            "attachment_id": entry.attachment_id,
                        }),
                        &[],
                    )?;
                    entry.transfer_id = opt_arg(&reply.value, "id").to_owned();
                    let local = opt_arg(&reply.value, "attachment_id");
                    if !local.is_empty() {
                        entry.attachment_id = local.to_owned();
                    }
                    created.push(json!({
                        "attachment_id": entry.attachment_id,
                        "transfer_id": entry.transfer_id,
                        "state": opt_arg(&reply.value, "state"),
                    }));
                    started.push(entry);
                }
                with(ctx, |m, dtn| {
                    m.release_held(&id, Some(started.clone()), now, dtn)
                })
            })();
            if let Err(error) = outcome {
                for entry in &started {
                    if !entry.transfer_id.is_empty() {
                        drop(ctx.invoke(
                            "transfers.cancel",
                            json!({ "id": entry.transfer_id }),
                            &[],
                        ));
                    }
                }
                // The user's files stay available for another attempt.
                self.release(ctx, vec![id.clone()], false);
                drop(with(ctx, |m, dtn| m.release_held(&id, None, now, dtn)));
                return Err(error);
            }
        }
        ctx.daemon.wake_transport_worker();
        let mut result = json!({
            "message_id": id,
            "conversation_id": conversation,
            "status": sent.status,
            "expires_ms": sent.expires_at_ms,
            "attachments": created,
            "duplicate": false,
        });
        let saved = self.change(ctx, |doc| {
            if let Some(thread) = doc.threads.get_mut(&conversation) {
                thread.hidden = false;
                if !args.keep_draft {
                    thread.draft = Draft::default();
                }
            }
            if !key.is_empty() {
                if doc.sent.len() >= MAX_SENT_KEYS {
                    doc.sent.pop_front();
                }
                doc.sent.push_back(Sent {
                    key,
                    fingerprint,
                    result: result.clone(),
                });
            }
            Ok(())
        });
        if let Err(error) = saved {
            // The message exists; reporting failure would invite a duplicate.
            ctx.log("warn", &format!("chat send bookkeeping failed: {error}"));
        }
        result["message"] = Self::one(ctx, &id).unwrap_or(Value::Null);
        Ok(result.into())
    }

    fn mark_read(ctx: &Ctx, args: MarkArgs) -> WfResult<Reply> {
        if args.conversation_id.is_empty() && args.message_ids.is_empty() {
            return Err(invalid("conversation_id or message_ids is required"));
        }
        if args.message_ids.len() > MAX_MESSAGE_RECORDS {
            return Err(invalid("too many message ids"));
        }
        let only = if args.conversation_id.is_empty() {
            None
        } else {
            Some(resolve(ctx, &args.conversation_id)?)
        };
        let now = ctx.now();
        let (marked, unread) = with(ctx, |m, dtn| {
            let ids: Vec<String> = m
                .chat_messages()
                .into_iter()
                .filter(ChatMessage::unread)
                .filter(|msg| only.as_ref().is_none_or(|id| &msg.meta.conversation == id))
                .filter(|msg| {
                    args.message_ids.is_empty() || args.message_ids.contains(&msg.record.id)
                })
                .filter(|msg| args.up_to_seq.is_none_or(|seq| msg.meta.seq <= seq))
                .map(|msg| msg.record.id)
                .collect();
            let marked = m.mark_messages_read(&ids, now, dtn)?.marked;
            Ok((marked, m.unread_total()))
        })?;
        if marked > 0 {
            ctx.daemon.wake_transport_worker();
        }
        Ok(json!({ "marked": marked, "unread": unread }).into())
    }

    fn unread(ctx: &Ctx) -> WfResult<Reply> {
        let counts = with(ctx, |m, _| {
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for message in m.chat_messages().iter().filter(|m| m.unread()) {
                *counts.entry(message.meta.conversation.clone()).or_default() += 1;
            }
            Ok(counts)
        })?;
        let total: usize = counts.values().sum();
        Ok(json!({ "unread": total, "conversations": counts }).into())
    }

    fn poll(ctx: &Ctx, args: &PollArgs) -> WfResult<Reply> {
        let limit = page(args.limit);
        let contacts = store(ctx);
        with(ctx, |m, _| {
            let position = m.event_position();
            let unread = m.unread_total();
            let reset = |reset: bool| {
                json!({ "events": [], "cursor": cursor(&position), "reset": reset, "more": false, "unread": unread })
            };
            if args.cursor.is_empty() {
                return Ok(reset(false));
            }
            let (epoch, seq) = args
                .cursor
                .split_once(':')
                .and_then(|(epoch, seq)| Some((epoch, seq.parse::<u64>().ok()?)))
                .ok_or_else(|| invalid("invalid cursor"))?;
            if epoch != position.0 {
                return Ok(reset(true));
            }
            let (mut events, gap) = m.events_after(seq, limit + 1);
            if gap {
                return Ok(reset(true));
            }
            let more = events.len() > limit;
            events.truncate(limit);
            let next = events.last().map_or(position.1, |e| e.seq);
            events.retain(|e| {
                matches!(e.kind, "blocked" | "deleted") || !is_blocked(&contacts, &e.conversation_id)
            });
            Ok(json!({
                "events": to_value(&events)?,
                "cursor": format!("{}:{next}", position.0),
                "reset": false,
                "more": more,
                "unread": unread,
            }))
        })
        .map(Reply::from)
    }

    fn try_release(ctx: &Ctx, ids: &[String], remove: bool) -> WfResult<Value> {
        if ctx.feature("transfers").is_none() {
            return Ok(Value::Null);
        }
        ctx.invoke(
            "transfers.release",
            json!({ "message_ids": ids, "remove_files": remove }),
            &[],
        )
        .map(|reply| reply.value)
    }

    /// Releases attachments, remembering failures for a later retry.
    fn release(&self, ctx: &Ctx, ids: Vec<String>, remove: bool) -> (bool, Value) {
        if ids.is_empty() {
            return (true, Value::Null);
        }
        match Self::try_release(ctx, &ids, remove) {
            Ok(value) => (true, value),
            Err(error) => {
                ctx.log("warn", &format!("releasing attachments failed: {error}"));
                drop(self.change(ctx, |doc| {
                    if doc.releases.len() < 64 {
                        doc.releases.push((ids, remove));
                    }
                    Ok(())
                }));
                (false, Value::Null)
            }
        }
    }

    fn delete(&self, ctx: &Ctx, mut args: DeleteArgs, whole: bool) -> WfResult<Reply> {
        let remove = args.remove_files.unwrap_or(true);
        let conversation = if whole {
            Some(resolve(ctx, &args.conversation_id)?)
        } else {
            None
        };
        if !args.message_id.is_empty() {
            args.message_ids.push(args.message_id);
        }
        if !whole && (args.message_ids.is_empty() || args.message_ids.len() > MAX_MESSAGE_RECORDS) {
            return Err(invalid("between 1 and 1024 message ids are required"));
        }
        let ids = with(ctx, |m, _| {
            let ids: Vec<String> = match &conversation {
                Some(id) => m.conversation_ids(id),
                None => {
                    let unique: BTreeSet<String> = args
                        .message_ids
                        .into_iter()
                        .filter(|id| m.has_message(id))
                        .collect();
                    unique.into_iter().collect()
                }
            };
            Ok(ids)
        })?;
        // Release first so transfers still see which messages these were.
        let (released, files) = self.release(ctx, ids.clone(), remove);
        let deleted = with(ctx, |m, _| m.delete_messages(&ids))?;
        let touched = {
            let doc = locked(&self.doc);
            conversation.as_ref().is_some()
                || doc
                    .threads
                    .values()
                    .any(|t| ids.contains(&t.draft.reply_to))
        };
        if touched {
            self.change(ctx, |doc| {
                for thread in doc.threads.values_mut() {
                    if ids.contains(&thread.draft.reply_to) {
                        thread.draft.reply_to.clear();
                    }
                }
                if let Some(id) = &conversation {
                    doc.threads.insert(
                        id.clone(),
                        Thread {
                            hidden: true,
                            ..Thread::default()
                        },
                    );
                }
                Ok(())
            })?;
        }
        if let Some(id) = &conversation {
            event(ctx, "conversation", id);
        }
        Ok(json!({
            "deleted": deleted,
            "message_ids": ids,
            "remove_files": remove,
            "files_released": released,
            "files": files,
        })
        .into())
    }

    fn set_draft(&self, ctx: &Ctx, args: DraftArgs) -> WfResult<Reply> {
        let id = resolve(ctx, &args.conversation_id)?;
        check_text(&args.text)?;
        check_count(&args.attachment_ids)?;
        reply_wire(ctx, &id, &args.reply_to)?;
        for file in &args.attachment_ids {
            stored_attachment(ctx, file)?;
        }
        let mut draft = Draft {
            text: args.text,
            reply_to: args.reply_to,
            attachment_ids: args.attachment_ids,
            updated_ms: ctx.now(),
        };
        if draft.is_empty() {
            draft = Draft::default();
        }
        self.change(ctx, |doc| {
            let thread = doc.threads.entry(id.clone()).or_default();
            if !draft.is_empty() {
                thread.hidden = false;
            }
            thread.draft = draft.clone();
            Ok(())
        })?;
        event(ctx, "draft", &id);
        Ok(json!({ "conversation_id": id, "draft": draft }).into())
    }

    fn custody(ctx: &Ctx) -> WfResult<Reply> {
        let now = ctx.now();
        ctx.daemon.with_services(|services| {
            let listing = services.list_messages(now)?;
            let (m, _) = services.messaging_parts();
            let held = m.custody();
            let entries: Vec<Value> = held
                .iter()
                .map(|r| {
                    json!({
                        "id": r.id,
                        "source": r.source,
                        "destination": r.destination,
                        "status": r.status,
                        "envelope": r.envelope,
                        "bytes": r.body.len(),
                        "created_ms": r.created_ms,
                        "expires_ms": r.expires_ms,
                    })
                })
                .collect();
            Ok(json!({
                "relay_enabled": m.relay_enabled(),
                "queued": held.iter().filter(|r| matches!(r.status.as_str(), "relay_queued" | "transmitting")).count(),
                "entries": entries,
                "store_entries": listing.custody_entries,
                "store_bytes": listing.store_forward_bytes,
                "store_max_bytes": listing.store_forward_max_bytes,
            }))
        })
        .map(Reply::from)
    }

    fn export(ctx: &Ctx, args: &ExportArgs) -> WfResult<Reply> {
        let identity = ctx.identity()?;
        let only = if args.conversation_id.is_empty() {
            None
        } else {
            Some(resolve(ctx, &args.conversation_id)?)
        };
        let limit = if args.max_messages == 0 {
            DEFAULT_TRANSMIT_BATCH
        } else {
            args.max_messages.min(MAX_TRANSMIT_BATCH)
        };
        let now = ctx.now();
        let (own, forwarded, name) = with(ctx, |m, _| {
            let (own, forwarded) =
                m.export_frames(only.as_deref(), args.include_sent, now, limit as usize)?;
            Ok((own, forwarded, m.local_id().to_owned()))
        })?;
        if own.is_empty() && forwarded.is_empty() {
            return Ok(
                json!({ "messages": 0, "forwarded": 0, "bytes": 0, "file_name": null }).into(),
            );
        }
        let bundle = Bundle {
            format: BUNDLE_FORMAT.into(),
            version: 1,
            created_ms: now,
            sender_name: name.chars().filter(|c| !c.is_control()).take(64).collect(),
            own: encode_frames(&own)?,
            forwarded: encode_frames(&forwarded)?,
        };
        let bytes = serde_json::to_vec(&Signed::sign(&identity, BUNDLE_DOMAIN, &bundle)?)
            .map_err(|_| storage("cannot encode bundle"))?;
        ctx.put_blob(BUNDLE_AREA, BUNDLE_KEY, &bytes)?;
        Ok(Self::bundle_reply(&bundle, bytes))
    }

    fn bundle_reply(bundle: &Bundle, bytes: Vec<u8>) -> Reply {
        Reply::with_payload(
            json!({
                "messages": bundle.own.len(),
                "forwarded": bundle.forwarded.len(),
                "created_ms": bundle.created_ms,
                "bytes": bytes.len(),
                "file_name": format!("messages-{}.qlbundle", bundle.created_ms),
                "mime": "application/vnd.quantlinks.chat-bundle+json",
            }),
            bytes,
        )
    }

    fn last_bundle(ctx: &Ctx) -> WfResult<Reply> {
        let bytes = ctx
            .get_blob(BUNDLE_AREA, BUNDLE_KEY)?
            .ok_or_else(|| missing("no exchange bundle has been exported"))?;
        let opened = open_bundle(&Value::Null, &bytes)?;
        Ok(Self::bundle_reply(&opened.bundle, bytes))
    }

    fn import(ctx: &Ctx, args: &Value, payload: &[u8]) -> WfResult<Reply> {
        let opened = open_bundle(args, payload)?;
        if opened.signer == ctx.me() {
            return Err(invalid("this bundle was exported by this node"));
        }
        if ctx.is_blocked(&opened.signer) {
            return Err(denied("this identity is blocked"));
        }
        let now = ctx.now();
        let mut summary = bundle_summary(ctx, &opened);
        let (own, carried) = with(ctx, |m, dtn| {
            Ok((
                m.ingest_from(&opened.signer, &opened.own, now, dtn)?,
                m.ingest_frames(&opened.forwarded, now, dtn)?,
            ))
        })?;
        ctx.daemon.wake_transport_worker();
        let mut errors = own.errors;
        errors.extend(carried.errors);
        errors.truncate(16);
        summary["accepted"] = json!(own.accepted + carried.accepted);
        summary["received"] = json!(own.received + carried.received);
        summary["unverified"] = json!(carried.received);
        summary["relayed"] = json!(own.relayed + carried.relayed);
        summary["rejected"] = json!(own.rejected + carried.rejected);
        summary["errors"] = json!(errors);
        Ok(summary.into())
    }

    fn maintain(&self, ctx: &Ctx) {
        let now = ctx.now();
        let paused = ctx.paused();
        drop(with(ctx, |m, dtn| {
            m.expire_queued(now);
            if !paused {
                m.retry_receipts(now, dtn);
            }
            Ok(())
        }));
        let pending = locked(&self.doc).releases.clone();
        if pending.is_empty() || paused {
            return;
        }
        let left: Vec<_> = pending
            .iter()
            .filter(|(ids, remove)| Self::try_release(ctx, ids, *remove).is_err())
            .cloned()
            .collect();
        if left.len() != pending.len() {
            drop(self.change(ctx, |doc| {
                doc.releases
                    .retain(|r| !pending.contains(r) || left.contains(r));
                Ok(())
            }));
        }
    }
}

fn matches_query(message: &ChatMessage, query: &str) -> bool {
    message.record.body.to_lowercase().contains(query)
        || message
            .meta
            .attachments
            .iter()
            .any(|a| a.name.to_lowercase().contains(query))
}

impl Feature for Chat {
    fn name(&self) -> &'static str {
        "chat"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        with(ctx, |m, _| {
            Ok(json!({ "unread": m.unread_total(), "cursor": cursor(&m.event_position()) }))
        })
        .unwrap_or(Value::Null)
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        match op {
            "limits.get" => Self::limits(ctx),
            "conversations.list" => self.conversations(ctx, &parse(args)?),
            "conversations.get" => {
                let id = conversation_arg(ctx, &args)?;
                let world = World::load(ctx)?;
                Ok(
                    json!({ "conversation": world.conversation(ctx, &id, &self.thread(&id)) })
                        .into(),
                )
            }
            "conversations.open" => {
                let id = conversation_arg(ctx, &args)?;
                if self.thread(&id).hidden {
                    self.change(ctx, |doc| {
                        doc.threads.entry(id.clone()).or_default().hidden = false;
                        Ok(())
                    })?;
                    event(ctx, "conversation", &id);
                }
                let world = World::load(ctx)?;
                Ok(
                    json!({ "conversation": world.conversation(ctx, &id, &self.thread(&id)) })
                        .into(),
                )
            }
            "conversations.delete" => self.delete(ctx, parse(args)?, true),
            "messages.list" => Self::messages(ctx, &parse(args)?),
            "messages.get" => {
                Ok(json!({ "message": Self::one(ctx, arg(&args, "message_id")?)? }).into())
            }
            "messages.delete" => self.delete(ctx, parse(args)?, false),
            "send" => self.send(ctx, parse(args)?),
            "mark_read" => Self::mark_read(ctx, parse(args)?),
            "unread.get" => Self::unread(ctx),
            "events.poll" => Self::poll(ctx, &parse(args)?),
            "draft.get" => {
                let id = conversation_arg(ctx, &args)?;
                let draft = self.thread(&id).draft;
                Ok(json!({ "conversation_id": id, "draft": draft }).into())
            }
            "draft.set" => self.set_draft(ctx, parse(args)?),
            "draft.clear" => {
                let id = conversation_arg(ctx, &args)?;
                self.set_draft(
                    ctx,
                    DraftArgs {
                        conversation_id: id,
                        ..DraftArgs::default()
                    },
                )
            }
            "expiry.set" => {
                let id = conversation_arg(ctx, &args)?;
                let secs = check_expiry(
                    args.get("expiry_secs")
                        .and_then(Value::as_u64)
                        .ok_or_else(|| invalid("expiry_secs is required"))?,
                )?;
                self.change(ctx, |doc| {
                    doc.threads.entry(id.clone()).or_default().expiry_secs = secs;
                    Ok(())
                })?;
                event(ctx, "conversation", &id);
                Ok(json!({ "conversation_id": id, "expiry_secs": secs }).into())
            }
            "add_contact" => {
                let message_id = opt_arg(&args, "message_id");
                let world = World::load(ctx)?;
                let (id, name) = if message_id.is_empty() {
                    let id = conversation_arg(ctx, &args)?;
                    if kind(&id) != "direct" {
                        return Err(invalid("this sender has no authenticated identity"));
                    }
                    let name = world
                        .thread(&id)
                        .iter()
                        .rev()
                        .find(|m| !outgoing(m))
                        .and_then(|m| {
                            crate::workspace::validate_display_name(claimed(m), false).ok()
                        })
                        .unwrap_or_default();
                    (id, name)
                } else {
                    let message = world
                        .messages
                        .iter()
                        .find(|m| m.record.id == message_id && !outgoing(m))
                        .ok_or_else(|| missing("message not found"))?;
                    let endpoint = message.meta.endpoint.clone();
                    if endpoint.is_empty() {
                        return Err(invalid("this sender has no authenticated identity"));
                    }
                    let name = crate::workspace::validate_display_name(claimed(message), false)
                        .unwrap_or_default();
                    (endpoint, name)
                };
                ctx.invoke(
                    "contacts.add",
                    json!({ "endpoint": id, "petname": opt_arg(&args, "petname"), "claimed_name": name }),
                    &[],
                )
            }
            "block" => {
                let id = conversation_arg(ctx, &args)?;
                if id == SELF_CONVERSATION {
                    return Err(invalid("this node cannot block itself"));
                }
                let peer = id.strip_prefix(UNVERIFIED_PREFIX).unwrap_or(&id);
                ctx.invoke("policy.block", json!({ "peer": peer }), &[])?;
                event(ctx, "conversation", &id);
                Ok(json!({ "conversation_id": id, "peer": peer, "blocked": true }).into())
            }
            "custody.list" => Self::custody(ctx),
            "exchange.export" => Self::export(ctx, &parse(args)?),
            "exchange.last" => Self::last_bundle(ctx),
            "exchange.preview" => Ok(bundle_summary(ctx, &open_bundle(&args, payload)?).into()),
            "exchange.import" => Self::import(ctx, &args, payload),
            _ => Err(unknown(op)),
        }
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        drop(with(ctx, |m, _| {
            m.drop_outbound_to(peer);
            Ok(())
        }));
    }

    fn tick(&self, ctx: &Ctx) {
        let Ok((_, seq)) = with(ctx, |m, _| Ok(m.event_position())) else {
            return;
        };
        let mono = ctx.mono();
        let (changed, due) = {
            let mut live = locked(&self.live);
            let changed = live.seen != seq;
            live.seen = seq;
            let due = mono.saturating_sub(live.maintained) >= MAINTENANCE_MS;
            if due {
                live.maintained = mono;
            }
            (changed, due)
        };
        if changed {
            ctx.changed();
        }
        if due {
            self.maintain(ctx);
        }
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(
            op,
            "draft.set"
                | "draft.clear"
                | "expiry.set"
                | "conversations.open"
                | "block"
                | "exchange.last"
        )
    }
}
