// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Peer protocol for invites, membership, and anti-entropy.

use std::collections::{BTreeMap, BTreeSet};

use net_sync::folder::{ConflictPolicy, MAX_ENTRIES, Revision};
use serde::Deserialize;
use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Inbound, NewRequest, Request, RequestState, unknown};
use super::model::*;
use super::{
    Link, MAX_INVITE_MS, NAME, RESYNC_MS, State, folder_name, mirror_folder, new_folder, tag,
    token_digest,
};
use crate::error::DaemonError;

pub(super) const INVITE: &str = "sync_invite";
const MAX_OFFERS: usize = 32;
const MAX_OFFERS_PER_PEER: usize = 4;
const BATCH_DOCS: usize = 16;
const BATCH_BYTES: u64 = 1024 * 1024;
const ACK_MS: u64 = 20_000;
const GAP_MS: u64 = 1000;

#[derive(Deserialize)]
struct Envelope {
    folder: String,
    #[serde(default)]
    membership: String,
}

#[derive(Deserialize)]
struct OfferMsg {
    invite: String,
    token: String,
    name: String,
    policy: ConflictPolicy,
    expires_ms: u64,
}

#[derive(Deserialize)]
struct RedeemMsg {
    token: String,
    join: String,
}

#[derive(Deserialize)]
struct RosterMsg {
    #[serde(default)]
    join: String,
    name: String,
    policy: ConflictPolicy,
    epoch: u64,
    members: BTreeMap<String, u64>,
}

#[derive(Deserialize)]
struct HeadMsg {
    summary: String,
    epoch: u64,
    #[serde(default)]
    reply: bool,
}

#[derive(Deserialize)]
struct IndexMsg {
    /// Path, current revision, and other revisions held for that path.
    entries: Vec<(String, String, Vec<String>)>,
}

#[derive(Deserialize)]
struct DocsMsg {
    batch: String,
    docs: Vec<Revision>,
}

#[derive(Deserialize)]
struct ResolveMsg {
    owner_revision: String,
    member_revision: String,
    choice: String,
}

fn id(text: &str) -> WfResult<()> {
    if is_hex(text, 32) {
        Ok(())
    } else {
        Err(invalid("invalid identifier"))
    }
}

fn once(ctx: &Ctx, peer: &str, op: &str, body: Value) -> bool {
    ctx.send_once(peer, NAME, op, body, &[]).is_ok()
}

fn roster(folder: &Folder, membership: &str) -> Value {
    let members: BTreeMap<&String, u64> = folder
        .members
        .iter()
        .map(|(p, m)| (p, m.joined_ms))
        .collect();
    json!({
        "folder": folder.id,
        "membership": membership,
        "name": folder.name,
        "policy": folder.policy,
        "epoch": folder.epoch,
        "members": members,
    })
}

pub(super) fn broadcast_roster(ctx: &Ctx, folder: &Folder) {
    for (peer, m) in &folder.members {
        once(ctx, peer, "roster", roster(folder, &m.membership));
    }
}

pub(super) fn tell_removed(ctx: &Ctx, peer: &str, folder: &str, membership: &str, reason: &str) {
    if !ctx.is_blocked(peer) {
        ctx.notify(
            peer,
            NAME,
            "removed",
            json!({ "folder": folder, "membership": membership, "reason": reason }),
        );
    }
}

/// Ends one membership on the owner.
pub(super) fn drop_member(ctx: &Ctx, folder: &mut Folder, peer: &str) -> bool {
    let Some(member) = folder.members.remove(peer) else {
        return false;
    };
    folder.epoch += 1;
    folder.live.peers.remove(peer);
    let prefix = tag(&folder.id, peer);
    ctx.withdraw_where(|e| e.tag.starts_with(&prefix));
    tell_removed(ctx, peer, &folder.id, &member.membership, "removed");
    broadcast_roster(ctx, folder);
    true
}

