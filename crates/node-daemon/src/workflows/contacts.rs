// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Contacts keyed by authenticated endpoint: links, binding, verification,
//! and service lookup.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::util::*;
use super::{Ctx, DaemonState, Feature, Inbound, Reply, unknown};
use crate::service_directory::ServiceDirectory;
use crate::workspace::{
    ContactRecord, ContactStore, MAX_WORKSPACE_CONTACTS, safety_number, validate_contact_endpoint,
    validate_display_name, validate_peer,
};

const STATE: &str = "contacts";
const MAX_LINK_BYTES: usize = 8192;
const MAX_CATALOG_BYTES: usize = 256 * 1024;
const CATALOG_COOLDOWN_MS: u64 = 5_000;
const SAFETY_SCHEME: &str = "quantlinks.contact.safety-number.v2";

fn rebind_required() -> crate::error::DaemonError {
    denied(
        "rebind_required: this contact is bound to another endpoint; confirm the change explicitly",
    )
}

impl DaemonState {
    /// Key under which a contact's services are looked up: its endpoint, or
    /// the endpoint derived from a `did:key`. Names never select services.
    pub(crate) fn contact_service_key(contact: &ContactRecord) -> String {
        contact
            .identity()
            .or_else(|| did_endpoint(&contact.peer))
            .unwrap_or_default()
    }

    pub(crate) fn contact_services(
        &self,
        contact: &ContactRecord,
        now_ms: u64,
    ) -> WfResult<Vec<net_api::WorkspaceServiceDescriptor>> {
        let key = Self::contact_service_key(contact);
        if key.is_empty() || locked(&self.contacts).is_blocked(&key) {
            return Ok(Vec::new());
        }
        self.service_descriptors_for_peer(&key, now_ms)
    }

    /// Legacy upsert. An existing binding changes only when `rebind` is set.
    pub(crate) fn upsert_contact_checked(
        &self,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        rebind: bool,
        now_ms: u64,
    ) -> WfResult<bool> {
        let peer = validate_peer(peer)?;
        let endpoint = validate_contact_endpoint(endpoint)?;
        if rebind && endpoint.is_empty() {
            return Err(invalid("endpoint is required to rebind a contact"));
        }
        let wanted = if endpoint.is_empty() {
            validate_contact_endpoint(&peer).unwrap_or_default()
        } else {
            endpoint.clone()
        };
        let mut guard = locked(&self.contacts);
        let mut next = guard.clone();
        let existing = next.find(&peer).or_else(|| {
            if wanted.is_empty() {
                None
            } else {
                next.find_identity(&wanted)
            }
        });
        let target = match existing {
            Some(found) => found.peer.clone(),
            None if rebind => return Err(missing("contact not found")),
            None => {
                let own = validate_contact_endpoint(&peer).unwrap_or_default();
                if !own.is_empty() && own != wanted {
                    return Err(invalid("peer and endpoint name different identities"));
                }
                peer
            }
        };
        if next.find(&target).is_some() {
            next.bind_endpoint(&target, &endpoint, rebind)?;
        }
        // Binding may have moved a key that was the old endpoint.
        let target = if next.find(&target).is_some() {
            target
        } else if let Some(moved) = next.find_identity(&endpoint) {
            moved.peer.clone()
        } else {
            target
        };
        let added = next.upsert(&target, petname, claimed_name, now_ms)?;
        next.bind_endpoint(&target, &endpoint, rebind)?;
        if let Some(dir) = &self.state_dir {
            next.save(dir)?;
        }
        *guard = next;
        drop(guard);
        if let Some(ctx) = self.workflow_ctx() {
            ctx.changed();
        }
        Ok(added)
    }
}

// ---- links ----

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Link {
    endpoint: String,
    /// Name-like `peer` value of an older link. It never grants trust.
    legacy_peer: String,
    name: String,
}

fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode_component(value: &str) -> WfResult<String> {
    let bad = || invalid("malformed contact link");
    let raw = value.as_bytes();
    let mut out = Vec::with_capacity(raw.len());
    let mut index = 0;
    while index < raw.len() {
        match raw[index] {
            b'+' => out.push(b' '),
            b'%' => {
                let pair = value.get(index + 1..index + 3).ok_or_else(bad)?;
                out.extend(unhex(pair).map_err(|_| bad())?);
                index += 2;
            }
            byte => out.push(byte),
        }
        index += 1;
    }
    String::from_utf8(out).map_err(|_| bad())
}

