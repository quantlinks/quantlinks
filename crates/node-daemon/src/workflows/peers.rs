// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Directory of saved contacts and discovered peers.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::{Value, json};

use super::contacts::{label, short};
use super::util::*;
use super::{Ctx, Feature, Reply, unknown};
use crate::messaging::chat::{UNVERIFIED_PREFIX, as_endpoint, unverified_conversation};
use crate::workspace::ContactRecord;

const MAX_PEERS: usize = 4096;

/// One row in the people directory.
struct PeerRow {
    id: String,
    endpoint: String,
    peer: String,
    label: String,
    claimed_name: String,
    contact: bool,
    blocked: bool,
    verified: bool,
    presence: String,
    online: bool,
    rtt_ms: Option<u64>,
    unread: u64,
    last_activity_ms: u64,
    last_message: String,
    service_kinds: BTreeSet<String>,
    conversation_id: String,
}

impl PeerRow {
    fn discovered(id: String) -> Self {
        let endpoint = as_endpoint(&id).unwrap_or_default();
        let conversation_id = if endpoint.is_empty() {
            unverified_conversation(&id)
        } else {
            endpoint.clone()
        };
        Self {
            label: if endpoint.is_empty() {
                id.clone()
            } else {
                short(&endpoint)
            },
            id: id.clone(),
            endpoint,
            peer: id,
            claimed_name: String::new(),
            contact: false,
            blocked: false,
            verified: false,
            presence: String::from("unknown"),
            online: false,
            rtt_ms: None,
            unread: 0,
            last_activity_ms: 0,
            last_message: String::new(),
            service_kinds: BTreeSet::new(),
            conversation_id,
        }
    }

    fn value(&self) -> Value {
        json!({
            "id": self.id,
            "endpoint": self.endpoint,
            "peer": self.peer,
            "label": self.label,
            "claimed_name": self.claimed_name,
            "contact": self.contact,
            "discovered": !self.contact,
            "blocked": self.blocked,
            "verified": self.verified,
            "presence": self.presence,
            "online": self.online,
            "rtt_ms": self.rtt_ms,
            "unread": self.unread,
            "last_activity_ms": self.last_activity_ms,
            "last_message": self.last_message,
            "service_kinds": self.service_kinds.iter().cloned().collect::<Vec<_>>(),
            "conversation_id": self.conversation_id,
        })
    }
}

fn bare_peer(raw: &str) -> &str {
    let trimmed = raw.trim();
    trimmed
        .strip_prefix(UNVERIFIED_PREFIX)
        .unwrap_or(trimmed)
        .trim()
}

fn contact_key(contact: &ContactRecord) -> String {
    contact.identity().unwrap_or_else(|| contact.peer.clone())
}

/// Maps a unique contact name onto that contact's directory key.
fn name_aliases(contacts: &[ContactRecord]) -> BTreeMap<String, String> {
    let mut owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for contact in contacts {
        let key = contact_key(contact);
        if key.is_empty() {
            continue;
        }
        for name in [&contact.peer, &contact.petname, &contact.claimed_name] {
            let name = name.trim();
            if name.is_empty() || as_endpoint(name).is_some() {
                continue;
            }
            owners
                .entry(name.to_lowercase())
                .or_default()
                .insert(key.clone());
        }
    }
    owners
        .into_iter()
        .filter_map(|(name, keys)| {
            (keys.len() == 1)
                .then(|| keys.into_iter().next())
                .flatten()
                .map(|key| (name, key))
        })
        .collect()
}

fn resolve_key(raw: &str, aliases: &BTreeMap<String, String>) -> String {
    let bare = bare_peer(raw);
    if let Some(endpoint) = as_endpoint(bare) {
        return endpoint;
    }
    aliases
        .get(&bare.to_lowercase())
        .cloned()
        .unwrap_or_else(|| bare.to_owned())
}

fn remember(rows: &mut BTreeMap<String, PeerRow>, raw: &str, aliases: &BTreeMap<String, String>) {
    let _inserted = ensure(rows, raw, aliases).is_some();
}

