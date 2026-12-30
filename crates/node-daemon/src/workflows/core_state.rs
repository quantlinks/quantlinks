// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable requests, outbox, and observed peer state.

use std::collections::{BTreeMap, VecDeque};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Ctx, Feature, MAX_BLOB_BYTES, Reply, unknown, util::*};

const MAX_REQUESTS: usize = 512;
const MAX_PENDING_PER_PEER: usize = 16;
pub(crate) const MAX_OUTBOX: usize = 1024;
const MAX_OUTBOX_PER_PEER: usize = 128;
const MAX_OUTBOX_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const MAX_SEEN: usize = 4096;
const MAX_HEADER: usize = 2 * 1024 * 1024;
pub(crate) const OUTBOX_AREA: &str = "outbox";
pub(crate) const DEFAULT_TTL_MS: u64 = 7 * 24 * 3600 * 1000;
const MAX_DATAGRAMS: usize = 2048;
pub(crate) const MAX_DATAGRAM: usize = 1200;
const UNSUPPORTED_AFTER_MS: u64 = 12_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum RequestState {
    Pending,
    Accepted,
    Declined,
    Expired,
    Cancelled,
    /// Informational notice that needs no decision.
    Notice,
}

/// A persisted incoming request or notice.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Request {
    pub(crate) id: String,
    pub(crate) feature: String,
    pub(crate) kind: String,
    pub(crate) actor: String,
    pub(crate) recipient: String,
    /// Feature-specific identifier this request refers to.
    pub(crate) target: String,
    pub(crate) summary: String,
    pub(crate) detail: Value,
    pub(crate) state: RequestState,
    pub(crate) created_ms: u64,
    pub(crate) expires_ms: u64,
    pub(crate) key: String,
    pub(crate) read: bool,
    pub(crate) dismissed: bool,
}

/// Description of a new request.
pub(crate) struct NewRequest<'a> {
    pub(crate) feature: &'a str,
    pub(crate) kind: &'a str,
    pub(crate) actor: &'a str,
    pub(crate) target: &'a str,
    pub(crate) summary: &'a str,
    pub(crate) detail: Value,
    pub(crate) ttl_ms: u64,
    /// Distinguishes repeated requests for the same target.
    pub(crate) key: &'a str,
    pub(crate) notice: bool,
}