fn build_link(endpoint: &str, name: &str) -> String {
    let mut link = format!("p2p://contact?peer={endpoint}");
    if let Ok(name) = validate_display_name(name, true) {
        link.push_str("&name=");
        link.push_str(&encode_component(&name));
    }
    link.push_str("&endpoint=");
    link.push_str(endpoint);
    link
}

fn parse_link(input: &str) -> WfResult<Link> {
    let input = input.trim();
    if input.is_empty() {
        return Err(invalid("a contact link is required"));
    }
    if input.len() > MAX_LINK_BYTES {
        return Err(invalid("contact link is too long"));
    }
    let scheme = input.get(..6).unwrap_or("").to_ascii_lowercase();
    let (peer, name, given) = if scheme == "p2p://" {
        let rest = &input[6..];
        let rest = rest.split('#').next().unwrap_or("");
        let (host, query) = rest.split_once('?').unwrap_or((rest, ""));
        if !host.trim_end_matches('/').eq_ignore_ascii_case("contact") {
            return Err(invalid("this is not a contact link"));
        }
        let mut fields = BTreeMap::new();
        for pair in query.split('&').filter(|pair| !pair.is_empty()) {
            let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
            let key = decode_component(key)?;
            if !matches!(key.as_str(), "peer" | "did" | "name" | "endpoint") {
                continue;
            }
            if fields.insert(key, decode_component(value)?).is_some() {
                return Err(invalid("contact link repeats a field"));
            }
        }
        let mut take = |key: &str| fields.remove(key).unwrap_or_default();
        let (peer, did) = (take("peer"), take("did"));
        (
            if peer.trim().is_empty() { did } else { peer },
            take("name"),
            take("endpoint"),
        )
    } else if input.contains("://") {
        return Err(invalid("this is not a contact link"));
    } else {
        (input.to_owned(), String::new(), String::new())
    };
    let given =
        validate_contact_endpoint(&given).map_err(|_| invalid("invalid contact endpoint"))?;
    let peer = peer.trim();
    let derived = endpoint(peer).ok().or_else(|| did_endpoint(peer));
    let endpoint = match (derived.clone(), given.is_empty()) {
        (Some(derived), false) if derived != given => {
            return Err(invalid("contact link names two different identities"));
        }
        (Some(derived), _) => derived,
        (None, false) => given,
        (None, true) => {
            return Err(invalid("this contact link carries no endpoint identity"));
        }
    };
    let legacy_peer = if derived.is_none() && !peer.is_empty() {
        validate_peer(peer).map_err(|_| invalid("invalid peer in contact link"))?
    } else {
        String::new()
    };
    let name =
        validate_display_name(&name, false).map_err(|_| invalid("invalid name in contact link"))?;
    Ok(Link {
        endpoint,
        legacy_peer,
        name,
    })
}

// ---- views ----

fn find<'a>(store: &'a ContactStore, id: &str) -> Option<&'a ContactRecord> {
    endpoint(id)
        .ok()
        .and_then(|id| store.find_identity(&id))
        .or_else(|| store.find(id.trim()))
}

fn lookup(store: &ContactStore, id: &str) -> WfResult<ContactRecord> {
    find(store, id)
        .cloned()
        .ok_or_else(|| missing("contact not found"))
}

pub(crate) fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

/// Label shown for a contact.
pub(crate) fn label(contact: &ContactRecord) -> String {
    if !contact.petname.is_empty() {
        contact.petname.clone()
    } else if !contact.claimed_name.is_empty() {
        contact.claimed_name.clone()
    } else {
        short(&contact.peer)
    }
}

fn safety(me: &str, peer: &str) -> Option<String> {
    if me.is_empty() || peer.is_empty() || me == peer {
        return None;
    }
    safety_number(me, peer).ok()
}

