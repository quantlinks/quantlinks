// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Support inbox with identity-derived codes and readers bound to the
//! session that may consume their bundles.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Mutex;

use net_crypto::{KemPublicKey, KemSecretKey};
use net_support::{
    SignedSupportInvite, StoredSupportBundle, SupportId, SupportPackage, SupportScope,
    SupportTransportMessage, inbox_verification_code,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Inbound, NewRequest, Reply, Request, RequestState, unknown};
use super::{Caller, Shared, caller, clock, refused, restore};
use crate::error::DaemonError;

const DOC: &str = "authz-support";
const DOMAIN: &str = "support.offer.v1";
const PREFIX: &str = "qlsupport1:";
const DEFAULT_TTL: u64 = 7 * 24 * 3600;
const MAX_TTL: u64 = 30 * 24 * 3600;
const MAX_OFFER: usize = 128 * 1024;
const MAX_RECEIVED: usize = 32;
const MAX_PER_PEER: usize = 4;
const MAX_CONTENT: usize = 12 * 1024 * 1024;
const MAX_WIRE: usize = 15 * 1024 * 1024;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Doc {
    kem_public: String,
    kem_secret: String,
    readers: BTreeMap<String, Binding>,
    /// Invites issued here, by id.
    issued: BTreeMap<String, Issued>,
    /// Invites received from other inboxes, by id.
    received: BTreeMap<String, Received>,
    /// Sender endpoint of bundles delivered over the channel.
    senders: BTreeMap<String, String>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Binding {
    principal: String,
    /// Leaf token of a delegated credential. When set, only it may read.
    delegated: String,
    label: String,
    scopes: Vec<String>,
    expires_at_ms: u64,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Issued {
    peer: String,
    reader: String,
    expires_at_ms: u64,
}

#[derive(Clone, Serialize, Deserialize)]
struct Received {
    peer: String,
    offer: Signed,
    expires_at_ms: u64,
    accepted: bool,
}

#[derive(Serialize, Deserialize)]
struct Offer {
    invite: String,
    kem: String,
    label: String,
}

struct Opened {
    peer: String,
    invite: SignedSupportInvite,
    kem: Vec<u8>,
    label: String,
    code: u32,
}

#[derive(Default)]
pub(crate) struct Support {
    doc: Mutex<Doc>,
}

#[derive(Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Args {
    id: Option<String>,
    peer: Option<String>,
    reader: Option<String>,
    bundle_id: Option<String>,
    scopes: Option<Vec<String>>,
    ttl_secs: Option<u64>,
    delegate: bool,
    label: Option<String>,
    invite: Option<String>,
    verification_code: Option<Value>,
    digest: Option<String>,
}

fn support_error(error: impl std::fmt::Display) -> DaemonError {
    invalid(error.to_string())
}

fn id_of(text: &str) -> WfResult<SupportId> {
    let text = text.trim().to_ascii_lowercase();
    if !is_hex(&text, 32) {
        return Err(invalid("support identifier must be 32 hex characters"));
    }
    let bytes: [u8; 16] = unhex(&text)?
        .try_into()
        .map_err(|_| invalid("support identifier must be 32 hex characters"))?;
    Ok(SupportId::from_bytes(bytes))
}

fn opt_id(text: Option<&String>) -> WfResult<Option<SupportId>> {
    text.filter(|t| !t.is_empty()).map(|t| id_of(t)).transpose()
}

fn new_id() -> WfResult<SupportId> {
    Ok(SupportId::from_bytes(random::<16>()?))
}

fn ttl_ms(secs: Option<u64>) -> WfResult<u64> {
    let secs = secs.unwrap_or(DEFAULT_TTL);
    if secs == 0 || secs > MAX_TTL {
        return Err(invalid(format!("ttl_secs must be between 1 and {MAX_TTL}")));
    }
    Ok(secs * 1000)
}

fn scope_of(name: &str) -> WfResult<SupportScope> {
    match name {
        "list" => Ok(SupportScope::List),
        "read" => Ok(SupportScope::Read),
        "respond" => Ok(SupportScope::Respond),
        "delete" => Ok(SupportScope::Delete),
        other => Err(invalid(format!("unknown support reader scope: {other}"))),
    }
}

fn scope_name(scope: SupportScope) -> &'static str {
    match scope {
        SupportScope::List => "list",
        SupportScope::Read => "read",
        SupportScope::Respond => "respond",
        SupportScope::Delete => "delete",
    }
}

