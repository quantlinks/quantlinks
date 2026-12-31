// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Worker that drives the workflow channel over sealed mesh links.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use net_access::delivery::{
    DeliveryEngine, DeliveryEvent, DeliveryHost, OfferDecision, Refusal, TransferClass,
};
use net_access::{AccessError, ObjectId};
use serde_json::json;

use super::core_state::*;
use super::util::*;
use super::{Ctx, Inbound, MAX_BLOB_BYTES, PROTOCOL_VERSION, TICK_MS, alive};
use crate::access_delivery::parse_endpoint;
use crate::error::DaemonError;
use crate::mesh_link::{AccessPort, WORKFLOW_MAGIC};

const SMALL: u64 = 256 * 1024;
const RATE_WINDOW_MS: u64 = 10_000;
const RATE_LIMIT: u32 = 200;
const HELLO_RETRY_MS: u64 = 3_000;

pub(crate) fn spawn(ctx: &Arc<Ctx>) -> WfResult<std::thread::JoinHandle<()>> {
    let weak = Arc::downgrade(ctx);
    let port = Arc::clone(&ctx.port);
    let owner = port.attach();
    std::thread::Builder::new()
        .name("ql-workflows".into())
        .spawn(move || {
            let seed = random::<8>().map_or(1, u64::from_be_bytes);
            let mut driver = Driver {
                engine: DeliveryEngine::new(seed),
                online: BTreeSet::new(),
                ticked: 0,
                synced: 0,
                fast: false,
            };
            loop {
                let wait = if driver.fast || driver.engine.active() > 0 {
                    3
                } else {
                    100
                };
                let inbound = port.take_inbound(Duration::from_millis(wait));
                let Some(ctx) = alive(&weak) else { break };
                driver.step(&ctx, &port, inbound);
            }
            port.detach(owner);
        })
        .map_err(|error| storage(format!("cannot start workflow worker: {error}")))
}

struct Driver {
    engine: DeliveryEngine,
    online: BTreeSet<String>,
    ticked: u64,
    synced: u64,
    fast: bool,
}

struct Host<'a> {
    ctx: &'a Ctx,
}

fn seen_key(peer: &str, id: &str) -> String {
    format!("{peer}:{}", id.get(..32).unwrap_or(id))
}

fn admit(ctx: &Ctx, peer: &str) -> bool {
    let mono = ctx.mono();
    let mut core = locked(&ctx.core);
    let Some(link) = core.links.get_mut(peer) else {
        return false;
    };
    if mono.saturating_sub(link.window) >= RATE_WINDOW_MS {
        link.window = mono;
        link.count = 0;
    }
    link.count += 1;
    link.count <= RATE_LIMIT
}

/// Delivers one message. Returns an error only when a retry may help.
fn deliver(ctx: &Ctx, peer: &str, bytes: &[u8]) -> WfResult<()> {
    let Ok((header, payload)) = decode(bytes) else {
        return Ok(());
    };
    if header.feature == "system" && header.op == "hello" {
        let mut core = locked(&ctx.core);
        if let Some(link) = core.links.get_mut(peer) {
            link.hello = true;
        }
        return Ok(());
    }
    let Some(feature) = ctx.feature(&header.feature) else {
        return Ok(());
    };
    let message = Inbound {
        from: peer.to_owned(),
        op: header.op,
        body: header.body,
        payload: payload.to_vec(),
    };
    match feature.receive(ctx, message) {
        Err(error @ (DaemonError::Io(_) | DaemonError::Journal(_))) => Err(error),
        Err(error) => {
            ctx.log(
                "debug",
                &format!("workflow {} message dropped: {error}", header.feature),
            );
            Ok(())
        }
        Ok(()) => {
            ctx.changed();
            Ok(())
        }
    }
}

