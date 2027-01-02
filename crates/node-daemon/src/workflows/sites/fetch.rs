// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Serving and fetching site listings, manifests, and assets.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, TryLockError};
use std::time::Duration;

use net_web::publication::{
    Freshness, PublicationId, PublicationSet, SignedPublication, validate_published_path,
    verify_asset,
};
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Inbound, Reply};
use super::rpc::{self, Deadline, Res, Waiter, fail};
use super::{Mark, Revision, Sites, State, asset_list, summary};

const CHUNK: u64 = 1024 * 1024;
const MAX_RANGES: usize = 64;
const MAX_CACHE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_CACHED_REVISIONS: usize = 16;
const MAX_LISTED_PEERS: usize = 128;
const MAX_MARKS: usize = 4_096;
const MAX_MARKS_PER_PEER: usize = 256;
const NUDGE_GAP_MS: u64 = 1_000;
const LISTING_WAIT_MS: u64 = 8_000;

#[derive(Default)]
struct Listing {
    sites: Vec<SignedPublication>,
    rejected: Vec<String>,
    updated_ms: u64,
    loaded: bool,
    asked: Option<(String, u64)>,
    last_ask: u64,
    again: bool,
}

#[derive(Default)]
pub(super) struct Remote {
    listings: BTreeMap<String, Listing>,
    revisions: VecDeque<Arc<Revision>>,
    cache: BTreeMap<(String, [u8; 48]), (u64, Arc<Vec<u8>>)>,
    cached: u64,
    clock: u64,
}

fn remote_view(signed: &SignedPublication) -> Value {
    let mut view = summary(signed);
    view["local"] = json!(false);
    view
}

impl Remote {
    pub(super) fn count(&self) -> usize {
        self.listings.values().map(|l| l.sites.len()).sum()
    }

    pub(super) fn publishers(&self) -> Vec<String> {
        self.listings.keys().cloned().collect()
    }

    pub(super) fn view(&self, ctx: &Ctx, peer: &str, id: &str) -> Option<Value> {
        if ctx.is_blocked(peer) {
            return None;
        }
        if let Some(revision) = self.revisions.iter().find(|r| r.id == id) {
            let mut view = remote_view(&revision.signed);
            view["assets"] = asset_list(revision);
            return Some(view);
        }
        self.listings
            .get(peer)?
            .sites
            .iter()
            .find(|s| s.id().to_string() == id)
            .map(remote_view)
    }

    fn listing(&mut self, peer: &str) -> Option<&mut Listing> {
        if !self.listings.contains_key(peer) && self.listings.len() >= MAX_LISTED_PEERS {
            let oldest = self
                .listings
                .iter()
                .min_by_key(|(_, l)| l.updated_ms)
                .map(|(peer, _)| peer.clone())?;
            self.listings.remove(&oldest);
        }
        Some(self.listings.entry(peer.to_owned()).or_default())
    }

    fn revision(&self, id: &str) -> Option<Arc<Revision>> {
        self.revisions.iter().find(|r| r.id == id).cloned()
    }

    fn keep(&mut self, revision: Arc<Revision>) {
        if let Some(old) = self.revision(&revision.id) {
            if old.body().manifest != revision.body().manifest {
                self.evict(&revision.id);
            }
            self.revisions.retain(|r| r.id != revision.id);
        }
        if self.revisions.len() >= MAX_CACHED_REVISIONS
            && let Some(old) = self.revisions.pop_front()
        {
            self.evict(&old.id);
        }
        self.revisions.push_back(revision);
    }

    fn evict(&mut self, id: &str) {
        self.revisions.retain(|r| r.id != id);
        let mut freed = 0;
        self.cache.retain(|(site, _), (_, bytes)| {
            let keep = site != id;
            if !keep {
                freed += bytes.len() as u64;
            }
            keep
        });
        self.cached -= freed;
    }

    fn get(&mut self, id: &str, root: &[u8; 48]) -> Option<Arc<Vec<u8>>> {
        self.clock += 1;
        let clock = self.clock;
        self.cache.get_mut(&(id.to_owned(), *root)).map(|entry| {
            entry.0 = clock;
            Arc::clone(&entry.1)
        })
    }