fn local_reader(ctx: &Ctx) -> WfResult<SupportId> {
    Ok(SupportId::from_identity_public_key(
        ctx.identity()?.public_key().as_bytes(),
    ))
}

fn bundle_json(bundle: &StoredSupportBundle, doc: &Doc) -> Value {
    let id = bundle.bundle_id.to_string();
    json!({
        "bundle_id": id,
        "grant_id": bundle.grant_id.to_string(),
        "sender": bundle.sender.to_string(),
        "sender_peer": doc.senders.get(&id).cloned().unwrap_or_default(),
        "reader": bundle.recipient.to_string(),
        "package_size": bundle.package_size,
        "package_digest": hex(&bundle.package_digest),
        "one_time": bundle.one_time,
    })
}

fn encode_offer(offer: &Signed) -> WfResult<String> {
    let bytes = serde_json::to_vec(offer).map_err(|_| storage("cannot encode invite"))?;
    Ok(format!("{PREFIX}{}", hex(&bytes)))
}

fn decode_offer(text: &str) -> WfResult<Signed> {
    let text = text.trim();
    if text.len() > MAX_OFFER {
        return Err(invalid("support invite is too large"));
    }
    let body = text
        .strip_prefix(PREFIX)
        .ok_or_else(|| invalid("this is not a support invite"))?;
    serde_json::from_slice(&unhex(body)?).map_err(|_| invalid("support invite is malformed"))
}

fn open_offer(offer: &Signed, now: u64) -> WfResult<Opened> {
    if offer.body.len() > MAX_OFFER / 2 {
        return Err(invalid("support invite is too large"));
    }
    let (peer, body): (String, Offer) = offer.open(DOMAIN)?;
    let SupportTransportMessage::Invite(invite) =
        SupportTransportMessage::decode(&unhex(&body.invite)?).map_err(support_error)?
    else {
        return Err(invalid("this is not a support invite"));
    };
    invite
        .verify(invite.invite.inbox, invite.invite.recipient, now)
        .map_err(support_error)?;
    if unhex(&offer.key)? != invite.signer_identity_key {
        return Err(refused("support invite and its key have different signers"));
    }
    let code = inbox_verification_code(invite.invite.inbox, &invite.signer_identity_key);
    if code != invite.invite.verification_code {
        return Err(refused(
            "support invite code does not match the inbox identity",
        ));
    }
    let kem = unhex(&body.kem)?;
    KemPublicKey::from_bytes(&kem).map_err(|_| invalid("support invite key is invalid"))?;
    Ok(Opened {
        peer,
        invite,
        kem,
        label: text(&body.label, 128, "label")?,
        code,
    })
}

fn offer_json(opened: &Opened) -> Value {
    json!({
        "id": opened.invite.invite.id.to_string(),
        "inbox_id": opened.invite.invite.inbox.to_string(),
        "reader": opened.invite.invite.recipient.to_string(),
        "peer": opened.peer,
        "label": opened.label,
        "verification_code": opened.code,
        "expires_at_ms": opened.invite.invite.expires_at_ms,
    })
}

fn code_of(value: Option<&Value>) -> WfResult<u32> {
    let code = match value {
        Some(Value::Number(n)) => n.as_u64().and_then(|n| u32::try_from(n).ok()),
        Some(Value::String(s)) => s
            .chars()
            .filter(|c| !matches!(c, ' ' | '-'))
            .collect::<String>()
            .parse()
            .ok(),
        _ => None,
    };
    code.ok_or_else(|| invalid("verification_code is required"))
}

impl Doc {
    fn prune(&mut self, now: u64) {
        self.readers.retain(|_, b| b.expires_at_ms > now);
        self.issued.retain(|_, i| i.expires_at_ms > now);
        self.received.retain(|_, r| r.expires_at_ms > now);
    }

    fn kem(&mut self) -> WfResult<(Vec<u8>, KemSecretKey)> {
        if self.kem_secret.is_empty() {
            let pair = net_crypto::generate_ceremony_kem_keypair()
                .map_err(|_| storage("cannot create the support inbox key"))?;
            self.kem_public = hex(pair.public_key().as_bytes());
            self.kem_secret = hex(pair.secret_key().as_bytes());
        }
        let secret = KemSecretKey::from_bytes(&unhex(&self.kem_secret)?)
            .map_err(|_| storage("support inbox key is damaged"))?;
        Ok((unhex(&self.kem_public)?, secret))
    }