impl Default for NewRequest<'_> {
    fn default() -> Self {
        Self {
            feature: "",
            kind: "",
            actor: "",
            target: "",
            summary: "",
            detail: Value::Null,
            ttl_ms: DEFAULT_TTL_MS,
            key: "",
            notice: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Outgoing {
    pub(crate) id: String,
    pub(crate) peer: String,
    pub(crate) tag: String,
    pub(crate) len: u64,
    pub(crate) expires_ms: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Document {
    #[serde(default)]
    pub(crate) requests: Vec<Request>,
    #[serde(default)]
    pub(crate) outbox: Vec<Outgoing>,
    #[serde(default)]
    pub(crate) seen: VecDeque<String>,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Header {
    pub(crate) v: u32,
    pub(crate) nonce: String,
    pub(crate) feature: String,
    pub(crate) op: String,
    pub(crate) body: Value,
}

pub(crate) fn encode(header: &Header, payload: &[u8]) -> WfResult<Vec<u8>> {
    let head = serde_json::to_vec(header).map_err(|_| storage("cannot encode message"))?;
    if head.len() > MAX_HEADER || payload.len() > MAX_BLOB_BYTES {
        return Err(invalid("message exceeds its size limit"));
    }
    let mut out = Vec::with_capacity(4 + head.len() + payload.len());
    out.extend_from_slice(&u32::try_from(head.len()).unwrap_or(0).to_be_bytes());
    out.extend_from_slice(&head);
    out.extend_from_slice(payload);
    Ok(out)
}

pub(crate) fn decode(bytes: &[u8]) -> WfResult<(Header, &[u8])> {
    let prefix: [u8; 4] = bytes
        .get(..4)
        .and_then(|raw| raw.try_into().ok())
        .ok_or_else(|| invalid("short message"))?;
    let len = usize::try_from(u32::from_be_bytes(prefix)).unwrap_or(usize::MAX);
    if len > MAX_HEADER {
        return Err(invalid("message header too large"));
    }
    let head = bytes
        .get(4..4 + len)
        .ok_or_else(|| invalid("short message"))?;
    let header: Header = serde_json::from_slice(head).map_err(|_| invalid("bad header"))?;
    if header.v != super::PROTOCOL_VERSION || header.feature.len() > 32 || header.op.len() > 64 {
        return Err(invalid("unsupported message"));
    }
    Ok((header, &bytes[4 + len..]))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Support {
    Ready,
    Unsupported,
    Offline,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Link {
    pub(crate) generation: u64,
    pub(crate) since: u64,
    pub(crate) heard: Option<u64>,
    pub(crate) rtt_ms: Option<u64>,
    pub(crate) hello: bool,
    pub(crate) hello_acked: bool,
    pub(crate) hello_transfer: Option<[u8; 16]>,
    pub(crate) hello_sent: u64,
    pub(crate) window: u64,
    pub(crate) count: u32,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct PeerView {
    pub(crate) peer: String,
    /// `online`, `connecting`, or `unsupported`.
    pub(crate) state: &'static str,
    pub(crate) rtt_ms: Option<u64>,
}

#[derive(Default)]
pub(crate) struct Core {
    pub(crate) doc: Document,
    pub(crate) links: BTreeMap<String, Link>,
    pub(crate) once: Vec<(String, Vec<u8>)>,
    pub(crate) datagrams: Vec<(String, Vec<u8>)>,
    pub(crate) resync: bool,
}

/// Silence after which a peer counts as gone.
pub(crate) const SILENCE_MS: u64 = 25_000;

impl Link {
    pub(crate) fn support(&self, mono: u64) -> Support {
        match self.heard {
            Some(heard) if self.hello && mono.saturating_sub(heard) < SILENCE_MS => Support::Ready,
            None if mono.saturating_sub(self.since) >= UNSUPPORTED_AFTER_MS => Support::Unsupported,
            _ => Support::Offline,
        }
    }
}

impl Ctx {
    pub(crate) fn restore(&self) -> WfResult<()> {
        let doc: Document = self.load("core")?;
        locked(&self.core).doc = doc;
        Ok(())
    }

    pub(crate) fn persist(&self, core: &Core) -> WfResult<()> {
        self.save("core", &core.doc)
    }

    // ---- peers ----

    pub(crate) fn peer_support(&self, peer: &str) -> Support {
        let mono = self.mono();
        locked(&self.core)
            .links
            .get(peer)
            .map_or(Support::Offline, |link| link.support(mono))
    }

    pub(crate) fn online(&self, peer: &str) -> bool {
        self.peer_support(peer) == Support::Ready
    }

    pub(crate) fn online_peers(&self) -> Vec<String> {
        let mono = self.mono();
        locked(&self.core)
            .links
            .iter()
            .filter(|(_, link)| link.support(mono) == Support::Ready)
            .map(|(peer, _)| peer.clone())
            .collect()
    }

    pub(crate) fn peers(&self) -> Vec<PeerView> {
        let mono = self.mono();
        let views: Vec<PeerView> = locked(&self.core)
            .links
            .iter()
            .map(|(peer, link)| PeerView {
                peer: peer.clone(),
                state: match link.support(mono) {
                    Support::Ready => "online",
                    Support::Unsupported => "unsupported",
                    Support::Offline => "connecting",
                },
                rtt_ms: link.rtt_ms,
            })
            .collect();
        views
            .into_iter()
            .filter(|view| !self.is_blocked(&view.peer))
            .collect()
    }

    // ---- sending ----

    fn frame(feature: &str, op: &str, body: Value, payload: &[u8]) -> WfResult<Vec<u8>> {
        encode(
            &Header {
                v: super::PROTOCOL_VERSION,
                nonce: random_id()?,
                feature: feature.into(),
                op: op.into(),
                body,
            },
            payload,
        )
    }

    /// Queues a durable message delivered whenever the peer is next online.
    pub(crate) fn send(&self, peer: &str, feature: &str, op: &str, body: Value) -> WfResult<()> {
        self.send_full(peer, feature, op, body, &[], "", DEFAULT_TTL_MS)
            .map(drop)
    }

    /// Queues a durable message with a payload. `tag` allows cancellation.
    #[allow(clippy::too_many_arguments, reason = "one internal send primitive")]
    pub(crate) fn send_full(
        &self,
        peer: &str,
        feature: &str,
        op: &str,
        body: Value,
        payload: &[u8],
        tag: &str,
        ttl_ms: u64,
    ) -> WfResult<String> {
        let peer = self.target(peer)?;
        let bytes = Self::frame(feature, op, body, payload)?;
        let id = digest_hex(&bytes)?;
        let len = bytes.len() as u64;
        let expires_ms = self.now().saturating_add(ttl_ms);
        let mut core = locked(&self.core);
        let queued: u64 = core.doc.outbox.iter().map(|entry| entry.len).sum();
        if core.doc.outbox.len() >= MAX_OUTBOX
            || queued + len > MAX_OUTBOX_BYTES
            || core.doc.outbox.iter().filter(|e| e.peer == peer).count() >= MAX_OUTBOX_PER_PEER
        {
            return Err(unavailable("too many messages are waiting for delivery"));
        }
        self.put_blob(OUTBOX_AREA, &id, &bytes)?;
        core.doc.outbox.push(Outgoing {
            id: id.clone(),
            peer,
            tag: tag.into(),
            len,
            expires_ms,
        });
        core.resync = true;
        self.persist(&core)?;
        drop(core);
        self.port.wake();
        Ok(id)
    }

    /// Best-effort durable send that logs instead of failing.
    pub(crate) fn notify(&self, peer: &str, feature: &str, op: &str, body: Value) {
        if let Err(error) = self.send(peer, feature, op, body) {
            self.log(
                "warn",
                &format!("workflow {feature}.{op} not queued: {error}"),
            );
        }
    }

    /// Withdraws queued messages carrying `tag`.
    pub(crate) fn withdraw(&self, tag: &str) {
        self.withdraw_where(|entry| !tag.is_empty() && entry.tag == tag);
    }

    pub(crate) fn withdraw_where(&self, matches: impl Fn(&Outgoing) -> bool) {
        let mut core = locked(&self.core);
        let before = core.doc.outbox.len();
        core.doc.outbox.retain(|entry| {
            let gone = matches(entry);
            if gone {
                self.drop_blob(OUTBOX_AREA, &entry.id);
            }
            !gone
        });
        if core.doc.outbox.len() != before {
            core.resync = true;
            drop(self.persist(&core));
        }
    }

    pub(crate) fn queued(&self, tag: &str) -> bool {
        locked(&self.core).doc.outbox.iter().any(|e| e.tag == tag)
    }

    /// Sends once to a connected peer, up to 2 MiB, without persistence.
    pub(crate) fn send_once(
        &self,
        peer: &str,
        feature: &str,
        op: &str,
        body: Value,
        payload: &[u8],
    ) -> WfResult<()> {
        let peer = self.live_target(peer)?;
        let bytes = Self::frame(feature, op, body, payload)?;
        if bytes.len() as u64 > net_access::delivery::MAX_CONTROL_TRANSFER_BYTES {
            return Err(invalid("message exceeds its size limit"));
        }
        let mut core = locked(&self.core);
        if core.once.len() >= 256 {
            return Err(unavailable("the peer channel is busy"));
        }
        core.once.push((peer, bytes));
        drop(core);
        self.port.wake();
        Ok(())
    }

    /// Sends one unreliable datagram of at most `MAX_DATAGRAM` bytes.
    pub(crate) fn datagram(&self, peer: &str, feature: &str, bytes: &[u8]) -> bool {
        if bytes.len() > MAX_DATAGRAM {
            return false;
        }
        let mut frame = Vec::with_capacity(bytes.len() + feature.len() + 1);
        frame.push(u8::try_from(feature.len()).unwrap_or(0));
        frame.extend_from_slice(feature.as_bytes());
        frame.extend_from_slice(bytes);
        let mut core = locked(&self.core);
        if core.datagrams.len() >= MAX_DATAGRAMS || !core.links.contains_key(peer) {
            return false;
        }
        core.datagrams.push((peer.to_owned(), frame));
        true
    }

    pub(crate) fn flush(&self) {
        self.port.wake();
    }

    // ---- requests ----

    /// Records an incoming request once per idempotency key.
    pub(crate) fn request(&self, new: NewRequest<'_>) -> WfResult<Request> {
        if self.is_blocked(new.actor) {
            return Err(denied("this identity is blocked"));
        }
        let key = format!(
            "{}|{}|{}|{}|{}",
            new.feature, new.kind, new.actor, new.target, new.key
        );
        let now = self.now();
        let recipient = self.me();
        let mut core = locked(&self.core);
        if let Some(found) = core.doc.requests.iter().find(|r| r.key == key) {
            return Ok(found.clone());
        }
        let pending = core
            .doc
            .requests
            .iter()
            .filter(|r| r.actor == new.actor && r.state == RequestState::Pending)
            .count();
        if !new.notice && pending >= MAX_PENDING_PER_PEER {
            return Err(denied("too many pending requests from this peer"));
        }
        if core.doc.requests.len() >= MAX_REQUESTS {
            let index = core
                .doc
                .requests
                .iter()
                .position(|r| r.state != RequestState::Pending)
                .ok_or_else(|| unavailable("too many pending requests"))?;
            core.doc.requests.remove(index);
        }
        let request = Request {
            id: random_id()?,
            feature: new.feature.into(),
            kind: new.kind.into(),
            actor: new.actor.into(),
            recipient,
            target: new.target.into(),
            summary: new
                .summary
                .chars()
                .filter(|c| !c.is_control())
                .take(200)
                .collect(),
            detail: new.detail,
            state: if new.notice {
                RequestState::Notice
            } else {
                RequestState::Pending
            },
            created_ms: now,
            expires_ms: now.saturating_add(new.ttl_ms),
            key,
            read: false,
            dismissed: false,
        };
        core.doc.requests.push(request.clone());
        self.persist(&core)?;
        Ok(request)
    }

    /// Closes pending requests for a target without calling the feature.
    pub(crate) fn settle(&self, feature: &str, target: &str, state: RequestState) {
        self.settle_where(state, |r| r.feature == feature && r.target == target);
    }

    pub(crate) fn settle_where(&self, state: RequestState, matches: impl Fn(&Request) -> bool) {
        let mut core = locked(&self.core);
        let mut any = false;
        for request in &mut core.doc.requests {
            if request.state == RequestState::Pending && matches(request) {
                request.state = state;
                request.read = true;
                any = true;
            }
        }
        if any {
            drop(self.persist(&core));
        }
    }

    pub(crate) fn requests(&self) -> Vec<Request> {
        locked(&self.core).doc.requests.clone()
    }

    pub(crate) fn expire_requests(&self) {
        let now = self.now();
        let expired: Vec<Request> = {
            let mut core = locked(&self.core);
            let mut out = Vec::new();
            for request in &mut core.doc.requests {
                if request.state == RequestState::Pending && request.expires_ms <= now {
                    request.state = RequestState::Expired;
                    out.push(request.clone());
                }
            }
            if !out.is_empty() {
                drop(self.persist(&core));
            }
            out
        };
        for request in expired {
            if let Some(feature) = self.feature(&request.feature) {
                feature.expired(self, &request);
            }
        }
        self.withdraw_where(|entry| entry.expires_ms <= now);
    }

    pub(crate) fn decide(&self, id: &str, accept: bool) -> WfResult<Request> {
        let request = locked(&self.core)
            .doc
            .requests
            .iter()
            .find(|r| r.id == id)
            .cloned()
            .ok_or_else(|| missing("request not found"))?;
        let wanted = if accept {
            RequestState::Accepted
        } else {
            RequestState::Declined
        };
        if request.state == wanted {
            return Ok(request);
        }
        if request.state != RequestState::Pending {
            return Err(invalid("this request is no longer pending"));
        }
        if request.expires_ms <= self.now() {
            self.expire_requests();
            return Err(invalid("this request has expired"));
        }
        let feature = self
            .feature(&request.feature)
            .ok_or_else(|| unavailable("this request type is unavailable"))?;
        feature.decide(self, &request, accept)?;
        self.settle_where(wanted, |r| r.id == id);
        Ok(Request {
            state: wanted,
            read: true,
            ..request
        })
    }
}

pub(crate) struct Requests;

impl Requests {
    fn list(ctx: &Ctx) -> Value {
        let mut list: Vec<Request> = ctx
            .requests()
            .into_iter()
            .filter(|r| !r.dismissed && !ctx.is_blocked(&r.actor))
            .collect();
        list.reverse();
        let unread = list.iter().filter(|r| !r.read).count();
        json!({ "requests": list, "unread": unread })
    }

    fn update(ctx: &Ctx, change: impl Fn(&mut Request)) -> WfResult<Reply> {
        {
            let mut core = locked(&ctx.core);
            core.doc.requests.iter_mut().for_each(change);
            ctx.persist(&core)?;
        }
        Ok(Self::list(ctx).into())
    }
}

impl Feature for Requests {
    fn name(&self) -> &'static str {
        "requests"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        Self::list(ctx)
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "list" => Ok(Self::list(ctx).into()),
            "accept" => Reply::of(&ctx.decide(arg(&args, "id")?, true)?),
            "decline" => Reply::of(&ctx.decide(arg(&args, "id")?, false)?),
            "mark_read" => {
                let id = opt_arg(&args, "id");
                Self::update(ctx, |r| {
                    if id.is_empty() || r.id == id {
                        r.read = true;
                    }
                })
            }
            "dismiss" => {
                let id = arg(&args, "id")?;
                Self::update(ctx, |r| {
                    if r.id == id && r.state != RequestState::Pending {
                        r.dismissed = true;
                    }
                })
            }
            "clear" => Self::update(ctx, |r| {
                if r.state != RequestState::Pending {
                    r.dismissed = true;
                }
            }),
            _ => Err(unknown(op)),
        }
    }
}