fn ensure<'a>(
    rows: &'a mut BTreeMap<String, PeerRow>,
    raw: &str,
    aliases: &BTreeMap<String, String>,
) -> Option<&'a mut PeerRow> {
    let key = resolve_key(raw, aliases);
    if key.is_empty() || key == "self" {
        return None;
    }
    Some(
        rows.entry(key.clone())
            .or_insert_with(|| PeerRow::discovered(key)),
    )
}

fn apply_contact(ctx: &Ctx, row: &mut PeerRow, contact: &ContactRecord) {
    let identity = contact.identity().unwrap_or_default();
    row.contact = true;
    row.peer = contact.peer.clone();
    row.endpoint = identity.clone();
    row.id = if identity.is_empty() {
        contact.peer.clone()
    } else {
        identity.clone()
    };
    row.label = label(contact);
    row.claimed_name = contact.claimed_name.clone();
    row.verified = !identity.is_empty() && contact.verified;
    row.conversation_id = if identity.is_empty() {
        unverified_conversation(&contact.peer)
    } else {
        identity.clone()
    };
    let key = if identity.is_empty() {
        contact.peer.as_str()
    } else {
        identity.as_str()
    };
    row.blocked = contact.blocked || ctx.is_blocked(key);
    if let Ok(services) = ctx.daemon.contact_services(contact, ctx.now()) {
        for service in services {
            if !service.kind.is_empty() {
                row.service_kinds.insert(service.kind);
            }
        }
    } else if !identity.is_empty()
        && let Ok(services) = ctx
            .daemon
            .service_descriptors_for_peer(&identity, ctx.now())
    {
        for service in services {
            if !service.kind.is_empty() {
                row.service_kinds.insert(service.kind);
            }
        }
    }
}

fn apply_presence(row: &mut PeerRow, live: &BTreeMap<String, (&'static str, Option<u64>)>) {
    if row.blocked {
        row.presence = String::from("offline");
        row.online = false;
        row.rtt_ms = None;
        return;
    }
    let key = if row.endpoint.is_empty() {
        row.id.as_str()
    } else {
        row.endpoint.as_str()
    };
    if let Some((state, rtt)) = live.get(key) {
        row.presence = (*state).to_owned();
        row.online = *state == "online";
        row.rtt_ms = rtt.filter(|_| row.online);
    } else if row.presence == "unknown" && row.contact {
        row.presence = String::from("offline");
        row.online = false;
    }
}

fn merge_conversation(row: &mut PeerRow, conversation: &Value) {
    if let Some(label) = conversation.get("label").and_then(Value::as_str)
        && !label.is_empty()
        && !row.contact
    {
        row.label = label.to_owned();
    }
    if let Some(name) = conversation.get("claimed_name").and_then(Value::as_str)
        && !name.is_empty()
        && row.claimed_name.is_empty()
    {
        row.claimed_name = name.to_owned();
    }
    let unread = conversation
        .get("unread")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    row.unread = row.unread.saturating_add(unread);
    let activity = conversation
        .get("last_activity_ms")
        .and_then(Value::as_u64)
        .unwrap_or(0);
    let excerpt = conversation
        .get("last_message")
        .and_then(|value| value.get("excerpt"))
        .and_then(Value::as_str)
        .unwrap_or("");
    if activity >= row.last_activity_ms {
        row.last_activity_ms = activity;
        if !excerpt.is_empty() {
            row.last_message = excerpt.to_owned();
        }
        if let Some(id) = conversation.get("id").and_then(Value::as_str)
            && !id.is_empty()
        {
            row.conversation_id = id.to_owned();
        }
    }
    if conversation.get("blocked").and_then(Value::as_bool) == Some(true) {
        row.blocked = true;
    }
}

fn text_field<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or("")
}