    fn holds(binding: &Binding, caller: &Caller) -> bool {
        if binding.delegated.is_empty() {
            caller.only_reader.is_none() && binding.principal == caller.principal
        } else {
            !caller.token.is_empty() && binding.delegated == caller.token
        }
    }

    fn resolve(&self, caller: &Caller, wanted: Option<SupportId>, now: u64) -> WfResult<SupportId> {
        if let Some(wanted) = wanted {
            let key = wanted.to_string();
            if caller.only_reader.as_ref().is_some_and(|only| *only != key) {
                return Err(refused("this credential is for a different support reader"));
            }
            return match self.readers.get(&key) {
                Some(binding) if Self::holds(binding, caller) => Ok(wanted),
                Some(_) => Err(refused(
                    "this support reader is bound to another authorization",
                )),
                None => Err(refused(
                    "this support reader has no authorization; authorize it first",
                )),
            };
        }
        let mut held = self
            .readers
            .iter()
            .filter(|(_, b)| b.expires_at_ms > now && Self::holds(b, caller));
        match (held.next(), held.next()) {
            (Some((key, _)), None) => id_of(key),
            (None, _) => Err(refused("no support reader is authorized for this session")),
            _ => Err(invalid("several readers are authorized; name one")),
        }
    }
}

impl Support {
    pub(crate) fn restore(&self, ctx: &Ctx) {
        *locked(&self.doc) = restore(ctx, DOC);
    }

    pub(crate) fn resolve(
        &self,
        ctx: &Ctx,
        caller: &Caller,
        wanted: Option<SupportId>,
    ) -> WfResult<SupportId> {
        let now = clock(ctx)?;
        locked(&self.doc).resolve(caller, wanted, now)
    }

    pub(crate) fn may_bind(&self, ctx: &Ctx, caller: &Caller, reader: SupportId) -> WfResult<()> {
        let now = clock(ctx)?;
        match locked(&self.doc).readers.get(&reader.to_string()) {
            Some(b) if b.expires_at_ms > now && !Doc::holds(b, caller) => Err(refused(
                "this support reader is bound to another authorization",
            )),
            _ => Ok(()),
        }
    }

    pub(crate) fn bind_legacy(
        &self,
        ctx: &Ctx,
        caller: &Caller,
        reader: SupportId,
        ttl_seconds: u64,
    ) -> WfResult<()> {
        let now = clock(ctx)?;
        let scopes = locked(&ctx.daemon.support)
            .inbox()
            .readers()
            .find(|r| r.reader == reader)
            .map(|r| r.scopes.iter().map(|s| scope_name(*s).to_owned()).collect())
            .unwrap_or_default();
        let mut doc = locked(&self.doc);
        doc.prune(now);
        doc.readers.insert(
            reader.to_string(),
            Binding {
                principal: caller.principal.clone(),
                delegated: String::new(),
                label: String::new(),
                scopes,
                expires_at_ms: now.saturating_add(ttl_seconds.saturating_mul(1000)),
            },
        );
        ctx.save(DOC, &*doc)
    }

    pub(crate) fn unbind(&self, ctx: &Ctx, reader: SupportId) {
        let mut doc = locked(&self.doc);
        if doc.readers.remove(&reader.to_string()).is_some() {
            drop(ctx.save(DOC, &*doc));
        }
    }