impl DeliveryHost for Host<'_> {
    fn offer(&mut self, peer: &str, object: &ObjectId, total: u64) -> OfferDecision {
        if self.ctx.is_blocked(peer) {
            return OfferDecision::Refuse(Refusal::Denied);
        }
        let key = seen_key(peer, &hex(object.as_bytes()));
        if locked(&self.ctx.core).doc.seen.contains(&key) {
            return OfferDecision::Stored;
        }
        if total > (MAX_BLOB_BYTES + 2 * 1024 * 1024 + 4) as u64 {
            return OfferDecision::Refuse(Refusal::Invalid);
        }
        // Large bodies are accepted only from peers a feature expects them from.
        if total > SMALL
            && !self.ctx.is_contact(peer)
            && !self
                .ctx
                .features()
                .iter()
                .any(|feature| feature.expects_bulk(self.ctx, peer, total))
        {
            return OfferDecision::Refuse(Refusal::Quota);
        }
        if !admit(self.ctx, peer) {
            return OfferDecision::Refuse(Refusal::Busy);
        }
        OfferDecision::Accept
    }

    fn commit(&mut self, peer: &str, object: &ObjectId, bytes: &[u8]) -> Result<(), AccessError> {
        let id = digest_hex(bytes).map_err(|e| AccessError::Crypto(e.to_string()))?;
        if id != hex(object.as_bytes()) {
            return Err(AccessError::Authentication);
        }
        if self.ctx.is_blocked(peer) {
            return Err(AccessError::Denied);
        }
        deliver(self.ctx, peer, bytes).map_err(|e| AccessError::Storage(e.to_string()))?;
        let mut core = locked(&self.ctx.core);
        if core.doc.seen.len() >= MAX_SEEN {
            core.doc.seen.pop_front();
        }
        core.doc.seen.push_back(seen_key(peer, &id));
        self.ctx
            .persist(&core)
            .map_err(|e| AccessError::Storage(e.to_string()))
    }

    fn load(&mut self, object: &ObjectId) -> Option<Vec<u8>> {
        self.ctx
            .get_blob(OUTBOX_AREA, &hex(object.as_bytes()))
            .ok()
            .flatten()
    }

    fn length(&mut self, object: &ObjectId) -> Option<u64> {
        self.ctx.blob_len(OUTBOX_AREA, &hex(object.as_bytes()))
    }

    fn delivered(&mut self, peer: &str, object: &ObjectId) -> Result<(), AccessError> {
        let id = hex(object.as_bytes());
        self.ctx
            .withdraw_where(|entry| entry.id == id && entry.peer == peer);
        Ok(())
    }

    fn accept_other(&mut self, peer: &str, class: TransferClass, _total: u64) -> bool {
        class == TransferClass::Control && !self.ctx.is_blocked(peer) && admit(self.ctx, peer)
    }
}