    fn put(&mut self, id: &str, root: [u8; 48], bytes: Arc<Vec<u8>>) {
        let key = (id.to_owned(), root);
        if self.cache.contains_key(&key) {
            return;
        }
        let size = bytes.len() as u64;
        while self.cached + size > MAX_CACHE_BYTES {
            let Some(oldest) = self
                .cache
                .iter()
                .min_by_key(|(_, (used, _))| *used)
                .map(|(key, _)| key.clone())
            else {
                break;
            };
            if let Some((_, old)) = self.cache.remove(&oldest) {
                self.cached -= old.len() as u64;
            }
        }
        self.clock += 1;
        self.cached += size;
        self.cache.insert(key, (self.clock, bytes));
    }
}

impl State {
    /// Enforces anti-rollback. Returns whether a mark changed.
    fn accept(&mut self, ctx: &Ctx, signed: &SignedPublication) -> Res<bool> {
        let id = signed.id().to_string();
        let sequence = signed.record().sequence;
        if let Some(mark) = self.marks.get(&id) {
            let seen = unhex(&mark.digest).unwrap_or_default();
            match signed.freshness(mark.sequence, &seen) {
                Freshness::Same => return Ok(false),
                Freshness::Rollback => {
                    return Err(fail(
                        "rollback",
                        "the publisher offered an older revision of this site",
                    ));
                }
                Freshness::Newer => {}
            }
        } else {
            let peer = signed.id().publisher();
            let held = self.marks.keys().filter(|k| k.starts_with(&peer)).count();
            if held >= MAX_MARKS_PER_PEER {
                return Err(fail("too_large", "too many sites seen from this publisher"));
            }
            if self.marks.len() >= MAX_MARKS {
                let victim = self
                    .marks
                    .iter()
                    .filter(|(k, _)| !ctx.is_contact(k.get(..32).unwrap_or("")))
                    .min_by_key(|(_, m)| m.seen_ms)
                    .map(|(k, _)| k.clone())
                    .ok_or_else(|| fail("too_large", "too many known sites"))?;
                self.marks.remove(&victim);
            }
        }
        self.marks.insert(
            id,
            Mark {
                sequence,
                digest: hex(&signed.digest()),
                seen_ms: ctx.now(),
            },
        );
        Ok(true)
    }
}

fn frame(record: &[u8], manifest: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(4 + record.len() + manifest.len());
    out.extend_from_slice(&(record.len() as u32).to_be_bytes());
    out.extend_from_slice(record);
    out.extend_from_slice(manifest);
    out
}

fn unframe(bytes: &[u8]) -> Res<(Vec<u8>, Vec<u8>)> {
    let broken = || fail("verification_failed", "malformed site response");
    let (head, rest) = bytes.split_at_checked(4).ok_or_else(broken)?;
    let len = u32::from_be_bytes(head.try_into().map_err(|_| broken())?) as usize;
    let (record, manifest) = rest.split_at_checked(len).ok_or_else(broken)?;
    Ok((record.to_vec(), manifest.to_vec()))
}

fn decode_listing(peer: &str, payload: &[u8]) -> Res<Vec<SignedPublication>> {
    if payload.is_empty() {
        return Ok(Vec::new());
    }
    let set = PublicationSet::decode(payload)
        .map_err(|error| fail("verification_failed", error.to_string()))?;
    if endpoint_of(set.key().as_bytes())? != peer {
        return Err(fail(
            "verification_failed",
            "the listing was signed by another identity",
        ));
    }
    Ok(set.records().to_vec())
}

impl Sites {
    // ---- publisher side ----