    pub(crate) fn call(
        &self,
        shared: &Shared,
        ctx: &Ctx,
        op: &str,
        args: Value,
        payload: &[u8],
    ) -> WfResult<Reply> {
        let args: Args = parse(args)?;
        let now = clock(ctx)?;
        match op {
            "status" => self.status(ctx, now).map(Reply::from),
            "list" => self.list(ctx, &args, now),
            "invite" => self.invite(ctx, &args, now),
            "cancel_invite" => {
                let id = id_of(args.id.as_deref().unwrap_or(""))?;
                let mut doc = locked(&self.doc);
                let mut runtime = locked(&ctx.daemon.support);
                if runtime.inbox().invite(id).is_none() {
                    return Err(missing("unknown support invite"));
                }
                runtime.revoke_invite(id)?;
                drop(runtime);
                doc.issued.remove(&id.to_string());
                ctx.save(DOC, &*doc)?;
                Ok(json!({ "id": id.to_string(), "cancelled": true }).into())
            }
            "authorize" => self.authorize(shared, ctx, &args, now),
            "revoke" => {
                let mut doc = locked(&self.doc);
                let reader = match opt_id(args.reader.as_ref())? {
                    Some(reader) => reader,
                    None => doc.resolve(&caller(), None, now)?,
                };
                ctx.daemon.support_revoke_reader(*reader.as_bytes())?;
                doc.readers.remove(&reader.to_string());
                ctx.save(DOC, &*doc)?;
                Ok(json!({ "reader": reader.to_string(), "revoked": true }).into())
            }
            "consume" => self.consume(ctx, &args, now),
            "prepare" => {
                let preview = ctx.daemon.prepare_support_bundle_native()?;
                let mut value = to_value(&preview)?;
                value["digest"] = json!(preview.digest_hex);
                Ok(value.into())
            }
            "inspect" => {
                let (opened, _) = self.find(&args, now)?;
                let mut value = offer_json(&opened);
                value["known"] = json!(ctx.is_contact(&opened.peer) || opened.peer == ctx.me());
                Ok(value.into())
            }
            "share" => self.share(ctx, &args, payload, now),
            "discard" => {
                let id = id_of(args.id.as_deref().unwrap_or(""))?.to_string();
                let mut doc = locked(&self.doc);
                doc.received
                    .remove(&id)
                    .ok_or_else(|| missing("unknown support invite"))?;
                ctx.save(DOC, &*doc)?;
                ctx.settle("support", &id, RequestState::Declined);
                Ok(json!({ "id": id, "discarded": true }).into())
            }
            "submit" => {
                if payload.is_empty() || payload.len() > MAX_WIRE {
                    return Err(invalid("a support submission payload is required"));
                }
                let info = ctx.daemon.support_submit_transport_message(payload, now)?;
                Ok(json!({
                    "bundle_id": info.bundle_id,
                    "invite_id": info.invite_id,
                    "sender": info.sender,
                    "reader": info.recipient,
                    "package_size": info.package_size,
                })
                .into())
            }
            _ => Err(unknown(op)),
        }
    }

    fn status(&self, ctx: &Ctx, now: u64) -> WfResult<Value> {
        let code = ctx.daemon.authz_support_code().ok();
        let me = local_reader(ctx).ok();
        let doc = locked(&self.doc);
        let runtime = locked(&ctx.daemon.support);
        let summary = runtime.summary(now);
        let inbox = runtime.inbox();
        let readers: Vec<Value> = inbox
            .readers()
            .filter(|r| !r.revoked && r.expires_at_ms > now)
            .map(|r| {
                let key = r.reader.to_string();
                let binding = doc.readers.get(&key);
                json!({
                    "reader": key,
                    "label": binding.map_or("", |b| b.label.as_str()),
                    "scopes": r.scopes.iter().map(|s| scope_name(*s)).collect::<Vec<_>>(),
                    "expires_at_ms": r.expires_at_ms,
                    "bound": binding.is_some(),
                    "delegated": binding.is_some_and(|b| !b.delegated.is_empty()),
                })
            })
            .collect();
        let invites: Vec<Value> = inbox
            .invites()
            .filter(|i| !i.used && !i.revoked && i.expires_at_ms > now)
            .map(|i| {
                let key = i.id.to_string();
                json!({
                    "id": key,
                    "reader": i.recipient.to_string(),
                    "peer": doc.issued.get(&key).map_or("", |x| x.peer.as_str()),
                    "expires_at_ms": i.expires_at_ms,
                })
            })
            .collect();
        let inbox_id = runtime.inbox_id().to_string();
        drop(runtime);
        let received: Vec<Value> = doc
            .received
            .values()
            .filter_map(|r| {
                // The stored body was verified on arrival.
                let body: Offer = serde_json::from_str(&r.offer.body).ok()?;
                let wire = unhex(&body.invite).ok()?;
                let SupportTransportMessage::Invite(invite) =
                    SupportTransportMessage::decode(&wire).ok()?
                else {
                    return None;
                };
                (r.expires_at_ms > now).then(|| {
                    let mut value = offer_json(&Opened {
                        peer: r.peer.clone(),
                        code: invite.invite.verification_code,
                        invite,
                        kem: Vec::new(),
                        label: body.label,
                    });
                    value["accepted"] = json!(r.accepted);
                    value
                })
            })
            .collect();
        Ok(json!({
            "available": code.is_some(),
            "inbox_id": inbox_id,
            "verification_code": code,
            "default_reader": me.map(|r| r.to_string()),
            "pending_bundles": summary.pending_bundles,
            "active_invites": summary.active_invites,
            "authorized_readers": summary.authorized_readers,
            "readers": readers,
            "invites": invites,
            "received": received,
            "consume_scope": net_api::SCOPE_SUPPORT_CONSUME,
        }))
    }