struct Viewer {
    me: String,
    now: u64,
    peers: BTreeMap<String, (&'static str, Option<u64>)>,
}

impl Viewer {
    fn new(ctx: &Ctx) -> Self {
        Self {
            me: ctx.me(),
            now: ctx.now(),
            peers: ctx
                .peers()
                .into_iter()
                .map(|view| (view.peer, (view.state, view.rtt_ms)))
                .collect(),
        }
    }

    fn view(&self, ctx: &Ctx, contact: &ContactRecord) -> WfResult<Value> {
        let identity = contact.identity().unwrap_or_default();
        let (blocked, auto_accept) = {
            let store = locked(&ctx.daemon.contacts);
            if identity.is_empty() {
                (contact.blocked, false)
            } else {
                (store.is_blocked(&identity), store.auto_accepts(&identity))
            }
        };
        let (presence, rtt) = self
            .peers
            .get(&identity)
            .copied()
            .unwrap_or(("offline", None));
        let services = ctx
            .daemon
            .contact_services(contact, self.now)
            .unwrap_or_default();
        let bound = !identity.is_empty();
        Ok(json!({
            "id": if bound { &identity } else { &contact.peer },
            "endpoint": identity,
            "peer": contact.peer,
            "label": label(contact),
            "petname": contact.petname,
            "claimed_name": contact.claimed_name,
            "note": contact.note,
            "authenticated": bound,
            "verified": bound && contact.verified && !blocked,
            "blocked": blocked,
            "auto_accept": auto_accept,
            "created_at_ms": contact.created_at_ms,
            "presence": presence,
            "online": presence == "online",
            "rtt_ms": rtt,
            "conversation_id": if bound {
                identity.clone()
            } else {
                crate::messaging::chat::unverified_conversation(&contact.peer)
            },
            "safety_number": safety(&self.me, &identity),
            "link": if bound {
                Some(build_link(&identity, &contact.claimed_name))
            } else {
                None
            },
            "services": to_value(&services)?,
        }))
    }
}

fn one(ctx: &Ctx, id: &str) -> WfResult<Value> {
    let contact = lookup(&locked(&ctx.daemon.contacts), id)?;
    Viewer::new(ctx).view(ctx, &contact)
}

fn local_name(ctx: &Ctx) -> String {
    ctx.config()
        .ok()
        .and_then(|config| config.node.display_name)
        .and_then(|name| validate_display_name(&name, false).ok())
        .unwrap_or_default()
}

// ---- feature ----

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    migrated: bool,
}