fn head(ctx: &Ctx, folder: &Folder, peer: &str, membership: &str, reply: bool) -> bool {
    let Ok(summary) = folder.summary() else {
        return false;
    };
    once(
        ctx,
        peer,
        "head",
        json!({
            "folder": folder.id, "membership": membership,
            "summary": summary, "epoch": folder.epoch, "reply": reply,
        }),
    )
}

/// Starts due exchanges and abandons stalled ones.
pub(super) fn drive(ctx: &Ctx, me: &str, folder: &mut Folder) {
    let mono = ctx.mono();
    for (peer, membership) in folder.links(me) {
        if !ctx.online(&peer) {
            continue;
        }
        let p = folder.live.peers.entry(peer.clone()).or_default();
        if p.inflight
            .as_ref()
            .is_some_and(|(_, at)| mono.saturating_sub(*at) > ACK_MS)
        {
            p.inflight = None;
            p.queue.clear();
            p.due = true;
        }
        let since = p.asked.map(|at| mono.saturating_sub(at));
        let due = match since {
            None => true,
            Some(s) => (p.due && s >= GAP_MS / 4) || (s >= RESYNC_MS && p.inflight.is_none()),
        };
        if due {
            p.due = false;
            p.asked = Some(mono);
            if !head(ctx, folder, &peer, &membership, false) {
                folder.live.peers.entry(peer).or_default().due = true;
            }
        }
    }
}

fn send_batch(ctx: &Ctx, folder: &mut Folder, peer: &str, membership: &str) -> WfResult<()> {
    let Some(mut p) = folder.live.peers.remove(peer) else {
        return Ok(());
    };
    let mut docs = Vec::new();
    let mut payload = Vec::new();
    while docs.len() < BATCH_DOCS {
        let Some(path) = p.queue.last() else { break };
        let Some(doc) = folder.index.docs.get(path) else {
            p.queue.pop();
            continue;
        };
        if !docs.is_empty() && payload.len() as u64 + doc.rev.size > BATCH_BYTES {
            break;
        }
        if let Ok(bytes) = content(ctx, &folder.id, &doc.rev) {
            payload.extend_from_slice(&bytes);
            docs.push(doc.rev.clone());
        }
        p.queue.pop();
    }
    if docs.is_empty() {
        if std::mem::take(&mut p.again) {
            p.due = true;
        }
    } else {
        let batch = random_id()?;
        let body =
            json!({ "folder": folder.id, "membership": membership, "batch": batch, "docs": docs });
        if ctx.send_once(peer, NAME, "docs", body, &payload).is_ok() {
            p.inflight = Some((batch, ctx.mono()));
        } else {
            p.queue.clear();
            p.due = true;
        }
    }
    folder.live.peers.insert(peer.to_owned(), p);
    Ok(())
}

fn synced(ctx: &Ctx, folder: &mut Folder) {
    let now = ctx.now();
    let stale = folder.last_synced_ms == 0 || now.saturating_sub(folder.last_synced_ms) > 60_000;
    folder.last_synced_ms = now;
    if stale {
        mirror_folder(ctx, folder);
    }
}

fn notice(ctx: &Ctx, actor: &str, folder: &Folder, kind: &str, summary: &str, key: &str) {
    drop(ctx.request(NewRequest {
        feature: NAME,
        kind,
        actor,
        target: &folder.id,
        summary,
        detail: json!({ "folder": folder.local_id, "shared_id": folder.id, "name": folder.name }),
        key,
        notice: true,
        ..NewRequest::default()
    }));
}

impl State {
    pub(super) fn request_link(&self, request: &Request) -> WfResult<Link> {
        let invite = opt_arg(&request.detail, "invite");
        let offer = self
            .saved
            .offers
            .iter()
            .find(|o| o.owner == request.actor && o.folder == request.target && o.invite == invite)
            .ok_or_else(|| missing("this invite is no longer available"))?;
        Ok(Link {
            owner: offer.owner.clone(),
            folder: offer.folder.clone(),
            token: offer.token.clone(),
            expires: offer.expires_ms,
        })
    }