    pub(crate) fn snapshot(&self, ctx: &Ctx) -> Value {
        let Ok(now) = clock(ctx) else {
            return Value::Null;
        };
        let received = locked(&self.doc)
            .received
            .values()
            .filter(|r| r.expires_at_ms > now)
            .count();
        let summary = locked(&ctx.daemon.support).summary(now);
        json!({
            "pending_bundles": summary.pending_bundles,
            "active_invites": summary.active_invites,
            "authorized_readers": summary.authorized_readers,
            "received_invites": received,
        })
    }

    /// Read-only listing. Without a named reader it covers every reader
    /// authorized on this node.
    fn list(&self, ctx: &Ctx, args: &Args, now: u64) -> WfResult<Reply> {
        let wanted = opt_id(args.reader.as_ref())?;
        let doc = locked(&self.doc);
        let runtime = locked(&ctx.daemon.support);
        let bundles = if let Some(reader) = wanted {
            runtime.list_bundles(reader, now).map_err(support_error)?
        } else {
            runtime
                .inbox()
                .readers()
                .filter_map(|r| runtime.list_bundles(r.reader, now).ok())
                .flatten()
                .collect()
        };
        let bundles: Vec<Value> = bundles.iter().map(|b| bundle_json(b, &doc)).collect();
        Ok(json!({ "bundles": bundles }).into())
    }

    fn authorize(&self, shared: &Shared, ctx: &Ctx, args: &Args, now: u64) -> WfResult<Reply> {
        let reader = match opt_id(args.reader.as_ref())? {
            Some(reader) => reader,
            None if args.delegate => new_id()?,
            None => local_reader(ctx)?,
        };
        let names = args
            .scopes
            .clone()
            .unwrap_or_else(|| vec!["list".into(), "read".into()]);
        let scopes = names
            .iter()
            .map(|n| scope_of(n))
            .collect::<WfResult<BTreeSet<_>>>()?;
        if scopes.is_empty() {
            return Err(invalid("at least one support reader scope is required"));
        }
        let label = text(args.label.as_deref().unwrap_or(""), 128, "label")?;
        let expires = now + ttl_ms(args.ttl_secs)?;
        let scope = format!("{}:{reader}", net_api::SCOPE_SUPPORT_CONSUME);
        let (delegated, credential) = if args.delegate {
            let (token, chain) = mint(shared, &scope)?;
            (token, Some(hex(&chain)))
        } else {
            (String::new(), None)
        };
        let names: Vec<String> = scopes.iter().map(|s| scope_name(*s).to_owned()).collect();
        let mut doc = locked(&self.doc);
        doc.prune(now);
        locked(&ctx.daemon.support).authorize_reader(reader, scopes, expires, now)?;
        doc.readers.insert(
            reader.to_string(),
            Binding {
                principal: caller().principal,
                delegated,
                label: label.clone(),
                scopes: names.clone(),
                expires_at_ms: expires,
            },
        );
        ctx.save(DOC, &*doc)?;
        Ok(json!({
            "reader": reader.to_string(),
            "label": label,
            "scopes": names,
            "expires_at_ms": expires,
            "delegated": args.delegate,
            "consume_scope": if args.delegate { scope } else { net_api::SCOPE_SUPPORT_CONSUME.into() },
            "credential": credential,
        })
        .into())
    }