struct Contacts {
    doc: Mutex<Doc>,
    /// Last catalog exchange per peer, in monotonic milliseconds.
    exchanged: Mutex<BTreeMap<String, u64>>,
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let doc = ctx.load(STATE).unwrap_or_default();
    Ok(vec![Arc::new(Contacts {
        doc: Mutex::new(doc),
        exchanged: Mutex::default(),
    })])
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct AddArgs {
    link: String,
    endpoint: String,
    petname: String,
    claimed_name: String,
    note: Option<String>,
    confirm_rebind: bool,
    separate: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct UpdateArgs {
    id: String,
    petname: Option<String>,
    note: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct VerifyArgs {
    id: String,
    verified: Option<bool>,
    safety_number: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RebindArgs {
    id: String,
    endpoint: String,
    confirm: bool,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct MigrateArgs {
    endpoints: BTreeMap<String, String>,
}

fn checked<T>(result: WfResult<T>) -> WfResult<T> {
    result.map_err(|error| match error {
        crate::error::DaemonError::Operation(reason) => invalid(reason),
        other => other,
    })
}

/// An existing contact that the link's claimed name points at.
fn conflict(store: &ContactStore, link: &Link) -> Option<ContactRecord> {
    if link.legacy_peer.is_empty() || store.find_identity(&link.endpoint).is_some() {
        return None;
    }
    store.find(&link.legacy_peer).cloned()
}

fn digits(value: &str) -> String {
    value.chars().filter(|c| !c.is_whitespace()).collect()
}

impl Contacts {
    fn list(&self, ctx: &Ctx) -> WfResult<Reply> {
        let viewer = Viewer::new(ctx);
        let mut contacts = ctx.daemon.contacts_snapshot()?;
        contacts.sort_by_key(|contact| (label(contact).to_lowercase(), contact.peer.clone()));
        let views = contacts
            .iter()
            .map(|contact| viewer.view(ctx, contact))
            .collect::<WfResult<Vec<_>>>()?;
        Ok(json!({
            "contacts": views,
            "migrated": locked(&self.doc).migrated,
            "limit": MAX_WORKSPACE_CONTACTS,
        })
        .into())
    }

    fn own_link(ctx: &Ctx, args: &Value) -> WfResult<Reply> {
        let id = opt_arg(args, "id");
        if !id.is_empty() {
            let contact = lookup(&locked(&ctx.daemon.contacts), id)?;
            let identity = contact
                .identity()
                .ok_or_else(|| invalid("this contact has no endpoint identity"))?;
            return Ok(json!({
                "link": build_link(&identity, &contact.claimed_name),
                "endpoint": identity,
                "name": contact.claimed_name,
            })
            .into());
        }
        let me = ctx.me();
        if me.is_empty() {
            return Err(unavailable("this node has no identity key"));
        }
        let name = local_name(ctx);
        Ok(json!({ "link": build_link(&me, &name), "endpoint": me, "name": name }).into())
    }

    fn preview(ctx: &Ctx, args: &Value) -> WfResult<Reply> {
        let link = parse_link(arg(args, "link")?)?;
        let me = ctx.me();
        let (existing, clash, blocked) = {
            let store = locked(&ctx.daemon.contacts);
            (
                store.find_identity(&link.endpoint).cloned(),
                conflict(&store, &link),
                store.is_blocked(&link.endpoint),
            )
        };
        let viewer = Viewer::new(ctx);
        let view = |contact: Option<ContactRecord>| -> WfResult<Value> {
            contact.map_or(Ok(Value::Null), |contact| viewer.view(ctx, &contact))
        };
        Ok(json!({
            "endpoint": link.endpoint,
            "claimed_name": link.name,
            "legacy_peer": link.legacy_peer,
            "link": build_link(&link.endpoint, &link.name),
            "is_self": link.endpoint == me,
            "blocked": blocked,
            "safety_number": safety(&me, &link.endpoint),
            "existing": view(existing)?,
            "rebind_required": clash.is_some(),
            "conflict": view(clash)?,
        })
        .into())
    }

    fn add(&self, ctx: &Ctx, args: AddArgs) -> WfResult<Reply> {
        let mut link = if args.link.trim().is_empty() {
            if args.endpoint.trim().is_empty() {
                return Err(invalid("a contact link or endpoint is required"));
            }
            parse_link(&args.endpoint)?
        } else {
            let link = parse_link(&args.link)?;
            if !args.endpoint.trim().is_empty() {
                let named = parse_link(&args.endpoint)?;
                if named.endpoint != link.endpoint {
                    return Err(invalid("link and endpoint name different identities"));
                }
            }
            link
        };
        if link.endpoint == ctx.me() {
            return Err(invalid("that endpoint is this node"));
        }
        if link.name.is_empty() {
            link.name = checked(validate_display_name(&args.claimed_name, false))?;
        }
        let petname = checked(validate_display_name(&args.petname, false))?;
        let now = ctx.now();
        let (created, rebound) = ctx.update_contacts(|store| {
            if store.is_blocked(&link.endpoint) {
                return Err(denied("this identity is blocked"));
            }
            let mut created = false;
            let mut rebound = false;
            let key = if let Some(found) = store.find_identity(&link.endpoint).cloned() {
                let name = if petname.is_empty() {
                    &found.petname
                } else {
                    &petname
                };
                store.upsert(&found.peer, name, &link.name, now)?;
                found.peer
            } else if let Some(found) = conflict(store, &link).filter(|_| !args.separate) {
                if !args.confirm_rebind {
                    return Err(rebind_required());
                }
                store.bind_endpoint(&found.peer, &link.endpoint, true)?;
                let name = if petname.is_empty() {
                    &found.petname
                } else {
                    &petname
                };
                store.upsert(&found.peer, name, &link.name, now)?;
                rebound = true;
                found.peer
            } else {
                let name = if !petname.is_empty() {
                    petname.clone()
                } else if !link.name.is_empty() {
                    link.name.clone()
                } else if let Ok(name) = validate_display_name(&link.legacy_peer, true) {
                    name
                } else {
                    short(&link.endpoint)
                };
                store.upsert(&link.endpoint, &name, &link.name, now)?;
                created = true;
                link.endpoint.clone()
            };
            if let Some(note) = &args.note {
                checked(store.set_note(&key, note))?;
            }
            Ok((created, rebound))
        })?;
        if created || rebound {
            drop(self.exchange(ctx, &link.endpoint, true));
        }
        Ok(json!({
            "created": created,
            "rebound": rebound,
            "contact": one(ctx, &link.endpoint)?,
        })
        .into())
    }

    fn update(ctx: &Ctx, args: UpdateArgs) -> WfResult<Reply> {
        let now = ctx.now();
        let key = ctx.update_contacts(|store| {
            let found = lookup(store, &args.id)?;
            if let Some(petname) = &args.petname {
                let petname = checked(validate_display_name(petname, true))?;
                store.upsert(&found.peer, &petname, "", now)?;
            }
            if let Some(note) = &args.note {
                checked(store.set_note(&found.peer, note))?;
            }
            Ok(found.peer)
        })?;
        Ok(json!({ "contact": one(ctx, &key)? }).into())
    }

    fn rebind(&self, ctx: &Ctx, args: RebindArgs) -> WfResult<Reply> {
        let target = endpoint(&args.endpoint)?;
        if target == ctx.me() {
            return Err(invalid("that endpoint is this node"));
        }
        let previous = ctx.update_contacts(|store| {
            let found = lookup(store, &args.id)?;
            let previous = found.identity().unwrap_or_default();
            if previous == target {
                return Ok(previous);
            }
            if !args.confirm {
                return Err(rebind_required());
            }
            if store.is_blocked(&target) {
                return Err(denied("this identity is blocked"));
            }
            store.bind_endpoint(&found.peer, &target, true)?;
            Ok(previous)
        })?;
        let changed = previous != target;
        if changed {
            drop(self.exchange(ctx, &target, true));
        }
        Ok(json!({
            "changed": changed,
            "previous_endpoint": previous,
            "contact": one(ctx, &target)?,
        })
        .into())
    }

    fn verify(ctx: &Ctx, args: VerifyArgs) -> WfResult<Reply> {
        let verified = args.verified.unwrap_or(true);
        let me = ctx.me();
        let key = ctx.update_contacts(|store| {
            let found = lookup(store, &args.id)?;
            if verified {
                let identity = found
                    .identity()
                    .ok_or_else(|| invalid("this contact has no endpoint identity to verify"))?;
                if store.is_blocked(&identity) {
                    return Err(denied("this identity is blocked"));
                }
                let expected = safety(&me, &identity)
                    .ok_or_else(|| unavailable("no safety number is available"))?;
                if !args.safety_number.trim().is_empty()
                    && digits(&args.safety_number) != digits(&expected)
                {
                    return Err(denied("the safety number does not match"));
                }
            }
            store.set_verified(&found.peer, verified)?;
            Ok(found.peer)
        })?;
        Ok(json!({ "contact": one(ctx, &key)? }).into())
    }

    fn safety_get(ctx: &Ctx, args: &Value) -> WfResult<Reply> {
        let id = opt_arg(args, "id");
        let id = if id.is_empty() {
            arg(args, "endpoint")?
        } else {
            id
        };
        let found = find(&locked(&ctx.daemon.contacts), id).cloned();
        let (peer, verified) = match found {
            Some(found) => (
                found
                    .identity()
                    .ok_or_else(|| invalid("this contact has no endpoint identity"))?,
                found.verified,
            ),
            None => (endpoint(id)?, false),
        };
        let me = ctx.me();
        if me.is_empty() {
            return Err(unavailable("this node has no identity key"));
        }
        let number =
            safety(&me, &peer).ok_or_else(|| invalid("a safety number needs two identities"))?;
        Ok(json!({
            "scheme": SAFETY_SCHEME,
            "safety_number": number,
            "local_endpoint": me,
            "endpoint": peer,
            "verified": verified,
        })
        .into())
    }

    fn migrate(&self, ctx: &Ctx, args: MigrateArgs) -> WfResult<Reply> {
        if args.endpoints.len() > MAX_WORKSPACE_CONTACTS {
            return Err(invalid("too many cached endpoints"));
        }
        let me = ctx.me();
        let mut doc = locked(&self.doc);
        if doc.migrated {
            return Ok(json!({ "already_migrated": true, "migrated": [], "skipped": [] }).into());
        }
        if args.endpoints.is_empty() {
            return Ok(json!({ "already_migrated": false, "migrated": [], "skipped": [] }).into());
        }
        let (migrated, skipped) = ctx.update_contacts(|store| {
            let mut migrated = Vec::new();
            let mut skipped = Vec::new();
            for (peer, cached) in &args.endpoints {
                let outcome = match (endpoint(cached), store.find(peer.trim())) {
                    (Err(_), _) => Err("invalid_endpoint"),
                    (_, None) => Err("unknown_contact"),
                    (Ok(id), Some(_)) if id == me => Err("self"),
                    (Ok(id), Some(found)) => match found.identity() {
                        Some(current) if current == id => Err("unchanged"),
                        Some(_) => Err("conflict"),
                        None if store.find_identity(&id).is_some() => Err("duplicate"),
                        None => Ok((found.peer.clone(), id)),
                    },
                };
                match outcome {
                    Ok((key, id)) => {
                        store.bind_endpoint(&key, &id, false)?;
                        migrated.push(json!({ "peer": key, "endpoint": id }));
                    }
                    Err(reason) => skipped.push(json!({
                        "peer": peer.chars().take(128).collect::<String>(),
                        "reason": reason,
                    })),
                }
            }
            Ok((migrated, skipped))
        })?;
        let next = Doc { migrated: true };
        ctx.save(STATE, &next)?;
        *doc = next;
        Ok(json!({ "already_migrated": false, "migrated": migrated, "skipped": skipped }).into())
    }

    fn service_key(ctx: &Ctx, args: &Value) -> WfResult<String> {
        let id = opt_arg(args, "id");
        let id = if id.is_empty() {
            arg(args, "endpoint")?
        } else {
            id
        };
        let key = match find(&locked(&ctx.daemon.contacts), id) {
            Some(found) => DaemonState::contact_service_key(found),
            None => endpoint(id)?,
        };
        if key.is_empty() {
            return Err(invalid("this contact has no endpoint identity"));
        }
        Ok(key)
    }

    fn services(ctx: &Ctx, key: &str) -> WfResult<Value> {
        if ctx.is_blocked(key) {
            return Ok(json!([]));
        }
        to_value(&ctx.daemon.service_descriptors_for_peer(key, ctx.now())?)
    }

    /// Sends the local signed catalog, optionally asking for the peer's.
    fn exchange(&self, ctx: &Ctx, peer: &str, ask: bool) -> WfResult<()> {
        let peer = ctx.live_target(peer)?;
        if !ask {
            let now = ctx.mono();
            let mut seen = locked(&self.exchanged);
            seen.retain(|_, at| now.saturating_sub(*at) < CATALOG_COOLDOWN_MS);
            if seen.contains_key(&peer) {
                return Ok(());
            }
            seen.insert(peer.clone(), now);
        }
        let catalog = ctx
            .daemon
            .local_service_catalog(ctx.now())?
            .ok_or_else(|| unavailable("this node has no identity key"))?;
        let bytes = ServiceDirectory::encode_catalog(&catalog)?;
        ctx.send_once(&peer, "contacts", "catalog", json!({ "ask": ask }), &bytes)
    }
}

impl Feature for Contacts {
    fn name(&self) -> &'static str {
        "contacts"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let online = ctx.online_peers();
        let migrated = locked(&self.doc).migrated;
        let me = ctx.me();
        let store = locked(&ctx.daemon.contacts);
        let contacts = store.contacts();
        json!({
            "count": contacts.len(),
            "verified": contacts.iter().filter(|c| c.verified && c.identity().is_some()).count(),
            "unbound": contacts.iter().filter(|c| c.identity().is_none()).count(),
            "online": online.iter().filter(|id| store.find_identity(id).is_some()).count(),
            "migrated": migrated,
            "self_link": (!me.is_empty()).then(|| build_link(&me, &local_name(ctx))),
            "self_endpoint": me,
        })
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "list" => self.list(ctx),
            "get" => Ok(json!({ "contact": one(ctx, arg(&args, "id")?)? }).into()),
            "link.get" => Self::own_link(ctx, &args),
            "link.preview" => Self::preview(ctx, &args),
            "add" => self.add(ctx, parse(args)?),
            "update" => Self::update(ctx, parse(args)?),
            "rebind" => self.rebind(ctx, parse(args)?),
            "verify" => Self::verify(ctx, parse(args)?),
            "safety.get" => Self::safety_get(ctx, &args),
            "migrate" => self.migrate(ctx, parse(args)?),
            "remove" => {
                let id = arg(&args, "id")?;
                let removed = ctx.update_contacts(|store| {
                    let found = lookup(store, id)?;
                    Ok(store.remove(&found.peer))
                })?;
                Ok(json!({ "removed": removed }).into())
            }
            "block" | "unblock" => {
                let id = arg(&args, "id")?;
                let key = find(&locked(&ctx.daemon.contacts), id)
                    .map(|found| found.identity().unwrap_or_else(|| found.peer.clone()))
                    .unwrap_or_else(|| id.to_owned());
                ctx.invoke(&format!("policy.{op}"), json!({ "peer": key }), &[])?;
                let contact = one(ctx, &key).unwrap_or(Value::Null);
                Ok(json!({ "blocked": op == "block", "peer": key, "contact": contact }).into())
            }
            "services.get" => {
                let key = Self::service_key(ctx, &args)?;
                Ok(json!({ "endpoint": key, "services": Self::services(ctx, &key)? }).into())
            }
            "services.refresh" => {
                let key = Self::service_key(ctx, &args)?;
                let requested = key != ctx.me() && self.exchange(ctx, &key, true).is_ok();
                Ok(json!({
                    "endpoint": key,
                    "requested": requested,
                    "services": Self::services(ctx, &key)?,
                })
                .into())
            }
            _ => Err(unknown(op)),
        }
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        if message.op != "catalog" {
            return Err(unknown(&message.op));
        }
        if !ctx.is_contact(&message.from) {
            return Err(denied("catalogs are accepted from contacts only"));
        }
        if message.payload.len() > MAX_CATALOG_BYTES {
            return Err(invalid("service catalog is too large"));
        }
        locked(&ctx.daemon.service_directory).ingest_from_peer(&message.from, &message.payload)?;
        ctx.changed();
        if message.body.get("ask").and_then(Value::as_bool) == Some(true) {
            drop(self.exchange(ctx, &message.from, false));
        }
        Ok(())
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        ctx.changed();
        if ctx.is_contact(peer) {
            drop(self.exchange(ctx, peer, true));
        }
    }

    fn unlinked(&self, ctx: &Ctx, _peer: &str) {
        ctx.changed();
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(op, "update" | "remove" | "block" | "verify")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_round_trip_and_reject_conflicts() {
        let (a, b) = ("a1".repeat(16), "b2".repeat(16));
        let parsed = parse_link(&build_link(&a, "Mira & Co")).unwrap();
        assert_eq!(parsed.endpoint, a);
        assert_eq!(parsed.name, "Mira & Co");
        assert!(parsed.legacy_peer.is_empty());
        let old = parse_link(&format!("P2P://contact?peer=mira&name=Mira+K&endpoint={a}")).unwrap();
        assert_eq!(
            (old.legacy_peer.as_str(), old.name.as_str()),
            ("mira", "Mira K")
        );
        assert_eq!(parse_link(&a.to_uppercase()).unwrap().endpoint, a);
        for bad in [
            String::new(),
            "mira".into(),
            "https://contact?peer=x".into(),
            format!("p2p://share?peer={a}"),
            format!("p2p://contact?peer={a}&endpoint={b}"),
            format!("p2p://contact?endpoint={a}&endpoint={b}"),
            format!("p2p://contact?endpoint={a}&name=%zz"),
        ] {
            assert!(parse_link(&bad).is_err(), "{bad}");
        }
    }
}