    pub(super) fn enforce_blocks(
        &mut self,
        ctx: &Ctx,
        me: &str,
        only: Option<&str>,
    ) -> WfResult<()> {
        let hit = |peer: &str| only.is_none_or(|o| o == peer) && ctx.is_blocked(peer);
        let mut changed = false;
        let before = self.saved.offers.len();
        self.saved.offers.retain(|o| !hit(&o.owner));
        changed |= before != self.saved.offers.len();
        for join in &mut self.saved.joins {
            if join.state == "pending" && hit(&join.owner) {
                join.state = "refused".into();
                join.reason = "blocked".into();
                changed = true;
            }
        }
        for folder in self.saved.folders.values_mut() {
            if folder.owner == me {
                let before = folder.invites.len();
                folder
                    .invites
                    .retain(|i| i.peer.is_empty() || !hit(&i.peer));
                changed |= before != folder.invites.len();
                let gone: Vec<String> = folder.members.keys().filter(|p| hit(p)).cloned().collect();
                for peer in gone {
                    changed |= drop_member(ctx, folder, &peer);
                }
            } else if folder.active() && hit(&folder.owner) {
                folder.state = FolderState::Blocked;
                folder.live.peers.clear();
                changed = true;
            }
        }
        if changed {
            self.save(ctx)?;
        }
        Ok(())
    }