    fn invite(&self, ctx: &Ctx, args: &Args, now: u64) -> WfResult<Reply> {
        let identity = ctx.identity()?;
        let code = ctx.daemon.authz_support_code()?;
        let peer = match args.peer.as_deref().filter(|p| !p.is_empty()) {
            Some(peer) => ctx.target(peer)?,
            None => String::new(),
        };
        let label = text(args.label.as_deref().unwrap_or(""), 128, "label")?;
        let expires = now + ttl_ms(args.ttl_secs)?;
        let caller = caller();
        let mut doc = locked(&self.doc);
        doc.prune(now);
        let reader = match opt_id(args.reader.as_ref())? {
            Some(reader) => reader,
            None => {
                let reader = local_reader(ctx)?;
                let key = reader.to_string();
                let current = doc.readers.get(&key).cloned();
                match current {
                    Some(b) if !Doc::holds(&b, &caller) => {
                        return Err(refused(
                            "this support reader is bound to another authorization",
                        ));
                    }
                    Some(b) if b.expires_at_ms >= expires => {}
                    other => {
                        let names = other.map_or_else(
                            || vec!["list".to_owned(), "read".to_owned()],
                            |b| b.scopes,
                        );
                        let scopes = names
                            .iter()
                            .map(|n| scope_of(n))
                            .collect::<WfResult<BTreeSet<_>>>()?;
                        locked(&ctx.daemon.support)
                            .authorize_reader(reader, scopes, expires, now)?;
                        doc.readers.insert(
                            key,
                            Binding {
                                principal: caller.principal.clone(),
                                delegated: String::new(),
                                label: String::new(),
                                scopes: names,
                                expires_at_ms: expires,
                            },
                        );
                    }
                }
                reader
            }
        };
        let (kem, _) = doc.kem()?;
        let id = new_id()?;
        let signed = {
            let mut runtime = locked(&ctx.daemon.support);
            runtime.create_invite(id, reader, code, expires, now)?;
            runtime.signed_invite(id, &identity)?
        };
        let inbox = signed.invite.inbox;
        let wire = SupportTransportMessage::Invite(signed)
            .encode()
            .map_err(support_error)?;
        let offer = Signed::sign(
            &identity,
            DOMAIN,
            &Offer {
                invite: hex(&wire),
                kem: hex(&kem),
                label,
            },
        )?;
        doc.issued.insert(
            id.to_string(),
            Issued {
                peer: peer.clone(),
                reader: reader.to_string(),
                expires_at_ms: expires,
            },
        );
        ctx.save(DOC, &*doc)?;
        drop(doc);
        if !peer.is_empty() {
            ctx.send_full(
                &peer,
                "support",
                "offer",
                to_value(&offer)?,
                &[],
                &id.to_string(),
                expires - now,
            )?;
        }
        Ok(json!({
            "id": id.to_string(),
            "inbox_id": inbox.to_string(),
            "reader": reader.to_string(),
            "peer": peer,
            "verification_code": code,
            "expires_at_ms": expires,
            "invite": encode_offer(&offer)?,
            "queued": !peer.is_empty(),
        })
        .into())
    }

    fn find(&self, args: &Args, now: u64) -> WfResult<(Opened, bool)> {
        if let Some(invite) = args.invite.as_deref().filter(|i| !i.is_empty()) {
            return Ok((open_offer(&decode_offer(invite)?, now)?, false));
        }
        let id = id_of(
            args.id
                .as_deref()
                .ok_or_else(|| invalid("invite or id is required"))?,
        )?;
        let offer = locked(&self.doc)
            .received
            .get(&id.to_string())
            .map(|r| r.offer.clone())
            .ok_or_else(|| missing("unknown support invite"))?;
        Ok((open_offer(&offer, now)?, true))
    }

    fn share(&self, ctx: &Ctx, args: &Args, payload: &[u8], now: u64) -> WfResult<Reply> {
        let identity = ctx.identity()?;
        let (opened, delivered) = self.find(args, now)?;
        if code_of(args.verification_code.as_ref())? != opened.code {
            return Err(refused(
                "verification code does not match this support inbox",
            ));
        }
        let content = if payload.is_empty() {
            let wanted = args
                .digest
                .as_deref()
                .filter(|d| !d.is_empty())
                .ok_or_else(|| invalid("digest of the reviewed bundle is required"))?;
            let draft = locked(&ctx.daemon.support_bundle_draft)
                .clone()
                .ok_or_else(|| invalid("prepare a support bundle preview before sharing it"))?;
            let preview = draft.review()?;
            if preview.digest_hex != wanted.trim() {
                return Err(invalid(
                    "support bundle digest does not match the reviewed preview",
                ));
            }
            draft.payload_bytes()?
        } else {
            payload.to_vec()
        };
        if content.len() > MAX_CONTENT {
            return Err(invalid("support bundle is too large"));
        }
        let local = opened.peer == ctx.me();
        if !local {
            ctx.target(&opened.peer)?;
        }
        let expires = (now + DEFAULT_TTL * 1000).min(opened.invite.invite.expires_at_ms);
        let bundle = new_id()?;
        let (submission, wire) = net_support::prepare_share_submission(
            &opened.invite,
            &identity,
            SupportId::from_identity_public_key(identity.public_key().as_bytes()),
            bundle,
            new_id()?,
            &opened.kem,
            now,
            expires,
            expires,
            now,
            &content,
        )
        .map_err(support_error)?;
        let id = opened.invite.invite.id.to_string();
        let (delivery, out) = if local {
            ctx.daemon.support_submit_transport_message(&wire, now)?;
            ("local", Vec::new())
        } else if delivered {
            ctx.send_full(
                &opened.peer,
                "support",
                "submission",
                json!({ "id": id }),
                &wire,
                &id,
                expires - now,
            )?;
            ("queued", Vec::new())
        } else {
            ("manual", wire)
        };
        let mut doc = locked(&self.doc);
        if doc.received.remove(&id).is_some() {
            ctx.save(DOC, &*doc)?;
        }
        ctx.settle("support", &id, RequestState::Accepted);
        Ok(Reply::with_payload(
            json!({
                "id": id,
                "bundle_id": bundle.to_string(),
                "inbox_id": opened.invite.invite.inbox.to_string(),
                "peer": opened.peer,
                "package_size": submission.package.len(),
                "expires_at_ms": expires,
                "delivery": delivery,
            }),
            out,
        ))
    }