impl Driver {
    fn step(
        &mut self,
        ctx: &Ctx,
        port: &AccessPort,
        inbound: Vec<(net_mesh::EndpointId, Vec<u8>)>,
    ) {
        let mono = ctx.mono();
        let links: BTreeMap<String, u64> = port
            .links()
            .into_iter()
            .map(|(peer, (generation, _))| (peer.to_string(), generation))
            .collect();
        {
            // The transport publishes sessions before routing inbound frames,
            // but a frame can arrive in the same worker pass that established
            // the session. Preserve inbound-provisioned link state and replace
            // it when the session generation changes.
            let mut core = locked(&ctx.core);
            for (peer, link) in &mut core.links {
                let Some(&generation) = links.get(peer) else {
                    continue;
                };
                if link.generation == 0 {
                    link.generation = generation;
                } else if link.generation != generation {
                    *link = Link {
                        generation,
                        since: mono,
                        ..Link::default()
                    };
                }
            }
        }
        self.engine.set_links(&links, mono);
        for event in self.engine.take_events() {
            self.event(ctx, event, mono, &links);
        }
        let mut host = Host { ctx };
        for (peer, frame) in inbound {
            let Some(body) = frame.strip_prefix(WORKFLOW_MAGIC.as_slice()) else {
                continue;
            };
            let peer = peer.to_string();
            {
                let mut core = locked(&ctx.core);
                if let Some(link) = core.links.get_mut(&peer) {
                    link.heard = Some(mono);
                } else {
                    core.links.insert(
                        peer.clone(),
                        Link {
                            generation: links.get(&peer).copied().unwrap_or(0),
                            since: mono,
                            heard: Some(mono),
                            ..Link::default()
                        },
                    );
                }
            }
            self.engine.receive(&peer, body, &mut host, mono);
        }
        for event in self.engine.take_events() {
            self.event(ctx, event, mono, &links);
        }
        self.presence(ctx, mono);

        if mono.saturating_sub(self.ticked) >= TICK_MS {
            self.ticked = mono;
            ctx.expire_requests();
            for feature in ctx.features() {
                feature.tick(ctx);
            }
        }
        let mut fast = false;
        for feature in ctx.features() {
            fast |= feature.pump(ctx);
        }
        self.fast = fast;

        let (once, datagrams, entries) = {
            let mut core = locked(&ctx.core);
            let due = core.resync || mono.saturating_sub(self.synced) >= 500;
            let entries = due.then(|| {
                core.resync = false;
                self.synced = mono;
                // One entry per peer keeps delivery in order.
                let mut first = BTreeSet::new();
                core.doc
                    .outbox
                    .iter()
                    .filter(|entry| first.insert(entry.peer.clone()))
                    .filter_map(|entry| {
                        let id = ObjectId::from_bytes(unhex(&entry.id).ok()?).ok()?;
                        Some((entry.peer.clone(), id))
                    })
                    .collect::<Vec<_>>()
            });
            (
                std::mem::take(&mut core.once),
                std::mem::take(&mut core.datagrams),
                entries,
            )
        };
        if let Some(mut entries) = entries {
            entries.retain(|(peer, id)| {
                let status = self.engine.status(peer, id);
                let refused = matches!(
                    status.refusal,
                    Some(Refusal::Denied | Refusal::Invalid | Refusal::Quota)
                ) && status.attempts >= 3;
                if refused {
                    let key = hex(id.as_bytes());
                    ctx.withdraw_where(|entry| entry.id == key);
                    ctx.log("warn", "workflow message refused by peer and dropped");
                }
                !refused
            });
            self.engine.sync_outbox(&entries, &mut host, mono);
        }
        for (index, (peer, bytes)) in once.iter().enumerate() {
            let retry = match self
                .engine
                .start(peer, TransferClass::Control, bytes.clone(), mono)
            {
                Ok(_) => false,
                Err(AccessError::Conflict) => true,
                // The peer may be visible to the core link map from inbound
                // traffic before the next transport publish reaches the
                // delivery engine. Keep the frame until that link exists.
                Err(AccessError::Transport(_)) => ctx.online(peer),
                Err(_) => false,
            };
            if retry {
                let mut core = locked(&ctx.core);
                let later = std::mem::take(&mut core.once);
                core.once = once[index..].to_vec();
                core.once.extend(later);
                break;
            }
        }
        if fast {
            self.engine.watch_paths(mono);
        }
        for (peer, bytes) in datagrams {
            self.engine.send_stream(&peer, bytes);
        }
        self.engine.poll(mono);
        let frames: Vec<_> = self
            .engine
            .take_wire()
            .into_iter()
            .filter_map(|(peer, frame)| {
                let mut out = Vec::with_capacity(frame.len() + 4);
                out.extend_from_slice(WORKFLOW_MAGIC);
                out.extend_from_slice(&frame);
                Some((parse_endpoint(&peer)?, out))
            })
            .collect();
        if !frames.is_empty() {
            port.send(frames);
            ctx.daemon.wake_transport_worker();
        }
    }