    fn listing_for(&self, ctx: &Ctx, peer: &str) -> Result<Vec<u8>, &'static str> {
        let key = ctx.identity().map_err(|_| "unavailable")?;
        let me = ctx.me();
        let records: Vec<SignedPublication> = locked(&self.state)
            .live()
            .filter(|h| h.revision.publisher == me && h.stored.audience.admits(ctx, peer))
            .map(|h| h.revision.signed.clone())
            .collect();
        if records.is_empty() {
            return Ok(Vec::new());
        }
        PublicationSet::new(key.public_key(), records)
            .and_then(|set| set.encode())
            .map_err(|_| "unavailable")
    }

    /// The revision `peer` may see. Hidden and absent sites look the same.
    fn visible(&self, ctx: &Ctx, peer: &str, id: &str) -> Result<Arc<Revision>, &'static str> {
        let me = ctx.me();
        locked(&self.state)
            .hosted
            .get(id)
            .filter(|h| h.revision.publisher == me && h.stored.audience.admits(ctx, peer))
            .map(|h| Arc::clone(&h.revision))
            .ok_or("not_found")
    }

    fn serve_assets(
        &self,
        ctx: &Ctx,
        peer: &str,
        body: &Value,
    ) -> Result<(Value, Vec<u8>), &'static str> {
        let revision = self.visible(ctx, peer, opt_arg(body, "id"))?;
        if revision.body().withdrawn {
            return Err("unpublished");
        }
        if body.get("sequence").and_then(Value::as_u64) != Some(revision.body().sequence) {
            return Err("stale");
        }
        let ranges: Vec<(usize, u64, u64)> = body
            .get("ranges")
            .and_then(|r| serde_json::from_value(r.clone()).ok())
            .ok_or("unavailable")?;
        if ranges.is_empty() || ranges.len() > MAX_RANGES {
            return Err("unavailable");
        }
        let mut out = Vec::new();
        for (index, offset, len) in ranges {
            let asset = revision.assets().get(index).ok_or("not_found")?;
            if len == 0
                || len > CHUNK - out.len() as u64
                || offset > asset.size
                || len > asset.size - offset
            {
                return Err("unavailable");
            }
            let data = ctx
                .get_blob(super::BLOBS, &hex(&asset.root_hash))
                .ok()
                .flatten()
                .ok_or("unavailable")?;
            let slice = data
                .get(offset as usize..(offset + len) as usize)
                .ok_or("unavailable")?;
            out.extend_from_slice(slice);
        }
        Ok((json!({}), out))
    }

    pub(super) fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let peer = message.from.as_str();
        match message.op.as_str() {
            "list" => rpc::serve(&self.rpc, ctx, "sites", &message, || {
                Ok((json!({}), self.listing_for(ctx, peer)?))
            }),
            "manifest" => rpc::serve(&self.rpc, ctx, "sites", &message, || {
                let revision = self.visible(ctx, peer, opt_arg(&message.body, "id"))?;
                Ok((json!({}), frame(&revision.record, &revision.manifest_bytes)))
            }),
            "assets" => rpc::serve(&self.rpc, ctx, "sites", &message, || {
                self.serve_assets(ctx, peer, &message.body)
            }),
            "changed" => {
                self.ask_listing(ctx, peer);
                Ok(())
            }
            "answer" => {
                if !self.take_background(ctx, &message) {
                    self.rpc.complete(message);
                }
                Ok(())
            }
            _ => Err(invalid("unexpected sites message")),
        }
    }

    // ---- listings ----

    /// Requests a listing without waiting.
    pub(super) fn ask_listing(&self, ctx: &Ctx, peer: &str) {
        let Ok(rid) = random_id() else { return };
        let now = ctx.mono();
        {
            let mut state = locked(&self.state);
            let Some(listing) = state.remote.listing(peer) else {
                return;
            };
            let recent =
                listing.last_ask != 0 && now.saturating_sub(listing.last_ask) < NUDGE_GAP_MS;
            let waiting = listing
                .asked
                .as_ref()
                .is_some_and(|(_, at)| now.saturating_sub(*at) < LISTING_WAIT_MS);
            if recent || waiting {
                listing.again = true;
                return;
            }
            listing.asked = Some((rid.clone(), now));
            listing.last_ask = now.max(1);
            listing.again = false;
        }
        drop(ctx.send_once(peer, "sites", "list", json!({ "rid": rid }), &[]));
    }

    /// Sends listing requests that were deferred.
    pub(super) fn retry_listings(&self, ctx: &Ctx) {
        let now = ctx.mono();
        let due: Vec<String> = locked(&self.state)
            .remote
            .listings
            .iter_mut()
            .filter_map(|(peer, l)| {
                if l.asked
                    .as_ref()
                    .is_some_and(|(_, at)| now.saturating_sub(*at) >= LISTING_WAIT_MS)
                {
                    l.asked = None;
                    l.again = !l.loaded || l.again;
                }
                (l.again && now.saturating_sub(l.last_ask) >= NUDGE_GAP_MS).then(|| peer.clone())
            })
            .collect();
        for peer in due {
            if ctx.online(&peer) {
                self.ask_listing(ctx, &peer);
            }
        }
    }

    fn take_background(&self, ctx: &Ctx, message: &Inbound) -> bool {
        let rid = opt_arg(&message.body, "rid");
        {
            let mut state = locked(&self.state);
            let Some(listing) = state.remote.listings.get_mut(&message.from) else {
                return false;
            };
            if listing.asked.as_ref().is_none_or(|(id, _)| id != rid) {
                return false;
            }
            listing.asked = None;
        }
        if opt_arg(&message.body, "error").is_empty()
            && let Ok(records) = decode_listing(&message.from, &message.payload)
        {
            drop(self.store_listing(ctx, &message.from, records));
        }
        true
    }

    fn store_listing(
        &self,
        ctx: &Ctx,
        peer: &str,
        records: Vec<SignedPublication>,
    ) -> WfResult<()> {
        let now = ctx.now();
        let mut state = locked(&self.state);
        let mut kept = Vec::new();
        let mut rejected = Vec::new();
        let mut dirty = false;
        for record in records {
            let id = record.id().to_string();
            match state.accept(ctx, &record) {
                Ok(changed) => {
                    dirty |= changed;
                    if record.record().withdrawn {
                        state.remote.evict(&id);
                    } else {
                        if changed {
                            state.remote.evict(&id);
                        }
                        kept.push(record);
                    }
                }
                Err(_) => rejected.push(id),
            }
        }
        let mut closed = Vec::new();
        if let Some(listing) = state.remote.listing(peer) {
            for old in &listing.sites {
                if !kept.iter().any(|new| new.id() == old.id()) {
                    closed.push(old.id().to_string());
                }
            }
            listing.sites = kept;
            listing.rejected = rejected;
            listing.updated_ms = now;
            listing.loaded = true;
        }
        for id in &closed {
            state.remote.evict(id);
        }
        let saved = if dirty { state.save(ctx) } else { Ok(()) };
        drop(state);
        for id in &closed {
            self.previews.close_site(id);
        }
        ctx.changed();
        saved
    }

    pub(super) fn forget(&self, _ctx: &Ctx, peer: &str) {
        let mut state = locked(&self.state);
        state.remote.listings.remove(peer);
        let ids: Vec<String> = state
            .remote
            .revisions
            .iter()
            .filter(|r| r.publisher == peer)
            .map(|r| r.id.clone())
            .chain(
                state
                    .remote
                    .cache
                    .keys()
                    .filter(|(id, _)| id.starts_with(peer))
                    .map(|(id, _)| id.clone()),
            )
            .collect();
        for id in ids {
            state.remote.evict(&id);
        }
        drop(state);
        self.previews.close_peer(peer);
    }

    pub(super) fn peer_list(&self, ctx: &Ctx, args: &Value) -> Res<Value> {
        let peer = endpoint(arg(args, "peer")?)?;
        let blocked = ctx.is_blocked(&peer);
        let online = !blocked && ctx.online(&peer);
        let state = locked(&self.state);
        let listing = state.remote.listings.get(&peer).filter(|_| !blocked);
        Ok(json!({
            "peer": peer,
            "online": online,
            "blocked": blocked,
            "loaded": listing.is_some_and(|l| l.loaded),
            "updated_ms": listing.map_or(0, |l| l.updated_ms),
            "sites": listing.map_or_else(Vec::new, |l| l.sites.iter().map(remote_view).collect()),
            "rejected": listing.map_or_else(Vec::new, |l| l.rejected.clone()),
        }))
    }

    pub(super) fn peer_refresh(&self, ctx: &Ctx, args: &Value, deadline: Deadline) -> Res<Value> {
        let peer = ctx.target(arg(args, "peer")?)?;
        rpc::reachable(ctx, &peer)?;
        let _slot = self.rpc.waiter()?;
        let answer = self
            .rpc
            .call(ctx, &peer, "sites", "list", json!({}), deadline)?;
        let records = decode_listing(&peer, &answer.payload)?;
        self.store_listing(ctx, &peer, records)?;
        self.peer_list(ctx, args)
    }

    // ---- viewer side ----

    fn slot(&self, ctx: &Ctx, id: PublicationId) -> Res<Option<Waiter<'_>>> {
        if id.publisher() == ctx.me() {
            Ok(None)
        } else {
            self.rpc.waiter().map(Some)
        }
    }

    pub(super) fn open_local(
        &self,
        ctx: &Ctx,
        id: PublicationId,
        deadline: Deadline,
    ) -> Res<(Arc<Revision>, Option<Waiter<'_>>)> {
        let slot = self.slot(ctx, id)?;
        Ok((self.resolve(ctx, id, deadline)?, slot))
    }

    pub(super) fn describe_open(&self, revision: &Revision) -> Value {
        let state = locked(&self.state);
        let mut view = match state.hosted.get(&revision.id) {
            Some(hosted) => super::hosted_view(hosted),
            None => remote_view(&revision.signed),
        };
        view["assets"] = asset_list(revision);
        view
    }

    fn lose(&self, id: &str) {
        locked(&self.state).remote.evict(id);
        self.previews.close_site(id);
    }

    /// Returns the current verified revision, asking the publisher each time
    /// so that withdrawal and lost access take effect.
    pub(super) fn resolve(
        &self,
        ctx: &Ctx,
        id: PublicationId,
        deadline: Deadline,
    ) -> Res<Arc<Revision>> {
        let peer = id.publisher();
        let id = id.to_string();
        if peer == ctx.me() {
            let state = locked(&self.state);
            let hosted = state
                .hosted
                .get(&id)
                .ok_or_else(|| rpc::describe("not_found"))?;
            if hosted.revision.body().withdrawn {
                return Err(rpc::describe("unpublished"));
            }
            return Ok(Arc::clone(&hosted.revision));
        }
        let answer = match self.rpc.call(
            ctx,
            &peer,
            "sites",
            "manifest",
            json!({ "id": id }),
            deadline,
        ) {
            Ok(answer) => answer,
            Err(error) => {
                if matches!(error.code, "not_found" | "unpublished") {
                    self.lose(&id);
                }
                return Err(error);
            }
        };
        let (record, manifest) = unframe(&answer.payload)?;
        let cached = locked(&self.state).remote.revision(&id);
        let revision = match cached {
            Some(old) if old.record == record && old.manifest_bytes == manifest => old,
            _ => Arc::new(Revision::decode(record, manifest)?),
        };
        if revision.id != id {
            return Err(fail(
                "verification_failed",
                "the publisher answered with another site",
            ));
        }
        let mut state = locked(&self.state);
        if state.accept(ctx, &revision.signed)? {
            state.save(ctx)?;
        }
        if revision.body().withdrawn {
            drop(state);
            self.lose(&id);
            return Err(rpc::describe("unpublished"));
        }
        state.remote.keep(Arc::clone(&revision));
        Ok(revision)
    }

    pub(super) fn fetch_local(
        &self,
        ctx: &Ctx,
        id: PublicationId,
        path: &str,
        deadline: Deadline,
    ) -> Res<Reply> {
        validate_published_path(path).map_err(|e| fail("invalid_path", e.to_string()))?;
        let (mut revision, _slot) = self.open_local(ctx, id, deadline)?;
        let mut retried = false;
        loop {
            let index = revision
                .find(path)
                .ok_or_else(|| fail("asset_not_found", "the site has no such file"))?;
            match self.asset(ctx, &revision, index, false, deadline) {
                Ok(bytes) => {
                    let asset = &revision.assets()[index];
                    let mut view = self.describe_open(&revision);
                    if let Some(map) = view.as_object_mut() {
                        map.remove("assets");
                    }
                    return Ok(Reply::with_payload(
                        json!({
                            "site": view,
                            "path": asset.path,
                            "mime": asset.content_type,
                            "size": asset.size,
                        }),
                        bytes.to_vec(),
                    ));
                }
                Err(error) if error.code == "stale" && !retried => {
                    retried = true;
                    revision = self.resolve(ctx, id, deadline)?;
                }
                Err(error) => return Err(error),
            }
        }
    }

    fn cached(&self, revision: &Revision, index: usize) -> Option<Arc<Vec<u8>>> {
        let asset = &revision.assets()[index];
        locked(&self.state)
            .remote
            .get(&revision.id, &asset.root_hash)
    }

    /// Returns verified bytes of one asset.
    pub(super) fn asset(
        &self,
        ctx: &Ctx,
        revision: &Revision,
        index: usize,
        ahead: bool,
        deadline: Deadline,
    ) -> Res<Arc<Vec<u8>>> {
        let assets = revision.assets();
        let asset = assets
            .get(index)
            .ok_or_else(|| fail("asset_not_found", "the site has no such file"))?;
        let corrupt = || fail("verification_failed", "site content failed verification");
        if revision.publisher == ctx.me() {
            let data = ctx
                .get_blob(super::BLOBS, &hex(&asset.root_hash))?
                .ok_or_else(corrupt)?;
            verify_asset(asset, &data).map_err(|_| corrupt())?;
            return Ok(Arc::new(data));
        }
        if ctx.is_blocked(&revision.publisher) {
            return Err(fail("blocked", "this identity is blocked"));
        }
        if let Some(hit) = self.cached(revision, index) {
            return Ok(hit);
        }
        // One transfer at a time lets concurrent preview requests share a batch.
        let _turn = loop {
            match self.fetch_lock.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(poison)) => break poison.into_inner(),
                Err(TryLockError::WouldBlock) => {
                    if ctx.mono() >= deadline.0 {
                        return Err(fail("timeout", "the publisher did not answer in time"));
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
        };
        if let Some(hit) = self.cached(revision, index) {
            return Ok(hit);
        }

        let mut batch = vec![index];
        if ahead && asset.size < CHUNK {
            let mut room = CHUNK - asset.size;
            let order = (index + 1..assets.len()).chain(0..index);
            for other in order {
                if batch.len() >= MAX_RANGES {
                    break;
                }
                let candidate = &assets[other];
                if candidate.size > 0
                    && candidate.size <= room
                    && !batch
                        .iter()
                        .any(|&b| assets[b].root_hash == candidate.root_hash)
                    && self.cached(revision, other).is_none()
                {
                    room -= candidate.size;
                    batch.push(other);
                }
            }
        }

        let mut buffers: Vec<Vec<u8>> = batch
            .iter()
            .map(|&i| Vec::with_capacity(assets[i].size as usize))
            .collect();
        loop {
            let mut ranges = Vec::new();
            let mut slots = Vec::new();
            let mut room = CHUNK;
            for (slot, &i) in batch.iter().enumerate() {
                let offset = buffers[slot].len() as u64;
                let len = (assets[i].size - offset).min(room);
                if len > 0 {
                    ranges.push((i, offset, len));
                    slots.push(slot);
                    room -= len;
                }
            }
            if ranges.is_empty() {
                break;
            }
            let request = json!({
                "id": revision.id,
                "sequence": revision.body().sequence,
                "ranges": ranges,
            });
            let answer = match self.rpc.call(
                ctx,
                &revision.publisher,
                "sites",
                "assets",
                request,
                deadline,
            ) {
                Ok(answer) => answer,
                Err(error) => {
                    if matches!(error.code, "not_found" | "unpublished") {
                        self.lose(&revision.id);
                    }
                    return Err(error);
                }
            };
            if answer.payload.len() as u64 != CHUNK - room {
                return Err(corrupt());
            }
            let mut rest = answer.payload.as_slice();
            for (slot, (_, _, len)) in slots.into_iter().zip(ranges) {
                let (part, tail) = rest.split_at(len as usize);
                buffers[slot].extend_from_slice(part);
                rest = tail;
            }
        }

        for (&i, data) in batch.iter().zip(&buffers) {
            verify_asset(&assets[i], data).map_err(|_| corrupt())?;
        }
        let mut first = None;
        let mut state = locked(&self.state);
        // Do not repopulate the cache for a site lost meanwhile.
        let current = state
            .remote
            .revision(&revision.id)
            .is_some_and(|r| r.body().manifest == revision.body().manifest);
        for (&i, data) in batch.iter().zip(buffers) {
            let data = Arc::new(data);
            if current {
                state
                    .remote
                    .put(&revision.id, assets[i].root_hash, Arc::clone(&data));
            }
            first.get_or_insert(data);
        }
        first.ok_or_else(corrupt)
    }
}