    pub(super) fn receive(&mut self, ctx: &Ctx, me: &str, msg: &Inbound) -> WfResult<()> {
        let env: Envelope = msg.parse()?;
        id(&env.folder)?;
        let from = msg.from.as_str();
        let key = env.folder.as_str();
        match msg.op.as_str() {
            "invite" => return self.on_invite(ctx, from, key, msg.parse()?),
            "uninvite" => {
                let invite = arg(&msg.body, "invite")?;
                self.saved
                    .offers
                    .retain(|o| !(o.owner == from && o.folder == key && o.invite == invite));
                ctx.settle_where(RequestState::Cancelled, |r| {
                    r.feature == NAME
                        && r.actor == from
                        && r.target == key
                        && opt_arg(&r.detail, "invite") == invite
                });
                return self.save(ctx);
            }
            "redeem" => return self.on_redeem(ctx, me, from, key, msg.parse()?),
            "welcome" => return self.on_welcome(ctx, me, from, &env, msg.parse()?),
            "refused" => {
                let join = arg(&msg.body, "join")?;
                let reason = match opt_arg(&msg.body, "reason") {
                    r @ ("invalid" | "expired" | "full" | "member") => r,
                    _ => "invalid",
                };
                if let Some(j) = self.saved.joins.iter_mut().find(|j| {
                    j.id == join && j.owner == from && j.folder == key && j.state == "pending"
                }) {
                    j.state = "refused".into();
                    j.reason = reason.into();
                    self.save(ctx)?;
                }
                return Ok(());
            }
            "decline" => {
                let invite = arg(&msg.body, "invite")?;
                if let Some(f) = self.saved.folders.get_mut(key)
                    && f.owner == me
                {
                    let before = f.invites.len();
                    f.invites.retain(|i| !(i.id == invite && i.peer == from));
                    if before != f.invites.len() {
                        self.save(ctx)?;
                    }
                }
                return Ok(());
            }
            "removed" => {
                let state = if opt_arg(&msg.body, "reason") == "closed" {
                    FolderState::Closed
                } else {
                    FolderState::Removed
                };
                if let Some(f) = self.saved.folders.get_mut(key)
                    && f.owner == from
                    && f.owner != me
                    && matches!(
                        f.state,
                        FolderState::Active | FolderState::Blocked | FolderState::Removed
                    )
                    && !(f.state == FolderState::Removed && state == FolderState::Removed)
                    && f.members
                        .get(me)
                        .is_some_and(|m| m.membership == env.membership)
                {
                    f.state = state;
                    f.live.peers.clear();
                    notice(
                        ctx,
                        from,
                        f,
                        "sync_removed",
                        &format!("You are no longer in {}", f.name),
                        &env.membership,
                    );
                    self.save(ctx)?;
                }
                return Ok(());
            }
            _ => {}
        }

        // Everything below requires a current membership.
        let membership = env.membership.as_str();
        id(membership)?;
        let allowed = self
            .saved
            .folders
            .get(key)
            .is_some_and(|f| f.linked_to(me, from, membership));
        if !allowed {
            if msg.op == "head" {
                self.disown(ctx, me, from, key, membership);
            }
            return Err(denied("sender is not a member of this folder"));
        }
        match msg.op.as_str() {
            "leave" => {
                let f = self.owned(key, me)?;
                if let Some(m) = f.members.remove(from) {
                    f.epoch += 1;
                    f.live.peers.remove(from);
                    broadcast_roster(ctx, f);
                    notice(
                        ctx,
                        from,
                        f,
                        "sync_left",
                        &format!("A member left {}", f.name),
                        &m.membership,
                    );
                    self.save(ctx)?;
                }
                Ok(())
            }
            "roster" => {
                let r: RosterMsg = msg.parse()?;
                let f = self.get_mut(key)?;
                if f.owner == me || r.epoch <= f.epoch {
                    return Ok(());
                }
                apply_roster(f, me, membership, r)?;
                mirror_folder(ctx, f);
                self.save(ctx)
            }
            "head" => {
                let h: HeadMsg = msg.parse()?;
                let mono = ctx.mono();
                let f = self.get_mut(key)?;
                if f.owner == me && h.epoch < f.epoch {
                    let p = f.live.peers.entry(from.to_owned()).or_default();
                    if p.roster.is_none_or(|at| mono.saturating_sub(at) >= GAP_MS) {
                        p.roster = Some(mono);
                        once(ctx, from, "roster", roster(f, membership));
                    }
                }
                if !h.reply {
                    head(ctx, f, from, membership, true);
                }
                if h.summary == f.summary()? {
                    synced(ctx, f);
                    if f.root.is_empty() {
                        super::set_error(ctx, f, String::new());
                    }
                    return Ok(());
                }
                let p = f.live.peers.entry(from.to_owned()).or_default();
                if p.served.is_some_and(|at| mono.saturating_sub(at) < 200) {
                    // Too soon; ask again shortly so the change is not lost.
                    p.due = true;
                    return Ok(());
                }
                p.served = Some(mono);
                let entries: Vec<(&str, &str, Vec<&str>)> = f
                    .index
                    .docs
                    .iter()
                    .map(|(path, d)| {
                        let mut extra: Vec<&str> = f
                            .index
                            .conflicts
                            .iter()
                            .filter(|c| c.remote.path == *path)
                            .map(|c| c.remote_id.as_str())
                            .collect();
                        extra.extend(f.live.ignored.get(path).map(String::as_str));
                        (path.as_str(), d.id.as_str(), extra)
                    })
                    .chain(
                        f.live
                            .ignored
                            .iter()
                            .filter(|(path, _)| !f.index.docs.contains_key(*path))
                            .map(|(path, rev)| (path.as_str(), rev.as_str(), Vec::new())),
                    )
                    .take(MAX_ENTRIES)
                    .collect();
                once(
                    ctx,
                    from,
                    "index",
                    json!({ "folder": key, "membership": membership, "entries": entries }),
                );
                Ok(())
            }
            "index" => {
                let m: IndexMsg = msg.parse()?;
                if m.entries.len() > MAX_ENTRIES
                    || m.entries.iter().any(|e| e.2.len() > MAX_CONFLICTS + 1)
                {
                    return Err(invalid("index too large"));
                }
                let theirs: BTreeSet<&str> = m
                    .entries
                    .iter()
                    .flat_map(|(_, rev, extra)| std::iter::once(rev).chain(extra))
                    .map(String::as_str)
                    .collect();
                let f = self.get_mut(key)?;
                // Popped from the back, so deletions go first.
                let mut queue: Vec<&Doc> = f
                    .index
                    .docs
                    .values()
                    .filter(|d| !theirs.contains(d.id.as_str()))
                    .collect();
                queue.sort_by_key(|d| d.rev.deleted);
                let queue: Vec<String> = queue.into_iter().map(|d| d.rev.path.clone()).collect();
                let p = f.live.peers.entry(from.to_owned()).or_default();
                if p.inflight.is_some() {
                    p.again = true;
                    return Ok(());
                }
                p.queue = queue;
                send_batch(ctx, f, from, membership)
            }
            "ack" => {
                let batch = arg(&msg.body, "batch")?;
                let f = self.get_mut(key)?;
                let Some(p) = f.live.peers.get_mut(from) else {
                    return Ok(());
                };
                if p.inflight.as_ref().is_none_or(|(b, _)| b != batch) {
                    return Ok(());
                }
                p.inflight = None;
                synced(ctx, f);
                send_batch(ctx, f, from, membership)
            }
            "docs" => {
                let m: DocsMsg = msg.parse()?;
                id(&m.batch)?;
                if m.docs.is_empty() || m.docs.len() > BATCH_DOCS {
                    return Err(invalid("invalid document batch"));
                }
                let mut rest = msg.payload.as_slice();
                let mut docs = Vec::with_capacity(m.docs.len());
                let arbiter = self.get(key)?.owner == me;
                for rev in m.docs {
                    rev.validate()?;
                    if arbiter && rev.author != from {
                        return Err(denied("members may only send their own revisions"));
                    }
                    let (body, tail) = rest
                        .split_at_checked(rev.size as usize)
                        .ok_or_else(|| invalid("short document batch"))?;
                    rev.verify(body)?;
                    rest = tail;
                    docs.push((rev, body));
                }
                if !rest.is_empty() {
                    return Err(invalid("trailing document bytes"));
                }
                self.scan(ctx, me, key)?;
                let mut budget = self.budget();
                let f = self.get_mut(key)?;
                let mut failure = None;
                for (rev, body) in docs {
                    let before = f.bytes();
                    match f.apply(ctx, me, from, rev, body, budget) {
                        Ok(()) => {}
                        Err(error @ (DaemonError::Io(_) | DaemonError::Journal(_))) => {
                            failure = Some(error);
                            break;
                        }
                        Err(error) => super::set_error(ctx, f, error.to_string()),
                    }
                    budget = budget.saturating_sub(f.bytes().saturating_sub(before));
                }
                synced(ctx, f);
                self.commit(ctx, me, key)?;
                if let Some(error) = failure {
                    return Err(error);
                }
                once(
                    ctx,
                    from,
                    "ack",
                    json!({ "folder": key, "membership": membership, "batch": m.batch }),
                );
                Ok(())
            }
            "resolve" => {
                let m: ResolveMsg = msg.parse()?;
                let choice = Choice::parse(&m.choice)?;
                self.owned(key, me)?;
                self.scan(ctx, me, key)?;
                let budget = self.budget();
                let f = self.get_mut(key)?;
                let found = f
                    .index
                    .conflicts
                    .iter()
                    .find(|c| {
                        c.remote_id == m.member_revision
                            && f.index
                                .docs
                                .get(&c.remote.path)
                                .is_some_and(|d| d.id == m.owner_revision)
                    })
                    .map(|c| c.id.clone());
                match found {
                    Some(conflict) => {
                        f.settle(me, &conflict, choice, ctx.now(), false, budget)?;
                        self.commit(ctx, me, key)
                    }
                    None => {
                        f.live.peers.entry(from.to_owned()).or_default().due = true;
                        Ok(())
                    }
                }
            }
            other => Err(unknown(other)),
        }
    }