    fn event(&mut self, ctx: &Ctx, event: DeliveryEvent, mono: u64, links: &BTreeMap<String, u64>) {
        match event {
            DeliveryEvent::Linked(peer) => {
                if self.online.remove(&peer) {
                    for feature in ctx.features() {
                        feature.unlinked(ctx, &peer);
                    }
                }
                let generation = links.get(&peer).copied().unwrap_or(0);
                let mut core = locked(&ctx.core);
                if core
                    .links
                    .get(&peer)
                    .is_none_or(|link| link.generation != generation)
                {
                    core.links.insert(
                        peer,
                        Link {
                            generation,
                            since: mono,
                            ..Link::default()
                        },
                    );
                }
                drop(core);
                ctx.changed();
            }
            DeliveryEvent::Unlinked(peer) => {
                locked(&ctx.core).links.remove(&peer);
                ctx.changed();
            }
            DeliveryEvent::Received { peer, bytes, .. } => {
                if !ctx.is_blocked(&peer) {
                    drop(deliver(ctx, &peer, &bytes));
                }
            }
            DeliveryEvent::Stream { peer, bytes } => {
                if !self.online.contains(&peer) || ctx.is_blocked(&peer) {
                    return;
                }
                let Some((&len, rest)) = bytes.split_first() else {
                    return;
                };
                let len = usize::from(len);
                if let Some(name) = rest.get(..len).and_then(|n| std::str::from_utf8(n).ok())
                    && let Some(feature) = ctx.feature(name)
                {
                    feature.datagram(ctx, &peer, &rest[len..]);
                }
            }
            DeliveryEvent::Finished { peer, id, failure } => {
                let mut core = locked(&ctx.core);
                if let Some(link) = core.links.get_mut(&peer)
                    && link.hello_transfer == Some(id)
                {
                    link.hello_transfer = None;
                    if failure.is_none() {
                        link.hello_acked = true;
                    } else {
                        link.hello_sent = 0;
                    }
                }
            }
        }
    }

    fn presence(&mut self, ctx: &Ctx, mono: u64) {
        let mut hellos = Vec::new();
        let mut now_online = BTreeSet::new();
        {
            let mut core = locked(&ctx.core);
            for observed in self.engine.links() {
                let Some(link) = core.links.get_mut(&observed.peer) else {
                    continue;
                };
                link.rtt_ms = observed.rtt_ms;
                // Keep retrying until the peer confirms our hello, even if
                // their hello reached us first; the two directions are
                // independent when one arrives before the link state exists.
                if !link.hello_acked
                    && link.hello_transfer.is_none()
                    && (link.hello_sent == 0
                        || mono.saturating_sub(link.hello_sent) >= HELLO_RETRY_MS)
                {
                    link.hello_sent = mono.max(1);
                    hellos.push(observed.peer.clone());
                }
                if link.support(mono) == Support::Ready {
                    now_online.insert(observed.peer);
                }
            }
        }
        for peer in hellos {
            let header = Header {
                v: PROTOCOL_VERSION,
                nonce: String::new(),
                feature: "system".into(),
                op: "hello".into(),
                body: json!({}),
            };
            if let Ok(bytes) = encode(&header, &[])
                && let Ok(id) = self
                    .engine
                    .start(&peer, TransferClass::Control, bytes, mono)
                && let Some(link) = locked(&ctx.core).links.get_mut(&peer)
            {
                link.hello_transfer = Some(id);
            }
        }
        now_online.retain(|peer| !ctx.is_blocked(peer));
        if now_online == self.online {
            return;
        }
        let before = std::mem::replace(&mut self.online, now_online);
        ctx.changed();
        for peer in before.difference(&self.online) {
            for feature in ctx.features() {
                feature.unlinked(ctx, peer);
            }
        }
        for peer in self.online.difference(&before) {
            for feature in ctx.features() {
                feature.linked(ctx, peer);
            }
        }
    }
}