fn list(ctx: &Ctx) -> WfResult<Reply> {
    let me = ctx.me();
    let mut rows = BTreeMap::new();
    let records = ctx.daemon.contacts_snapshot()?;
    let aliases = name_aliases(&records);
    for contact in &records {
        let key = contact_key(contact);
        if key.is_empty() || key == me {
            continue;
        }
        if let Some(row) = ensure(&mut rows, &key, &aliases) {
            apply_contact(ctx, row, contact);
        }
    }

    let live: BTreeMap<String, (&'static str, Option<u64>)> = ctx
        .peers()
        .into_iter()
        .filter(|view| view.peer != me)
        .map(|view| (view.peer, (view.state, view.rtt_ms)))
        .collect();
    for peer in live.keys() {
        remember(&mut rows, peer, &aliases);
    }

    if let Ok(reply) = ctx.invoke("chat.conversations.list", json!({}), &[])
        && let Some(conversations) = reply.value.get("conversations").and_then(Value::as_array)
    {
        for conversation in conversations {
            let id = text_field(conversation, "id");
            if id.is_empty() || id == "self" || id == me {
                continue;
            }
            let contact_id = text_field(conversation, "contact_id");
            let endpoint = text_field(conversation, "endpoint");
            let raw = if !contact_id.is_empty() {
                contact_id
            } else if !endpoint.is_empty() {
                endpoint
            } else {
                id
            };
            if resolve_key(raw, &aliases) == me {
                continue;
            }
            if let Some(row) = ensure(&mut rows, raw, &aliases) {
                merge_conversation(row, conversation);
            }
        }
    }

    if let Ok(reply) = ctx.invoke("transfers.list", json!({}), &[])
        && let Some(transfers) = reply.value.get("transfers").and_then(Value::as_array)
    {
        for transfer in transfers {
            if let Some(peer) = transfer.get("peer").and_then(Value::as_str) {
                remember(&mut rows, peer, &aliases);
            }
        }
    }

    if let Ok(reply) = ctx.invoke("sites.publishers.list", json!({}), &[])
        && let Some(peers) = reply.value.get("peers").and_then(Value::as_array)
    {
        for peer in peers.iter().filter_map(Value::as_str) {
            remember(&mut rows, peer, &aliases);
        }
    }

    if let Ok(reply) = ctx.invoke("policy.list", json!({}), &[])
        && let Some(blocked) = reply.value.get("blocked").and_then(Value::as_array)
    {
        for entry in blocked {
            if let Some(peer) = entry.get("peer").and_then(Value::as_str)
                && resolve_key(peer, &aliases) != me
                && let Some(row) = ensure(&mut rows, peer, &aliases)
            {
                row.blocked = true;
                if row.label.is_empty()
                    && let Some(name) = entry.get("name").and_then(Value::as_str)
                    && !name.is_empty()
                {
                    row.label = name.to_owned();
                }
            }
        }
    }

    for row in rows.values_mut() {
        apply_presence(row, &live);
        if row.endpoint.len() == 32 && row.service_kinds.is_empty() && !row.blocked {
            if let Ok(services) = ctx
                .daemon
                .service_descriptors_for_peer(&row.endpoint, ctx.now())
            {
                for service in services {
                    if !service.kind.is_empty() {
                        row.service_kinds.insert(service.kind);
                    }
                }
            }
        }
    }

    let mut list: Vec<PeerRow> = rows.into_values().collect();
    list.sort_by(|left, right| {
        right
            .unread
            .cmp(&left.unread)
            .then_with(|| right.last_activity_ms.cmp(&left.last_activity_ms))
            .then_with(|| left.contact.cmp(&right.contact).reverse())
            .then_with(|| left.label.to_lowercase().cmp(&right.label.to_lowercase()))
    });
    list.truncate(MAX_PEERS);
    Ok(json!({
        "peers": list.iter().map(PeerRow::value).collect::<Vec<_>>(),
        "limit": MAX_PEERS,
    })
    .into())
}

struct Peers;

impl Feature for Peers {
    fn name(&self) -> &'static str {
        "peers"
    }

    fn call(&self, ctx: &Ctx, op: &str, _args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "list" => list(ctx),
            _ => Err(unknown(op)),
        }
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        list(ctx)
            .ok()
            .map(|reply| {
                json!({
                    "count": reply.value.get("peers").and_then(Value::as_array).map_or(0, Vec::len),
                })
            })
            .unwrap_or(Value::Null)
    }
}

pub(crate) fn open(_ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    Ok(vec![Arc::new(Peers)])
}