    /// Tells a peer that still believes a membership exists that it ended.
    fn disown(&self, ctx: &Ctx, me: &str, from: &str, key: &str, membership: &str) {
        let body = json!({ "folder": key, "membership": membership, "reason": "removed" });
        match self.saved.folders.get(key) {
            Some(f) if f.owner == me => {
                once(ctx, from, "removed", body);
            }
            Some(f) if f.owner == from => {
                once(ctx, from, "leave", body);
            }
            Some(_) => {}
            None => {
                if self
                    .saved
                    .joins
                    .iter()
                    .any(|j| j.folder == key && j.state == "pending")
                {
                    return;
                }
                // The role is unknown here; each reply is inert for the other role.
                once(ctx, from, "removed", body.clone());
                once(ctx, from, "leave", body);
            }
        }
    }

    fn on_invite(&mut self, ctx: &Ctx, from: &str, key: &str, m: OfferMsg) -> WfResult<()> {
        id(&m.invite)?;
        id(&m.token)?;
        let name = folder_name(&m.name)?;
        let now = ctx.now();
        if m.expires_ms <= now {
            return Err(invalid("invite expired"));
        }
        if self.saved.folders.get(key).is_some_and(Folder::active) {
            return Ok(());
        }
        let expires = m.expires_ms.min(now + MAX_INVITE_MS);
        let pending: BTreeSet<String> = ctx
            .requests()
            .into_iter()
            .filter(|r| r.feature == NAME && r.state == RequestState::Pending)
            .map(|r| format!("{}{}", r.actor, opt_arg(&r.detail, "invite")))
            .collect();
        self.saved.offers.retain(|o| {
            o.expires_ms > now && pending.contains(&format!("{}{}", o.owner, o.invite))
        });
        if self
            .saved
            .offers
            .iter()
            .any(|o| o.owner == from && o.invite == m.invite)
        {
            return Ok(());
        }
        if self.saved.offers.len() >= MAX_OFFERS
            || self.saved.offers.iter().filter(|o| o.owner == from).count() >= MAX_OFFERS_PER_PEER
        {
            return Err(denied("too many pending sync invites"));
        }
        let request = ctx.request(NewRequest {
            feature: NAME,
            kind: INVITE,
            actor: from,
            target: key,
            summary: &format!("Invitation to sync folder {name}"),
            detail: json!({
                "shared_id": key,
                "invite": m.invite,
                "name": name,
                "conflict_policy": m.policy.name(),
                "expires_ms": expires,
            }),
            ttl_ms: expires - now,
            key: &m.invite,
            notice: false,
        })?;
        if request.state == RequestState::Pending {
            self.saved.offers.push(Offer {
                owner: from.to_owned(),
                folder: key.to_owned(),
                invite: m.invite,
                token: m.token,
                expires_ms: expires,
            });
        }
        self.save(ctx)
    }