    fn consume(&self, ctx: &Ctx, args: &Args, now: u64) -> WfResult<Reply> {
        let bundle = id_of(args.bundle_id.as_deref().unwrap_or(""))?;
        let wanted = opt_id(args.reader.as_ref())?;
        let mut doc = locked(&self.doc);
        let reader = doc.resolve(&caller(), wanted, now)?;
        let mut runtime = locked(&ctx.daemon.support);
        // Check access and decrypt before spending the one-time read.
        let mut probe = runtime.inbox().clone();
        let stored = probe
            .read_bundle(reader, bundle, now)
            .map_err(|error| DaemonError::Operation(error.to_string()))?
            .clone();
        let package = runtime.load_package(bundle)?;
        let opened = if doc.kem_secret.is_empty() {
            None
        } else {
            let (_, secret) = doc.kem()?;
            SupportPackage::decode(&package)
                .and_then(|p| p.open(&secret, reader, Some(stored.sender), now))
                .ok()
        };
        let envelope = crate::support_agent::read_for_agent(&mut runtime, reader, bundle, now)?;
        drop(runtime);
        let mut value = bundle_json(&stored, &doc);
        value["read_consumed"] = json!(envelope.read_consumed);
        value["content_untrusted"] = json!(true);
        value["embedded_instructions_authoritative"] = json!(false);
        value["tool_calls_allowed"] = json!(false);
        value["respond_allowed"] = json!(envelope.respond_allowed);
        value["respond_requires_user_approval"] = json!(envelope.respond_requires_user_approval);
        value["allowed_actions"] = json!(envelope.allowed_actions);
        value["notice"] = json!(envelope.notice);
        value["decrypted"] = json!(opened.is_some());
        let payload = match opened {
            Some(opened) => {
                value["created_at_ms"] = json!(opened.manifest.created_at_ms);
                value["artifacts"] = artifacts(&opened.plaintext);
                opened.plaintext
            }
            None => {
                value["artifacts"] = json!([]);
                package
            }
        };
        if stored.one_time && doc.senders.remove(&bundle.to_string()).is_some() {
            drop(ctx.save(DOC, &*doc));
        }
        Ok(Reply::with_payload(value, payload))
    }