    fn on_redeem(
        &mut self,
        ctx: &Ctx,
        me: &str,
        from: &str,
        key: &str,
        m: RedeemMsg,
    ) -> WfResult<()> {
        id(&m.token)?;
        id(&m.join)?;
        let now = ctx.now();
        let refuse = |reason: &str| {
            ctx.notify(
                from,
                NAME,
                "refused",
                json!({ "folder": key, "join": m.join, "reason": reason }),
            );
            Ok(())
        };
        let Some(f) = self.saved.folders.get_mut(key).filter(|f| f.owner == me) else {
            return refuse("invalid");
        };
        let welcome = |f: &Folder, membership: &str| {
            let mut body = roster(f, membership);
            body["join"] = json!(m.join);
            ctx.send_full(
                from,
                NAME,
                "welcome",
                body,
                &[],
                &tag(key, from),
                super::super::DEFAULT_TTL_MS,
            )
            .map(drop)
        };
        if let Some(existing) = f.members.get(from) {
            if existing.join == m.join {
                return welcome(f, &existing.membership);
            }
        }
        let digest = token_digest(key, &m.token)?;
        let Some(at) = f.invites.iter().position(|i| i.digest == digest) else {
            return refuse("invalid");
        };
        let invite = &f.invites[at];
        if !invite.peer.is_empty() && invite.peer != from {
            return refuse("invalid");
        }
        if invite.expires_ms <= now {
            return refuse("expired");
        }
        // A valid invite from a peer still listed replaces a membership that
        // peer abandoned without telling us.
        if !f.members.contains_key(from) && f.members.len() >= MAX_MEMBERS {
            return refuse("full");
        }
        let backup = (f.invites.clone(), f.members.clone(), f.epoch);
        f.invites[at].uses_left = f.invites[at].uses_left.saturating_sub(1);
        if f.invites[at].uses_left == 0 {
            f.invites.remove(at);
        }
        let membership = random_id()?;
        f.members.insert(
            from.to_owned(),
            Member {
                membership: membership.clone(),
                join: m.join.clone(),
                joined_ms: now,
            },
        );
        f.epoch += 1;
        f.live.peers.remove(from);
        if let Err(error) = self.save(ctx) {
            let f = self.get_mut(key)?;
            (f.invites, f.members, f.epoch) = backup;
            return Err(error);
        }
        let f = self.get(key)?;
        welcome(f, &membership)?;
        broadcast_roster(ctx, f);
        notice(
            ctx,
            from,
            f,
            "sync_joined",
            &format!("A member joined {}", f.name),
            &membership,
        );
        Ok(())
    }