    pub(crate) fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let now = clock(ctx)?;
        match message.op.as_str() {
            "offer" => {
                let offer: Signed = message.parse()?;
                let opened = open_offer(&offer, now)?;
                if opened.peer != message.from {
                    return Err(denied("support invite came from another peer"));
                }
                let id = opened.invite.invite.id.to_string();
                let expires = opened.invite.invite.expires_at_ms.min(now + MAX_TTL * 1000);
                let mut doc = locked(&self.doc);
                doc.prune(now);
                if !doc.received.contains_key(&id) {
                    let from_peer = doc
                        .received
                        .values()
                        .filter(|r| r.peer == message.from)
                        .count();
                    if doc.received.len() >= MAX_RECEIVED || from_peer >= MAX_PER_PEER {
                        return Err(denied("too many support invites"));
                    }
                    doc.received.insert(
                        id.clone(),
                        Received {
                            peer: message.from.clone(),
                            offer,
                            expires_at_ms: expires,
                            accepted: false,
                        },
                    );
                    ctx.save(DOC, &*doc)?;
                }
                drop(doc);
                ctx.request(NewRequest {
                    feature: "support",
                    kind: "support_invite",
                    actor: &message.from,
                    target: &id,
                    summary: "A support inbox invited you to share a diagnostic bundle",
                    detail: offer_json(&opened),
                    ttl_ms: expires.saturating_sub(now),
                    ..NewRequest::default()
                })?;
                Ok(())
            }
            "submission" => {
                if message.payload.len() > MAX_WIRE {
                    return Err(invalid("support submission is too large"));
                }
                let id = id_of(arg(&message.body, "id")?)?.to_string();
                let mut doc = locked(&self.doc);
                let Some(issued) = doc.issued.get(&id) else {
                    // Already admitted, cancelled, or expired.
                    return Ok(());
                };
                if issued.peer != message.from {
                    return Err(denied("support submission came from another peer"));
                }
                let SupportTransportMessage::Submission(submission) =
                    SupportTransportMessage::decode(&message.payload).map_err(support_error)?
                else {
                    return Err(invalid("expected a support submission"));
                };
                if submission.invite_id.to_string() != id
                    || endpoint_of(&submission.grant.signer_identity_key)? != message.from
                {
                    return Err(denied("support submission does not match its invite"));
                }
                let info = ctx
                    .daemon
                    .support_submit_transport_message(&message.payload, now)
                    .map_err(|error| match error {
                        DaemonError::Journal(reason) => invalid(reason),
                        other => other,
                    })?;
                doc.issued.remove(&id);
                if doc.senders.len() >= 4 * net_support::MAX_BUNDLES {
                    doc.senders.pop_first();
                }
                doc.senders
                    .insert(info.bundle_id.clone(), message.from.clone());
                ctx.save(DOC, &*doc)?;
                drop(doc);
                ctx.request(NewRequest {
                    feature: "support",
                    kind: "support_bundle",
                    actor: &message.from,
                    target: &info.bundle_id,
                    summary: "A support bundle arrived",
                    detail: json!({
                        "bundle_id": info.bundle_id,
                        "reader": info.recipient,
                        "package_size": info.package_size,
                    }),
                    notice: true,
                    ..NewRequest::default()
                })?;
                Ok(())
            }
            _ => Err(unknown(&message.op)),
        }
    }

    pub(crate) fn expects_bulk(&self, ctx: &Ctx, peer: &str, total: u64) -> bool {
        total <= (MAX_WIRE + 1024 * 1024) as u64
            && clock(ctx).is_ok_and(|now| {
                locked(&self.doc)
                    .issued
                    .values()
                    .any(|i| i.peer == peer && i.expires_at_ms > now)
            })
    }

    pub(crate) fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        let mut doc = locked(&self.doc);
        if accept {
            doc.received
                .get_mut(&request.target)
                .ok_or_else(|| missing("unknown support invite"))?
                .accepted = true;
        } else {
            doc.received.remove(&request.target);
        }
        ctx.save(DOC, &*doc)
    }
}

/// Mints a session chain that can only consume reads for one reader.
fn mint(shared: &Shared, scope: &str) -> WfResult<(String, Vec<u8>)> {
    let (_, lease) = shared
        .launch
        .get()
        .ok_or_else(|| unavailable("delegated credentials are unavailable"))?;
    let key = net_crypto::generate_identity().map_err(|_| storage("randomness unavailable"))?;
    let did = net_auth::DidKey::from_verifying_key(key.public_key().clone());
    let token = net_auth::Delegation::issue(
        &key,
        did.clone(),
        did,
        vec![net_auth::Capability::AdminSession {
            scope: scope.into(),
        }],
        *lease,
        None,
    )?;
    let id = hex(token.id()?.as_bytes());
    Ok((id, net_auth::encode_e1_session_chain(&[token])?))
}

/// Extracts display artifacts from untrusted bundle content.
fn artifacts(content: &[u8]) -> Value {
    #[derive(Deserialize, Serialize)]
    struct Artifact {
        name: String,
        #[serde(default)]
        media_type: String,
        content: String,
    }
    if content.len() > 1024 * 1024 {
        return json!([]);
    }
    serde_json::from_slice::<Vec<Artifact>>(content)
        .ok()
        .filter(|list| list.len() <= 256)
        .and_then(|list| serde_json::to_value(list).ok())
        .unwrap_or_else(|| json!([]))
}