    fn on_welcome(
        &mut self,
        ctx: &Ctx,
        me: &str,
        from: &str,
        env: &Envelope,
        r: RosterMsg,
    ) -> WfResult<()> {
        id(&env.membership)?;
        id(&r.join)?;
        let key = env.folder.as_str();
        if let Some(f) = self.saved.folders.get(key)
            && f.owner == from
            && f.members
                .get(me)
                .is_some_and(|m| m.membership == env.membership)
        {
            return Ok(());
        }
        let leave = || {
            ctx.notify(
                from,
                NAME,
                "leave",
                json!({ "folder": key, "membership": env.membership }),
            );
        };
        let Some(at) = self.saved.joins.iter().position(|j| {
            j.id == r.join && j.owner == from && j.folder == key && j.state == "pending"
        }) else {
            leave();
            return Ok(());
        };
        let join = self.saved.joins[at].clone();
        let built = (|| {
            if self.saved.folders.contains_key(key) {
                return Err(invalid("folder exists"));
            }
            let mut f = new_folder(
                key.to_owned(),
                folder_name(&r.name)?,
                from.to_owned(),
                r.policy,
                join.root.clone(),
                ctx.now(),
            );
            apply_roster(&mut f, me, &env.membership, r)?;
            self.insert(ctx, f)
        })();
        match built {
            Ok(()) => self.saved.joins[at].state = "joined".into(),
            Err(error @ (DaemonError::Io(_) | DaemonError::Journal(_))) => return Err(error),
            Err(_) => {
                self.saved.joins[at].state = "refused".into();
                self.saved.joins[at].reason = "unavailable".into();
                leave();
            }
        }
        self.save(ctx)?;
        if self.saved.folders.contains_key(key) {
            self.scan(ctx, me, key)?;
        }
        Ok(())
    }
}

fn apply_roster(f: &mut Folder, me: &str, membership: &str, r: RosterMsg) -> WfResult<()> {
    if r.members.len() > MAX_MEMBERS
        || !r.members.contains_key(me)
        || r.members.keys().any(|p| !is_hex(p, 32) || *p == f.owner)
    {
        return Err(invalid("invalid member list"));
    }
    f.name = folder_name(&r.name)?;
    f.policy = r.policy;
    f.epoch = r.epoch;
    f.members = r
        .members
        .into_iter()
        .map(|(peer, joined_ms)| {
            let membership = if peer == me {
                membership.to_owned()
            } else {
                String::new()
            };
            (
                peer,
                Member {
                    membership,
                    join: String::new(),
                    joined_ms,
                },
            )
        })
        .collect();
    Ok(())
}
