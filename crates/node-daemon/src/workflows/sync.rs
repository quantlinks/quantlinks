// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Shared folders: expiring invites and document exchange between members.
//!
//! The node that creates a folder owns it. Members exchange documents with
//! the owner, which enforces membership and settles conflicts.

#[path = "sync/disk.rs"]
mod disk;
#[path = "sync/model.rs"]
mod model;
#[path = "sync/peer.rs"]
mod peer;
#[cfg(test)]
#[path = "sync/tests.rs"]
mod tests;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use net_sync::folder::{
    ConflictPolicy, MAX_DOCUMENT_BYTES, MAX_DOCUMENTS, MAX_FOLDER_BYTES, MAX_PATH_BYTES, Revision,
    validate_path,
};
use serde::Deserialize;
use serde_json::{Value, json};

use self::model::*;
use super::util::*;
use super::{Ctx, DaemonState, Feature, Inbound, Reply, Request, RequestState, unknown};
use crate::workspace::{MAX_SYNC_CONFLICTS, SyncFolderRecord, WorkspaceExtrasStore};

const NAME: &str = "sync";
const DEFAULT_INVITE_MS: u64 = 24 * 3600 * 1000;
const MIN_INVITE_MS: u64 = 1000;
const MAX_INVITE_MS: u64 = 30 * 24 * 3600 * 1000;
const SCAN_MS: u64 = 2000;
const RESYNC_MS: u64 = 5_000;
const RESOLVE_RETRY_MS: u64 = 1_000;
const MANAGED: &str = "managed";

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    if !ctx.supports(crate::role::Surface::SiteBackend) {
        return Ok(Vec::new());
    }
    let mut saved: Saved = match ctx.load(NAME) {
        Ok(saved) => saved,
        Err(error) => {
            ctx.log("error", &format!("sync folders disabled: {error}"));
            return Ok(Vec::new());
        }
    };
    for folder in saved.folders.values_mut() {
        let loaded = ctx.get_blob(&area(&folder.id), "index").and_then(|bytes| {
            bytes.map_or_else(
                || Ok(Index::default()),
                |b| serde_json::from_slice(&b).map_err(|_| storage("corrupt index")),
            )
        });
        match loaded {
            Ok(index) => folder.index = index,
            Err(error) => {
                ctx.log("error", &format!("sync folders disabled: {error}"));
                return Ok(Vec::new());
            }
        }
    }
    Ok(vec![Arc::new(SyncFolders {
        state: Mutex::new(State {
            saved,
            maintained: None,
        }),
    })])
}

struct SyncFolders {
    state: Mutex<State>,
}

struct State {
    saved: Saved,
    maintained: Option<u64>,
}

fn extras<T>(
    ctx: &Ctx,
    change: impl FnOnce(&mut WorkspaceExtrasStore) -> WfResult<T>,
) -> WfResult<T> {
    let mut guard = locked(&ctx.daemon.extras);
    let mut next = guard.clone();
    let out = change(&mut next)?;
    if next != *guard {
        if let Some(dir) = &ctx.daemon.state_dir {
            next.save(dir)?;
        }
        *guard = next;
        ctx.changed();
    }
    Ok(out)
}

fn me(ctx: &Ctx) -> WfResult<String> {
    let me = ctx.me();
    if me.is_empty() {
        Err(unavailable("this node has no identity key"))
    } else {
        Ok(me)
    }
}

fn folder_name(raw: &str) -> WfResult<String> {
    crate::workspace::validate_display_name(raw, true)
        .map_err(|_| invalid("folder name is required and must be at most 64 bytes"))
}

fn tag(folder: &str, peer: &str) -> String {
    format!("sync:{folder}:{peer}")
}

fn invite_link(owner: &str, folder: &str, token: &str, expires: u64) -> String {
    format!("p2p://sync/{owner}/{folder}/{token}?expires={expires}")
}

struct Link {
    owner: String,
    folder: String,
    token: String,
    expires: u64,
}

fn parse_link(raw: &str) -> WfResult<Link> {
    let bad = || invalid("this is not a valid sync invite link");
    let raw = raw.trim();
    if raw.len() > 256 {
        return Err(bad());
    }
    let rest = raw.strip_prefix("p2p://sync/").ok_or_else(bad)?;
    let (path, query) = rest.split_once('?').ok_or_else(bad)?;
    let expires = query
        .strip_prefix("expires=")
        .filter(|v| !v.is_empty() && v.bytes().all(|c| c.is_ascii_digit()))
        .and_then(|v| v.parse::<u64>().ok())
        .ok_or_else(bad)?;
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        [owner, folder, token] if parts.iter().all(|p| is_hex(p, 32)) => Ok(Link {
            owner: (*owner).into(),
            folder: (*folder).into(),
            token: (*token).into(),
            expires,
        }),
        _ => Err(bad()),
    }
}

fn token_digest(folder: &str, token: &str) -> WfResult<String> {
    digest_hex(format!("quantlinks.sync.invite.v2:{folder}:{token}").as_bytes())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateArgs {
    name: String,
    #[serde(default)]
    local_path: String,
    #[serde(default)]
    conflict_policy: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct InviteArgs {
    folder: String,
    #[serde(default)]
    peer: String,
    ttl_ms: Option<u64>,
    max_uses: Option<u32>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinArgs {
    #[serde(default)]
    link: String,
    #[serde(default)]
    request: String,
    #[serde(default)]
    local_path: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WriteArgs {
    folder: String,
    path: String,
    text: Option<String>,
    base: Option<String>,
}

fn rev_view(rev: &Revision, id: &str) -> Value {
    json!({
        "path": rev.path,
        "revision": id,
        "author": rev.author,
        "size": rev.size,
        "digest": rev.digest,
        "deleted": rev.deleted,
        "modified_ms": rev.modified_ms,
    })
}

fn settled_view(folder: &Folder, s: &Settled) -> Value {
    json!({
        "id": s.id,
        "folder": folder.local_id,
        "path": s.path,
        "resolution": s.resolution,
        "automatic": s.automatic,
        "kept_author": s.kept_author,
        "dropped_author": s.dropped_author,
        "copy_path": s.copy_path,
        "resolved_ms": s.resolved_ms,
    })
}

fn conflict_view(folder: &Folder, c: &Conflict) -> Value {
    let held = folder.index.docs.get(&c.remote.path);
    json!({
        "id": c.id,
        "folder": folder.local_id,
        "folder_name": folder.name,
        "path": c.remote.path,
        "created_ms": c.created_ms,
        "local": held.map(|d| rev_view(&d.rev, &d.id)),
        "remote": rev_view(&c.remote, &c.remote_id),
    })
}

fn invite_view(i: &Invite) -> Value {
    json!({
        "id": i.id,
        "peer": i.peer,
        "created_ms": i.created_ms,
        "expires_ms": i.expires_ms,
        "uses_left": i.uses_left,
    })
}

fn join_view(j: &Join) -> Value {
    json!({
        "id": j.id,
        "shared_id": j.folder,
        "owner": j.owner,
        "state": j.state,
        "reason": j.reason,
        "created_ms": j.created_ms,
        "expires_ms": j.expires_ms,
    })
}

fn limits() -> Value {
    json!({
        "max_document_bytes": MAX_DOCUMENT_BYTES,
        "max_documents": MAX_DOCUMENTS,
        "max_folder_bytes": MAX_FOLDER_BYTES,
        "max_path_bytes": MAX_PATH_BYTES,
        "max_members": MAX_MEMBERS,
        "max_invites": MAX_INVITES,
        "default_invite_ttl_ms": DEFAULT_INVITE_MS,
        "min_invite_ttl_ms": MIN_INVITE_MS,
        "max_invite_ttl_ms": MAX_INVITE_MS,
        "conflict_policies": ["prompt", "prefer-local", "prefer-remote"],
    })
}

fn summary(folder: &Folder, me: &str) -> Value {
    json!({
        "id": folder.local_id,
        "shared_id": folder.id,
        "name": folder.name,
        "owner": folder.owner,
        "role": if folder.owner == me { "owner" } else { "member" },
        "state": folder.state,
        "conflict_policy": folder.policy.name(),
        "storage": if folder.root.is_empty() { MANAGED } else { "directory" },
        "local_path": folder.root,
        "member_count": folder.members.len() + 1,
        "document_count": folder.live_count(),
        "total_bytes": folder.bytes(),
        "conflict_count": folder.index.conflicts.len(),
        "created_ms": folder.created_ms,
        "last_synced_ms": folder.last_synced_ms,
        "error": folder.live.error,
    })
}

fn detail(ctx: &Ctx, folder: &Folder, me: &str) -> Value {
    let now = ctx.now();
    let mut view = summary(folder, me);
    let mut members = vec![json!({
        "peer": folder.owner,
        "role": "owner",
        "joined_ms": 0,
        "online": folder.owner == me || ctx.online(&folder.owner),
        "blocked": ctx.is_blocked(&folder.owner),
    })];
    members.extend(folder.members.iter().map(|(peer, m)| {
        json!({
            "peer": peer,
            "role": "member",
            "joined_ms": m.joined_ms,
            "online": peer == me || ctx.online(peer),
            "blocked": ctx.is_blocked(peer),
        })
    }));
    view["members"] = json!(members);
    view["invites"] = folder
        .invites
        .iter()
        .filter(|i| i.expires_ms > now)
        .map(invite_view)
        .collect();
    view["skipped"] = folder
        .live
        .skipped
        .iter()
        .map(|(path, reason)| json!({ "path": path, "reason": reason }))
        .collect();
    view
}

impl State {
    fn save(&self, ctx: &Ctx) -> WfResult<()> {
        ctx.save(NAME, &self.saved)
    }

    fn key(&self, id: &str) -> WfResult<String> {
        self.saved
            .folders
            .values()
            .find(|f| f.local_id == id || f.id == id)
            .map(|f| f.id.clone())
            .ok_or_else(|| missing("sync folder not found"))
    }

    fn get(&self, id: &str) -> WfResult<&Folder> {
        let key = self.key(id)?;
        self.saved
            .folders
            .get(&key)
            .ok_or_else(|| missing("sync folder not found"))
    }

    fn get_mut(&mut self, id: &str) -> WfResult<&mut Folder> {
        let key = self.key(id)?;
        self.saved
            .folders
            .get_mut(&key)
            .ok_or_else(|| missing("sync folder not found"))
    }

    fn owned(&mut self, id: &str, me: &str) -> WfResult<&mut Folder> {
        let folder = self.get_mut(id)?;
        if folder.owner != me {
            return Err(denied("only the folder owner can do this"));
        }
        Ok(folder)
    }

    fn budget(&self) -> u64 {
        let used: u64 = self.saved.folders.values().map(Folder::bytes).sum();
        MAX_TOTAL_BYTES.saturating_sub(used)
    }

    fn bind(&self, ctx: &Ctx, raw: &str) -> WfResult<String> {
        if raw.trim().is_empty() {
            return Ok(String::new());
        }
        let mut protected: Vec<PathBuf> = ctx.daemon.state_dir.iter().cloned().collect();
        if let Some(location) = ctx.config()?.store_forward.location {
            protected.push(PathBuf::from(location));
        }
        protected.extend(
            self.saved
                .folders
                .values()
                .filter(|f| !f.root.is_empty())
                .map(|f| PathBuf::from(&f.root)),
        );
        protected.extend(
            self.saved
                .joins
                .iter()
                .filter(|j| j.state == "pending" && !j.root.is_empty())
                .map(|j| PathBuf::from(&j.root)),
        );
        let root = disk::bind(raw, &protected)?;
        disk::walk(&root)?;
        Ok(root.to_string_lossy().into_owned())
    }

    /// Aligns folders with the workspace records.
    fn reconcile(&mut self, ctx: &Ctx, me: &str) -> WfResult<()> {
        let records: Vec<SyncFolderRecord> = locked(&ctx.daemon.extras).sync_folders().to_vec();
        let gone: Vec<String> = self
            .saved
            .folders
            .values()
            .filter(|f| !records.iter().any(|r| r.id == f.local_id))
            .map(|f| f.id.clone())
            .collect();
        for key in gone {
            self.discard(ctx, me, &key)?;
        }
        let mut adopted = false;
        for record in records {
            if self.saved.folders.values().any(|f| f.local_id == record.id) {
                continue;
            }
            let id = random_id()?;
            self.saved.folders.insert(
                id.clone(),
                Folder {
                    id,
                    local_id: record.id,
                    name: record.name,
                    owner: me.to_owned(),
                    policy: ConflictPolicy::parse(&record.conflict_policy).unwrap_or_default(),
                    state: FolderState::Active,
                    root: String::new(),
                    epoch: 1,
                    members: Default::default(),
                    invites: Vec::new(),
                    created_ms: record.created_at_ms,
                    last_synced_ms: 0,
                    index: Index::default(),
                    live: Live::default(),
                },
            );
            adopted = true;
        }
        if adopted {
            self.save(ctx)?;
        }
        Ok(())
    }

    fn insert(&mut self, ctx: &Ctx, mut folder: Folder) -> WfResult<()> {
        let path = if folder.root.is_empty() {
            MANAGED
        } else {
            &folder.root
        };
        let (local_id, _) = extras(ctx, |x| {
            x.add_sync_folder(&folder.name, path, folder.policy.name(), folder.created_ms)
        })?;
        folder.local_id = local_id.clone();
        let id = folder.id.clone();
        self.saved.folders.insert(id.clone(), folder);
        if let Err(error) = self.save(ctx) {
            self.saved.folders.remove(&id);
            drop(extras(ctx, |x| Ok(x.delete_sync_folder(&local_id))));
            return Err(error);
        }
        Ok(())
    }

    /// Leaves or deletes a folder and forgets its local state.
    fn discard(&mut self, ctx: &Ctx, me: &str, key: &str) -> WfResult<()> {
        let Some(folder) = self.saved.folders.remove(key) else {
            return Ok(());
        };
        if let Err(error) = self.save(ctx) {
            self.saved.folders.insert(key.to_owned(), folder);
            return Err(error);
        }
        ctx.withdraw_where(|e| e.tag.starts_with(&format!("sync:{key}:")));
        if folder.owner == me {
            for (peer, m) in &folder.members {
                peer::tell_removed(ctx, peer, key, &m.membership, "closed");
            }
        } else if let Some(m) = folder.members.get(me)
            && matches!(folder.state, FolderState::Active | FolderState::Blocked)
            && !ctx.is_blocked(&folder.owner)
        {
            ctx.notify(
                &folder.owner,
                NAME,
                "leave",
                json!({ "folder": key, "membership": m.membership }),
            );
        }
        folder.purge(ctx);
        extras(ctx, |x| Ok(x.delete_sync_folder(&folder.local_id)))?;
        Ok(())
    }

    /// Persists changes, updates the bound directory, and wakes peers.
    fn commit(&mut self, ctx: &Ctx, me: &str, key: &str) -> WfResult<()> {
        let Some(folder) = self.saved.folders.get_mut(key) else {
            return Ok(());
        };
        if folder.live.dirty && !folder.root.is_empty() && folder.active() {
            materialize(ctx, folder);
        }
        if folder.live.dirty {
            mirror(ctx, folder);
        }
        folder.flush(ctx)?;
        if std::mem::take(&mut folder.live.touched) {
            folder.wake(me);
        }
        Ok(())
    }

    fn scan(&mut self, ctx: &Ctx, me: &str, key: &str) -> WfResult<()> {
        let mut budget = self.budget();
        let folder = self.get_mut(key)?;
        if folder.root.is_empty() || !folder.active() {
            return Ok(());
        }
        folder.live.scanned = Some(ctx.mono());
        let root = PathBuf::from(&folder.root);
        let walk = match disk::walk(&root) {
            Ok(walk) => walk,
            Err(error) => {
                set_error(ctx, folder, error.to_string());
                return Ok(());
            }
        };
        set_error(ctx, folder, String::new());
        let mut skipped: Vec<(String, String)> = walk
            .skipped
            .iter()
            .map(|(p, r)| (p.clone(), (*r).to_owned()))
            .collect();
        let mut note = |path: &str, reason: String| {
            if skipped.len() < 32 {
                skipped.push((path.to_owned(), reason));
            }
        };
        folder.live.stamps.retain(|p, _| walk.files.contains_key(p));
        for (path, stamp) in &walk.files {
            let seen = folder
                .index
                .docs
                .get(path)
                .map(|d| d.disk.clone())
                .unwrap_or_default();
            if let Some((old, digest)) = folder.live.stamps.get(path)
                && old == stamp
                && *digest == seen
            {
                continue;
            }
            let body = match disk::read(&root, path) {
                Ok(Some(body)) => body,
                Ok(None) => continue,
                Err(error) => {
                    note(path, error.to_string());
                    continue;
                }
            };
            let (digest, size) = net_sync::folder::content_digest(&body)?;
            if digest != seen {
                if let Err(error) = disk_edit(ctx, folder, me, path, Some(&body), budget) {
                    note(path, error.to_string());
                    continue;
                }
                budget = budget.saturating_sub(size);
                if let Some(doc) = folder.index.docs.get_mut(path) {
                    doc.disk = digest.clone();
                    folder.live.dirty = true;
                }
            }
            folder.live.stamps.insert(path.clone(), (*stamp, digest));
        }
        let vanished: Vec<String> = folder
            .index
            .docs
            .iter()
            .filter(|(p, d)| {
                !d.disk.is_empty() && !walk.files.contains_key(*p) && !walk.is_unknown(p)
            })
            .map(|(p, _)| p.clone())
            .collect();
        if !vanished.is_empty() {
            // A directory that disappeared mid-walk must not delete everything.
            if let Err(error) = disk::check_root(&root) {
                set_error(ctx, folder, error.to_string());
                return self.commit(ctx, me, key);
            }
        }
        for path in vanished {
            if !matches!(disk::read(&root, &path), Ok(None)) {
                continue;
            }
            match disk_edit(ctx, folder, me, &path, None, budget) {
                Ok(_) => {
                    if let Some(doc) = folder.index.docs.get_mut(&path) {
                        doc.disk.clear();
                        folder.live.dirty = true;
                    }
                }
                Err(error) => note(&path, error.to_string()),
            }
        }
        if folder.live.skipped != skipped {
            folder.live.skipped = skipped;
            ctx.changed();
        }
        materialize(ctx, folder);
        self.commit(ctx, me, key)
    }

    fn start_join(&mut self, ctx: &Ctx, me: &str, link: Link, local_path: &str) -> WfResult<Value> {
        let now = ctx.now();
        let owner = ctx.target(&link.owner)?;
        if link.expires <= now {
            return Err(invalid("this invite has expired"));
        }
        if ctx.peer_support(&owner) == super::Support::Unsupported {
            return Err(unavailable(
                "this peer runs an older version that does not support this feature",
            ));
        }
        if let Some(existing) = self.saved.folders.get(&link.folder) {
            if existing.owner == me || existing.active() {
                return Err(invalid("this node is already in that folder"));
            }
            return Err(invalid(
                "delete the old copy of this folder before joining again",
            ));
        }
        if let Some(join) = self
            .saved
            .joins
            .iter()
            .find(|j| j.folder == link.folder && j.state == "pending")
        {
            return Ok(join_view(join));
        }
        let pending = self
            .saved
            .joins
            .iter()
            .filter(|j| j.state == "pending")
            .count();
        if self.saved.folders.len() + pending >= crate::workspace::MAX_SYNC_FOLDERS {
            return Err(invalid("sync folder limit reached"));
        }
        let root = self.bind(ctx, local_path)?;
        let expires = link.expires.min(now + MAX_INVITE_MS);
        let join = Join {
            id: random_id()?,
            folder: link.folder.clone(),
            owner: owner.clone(),
            root,
            state: "pending".into(),
            reason: String::new(),
            created_ms: now,
            expires_ms: expires,
        };
        ctx.send_full(
            &owner,
            NAME,
            "redeem",
            json!({ "folder": link.folder, "token": link.token, "join": join.id }),
            &[],
            &format!("syncjoin:{}", join.id),
            expires - now,
        )?;
        let view = join_view(&join);
        self.saved.joins.push(join);
        while self.saved.joins.len() > MAX_JOINS {
            let Some(i) = self.saved.joins.iter().position(|j| j.state != "pending") else {
                break;
            };
            self.saved.joins.remove(i);
        }
        self.save(ctx)?;
        ctx.settle_where(RequestState::Accepted, |r| {
            r.feature == NAME && r.target == link.folder && r.actor == owner
        });
        Ok(view)
    }

    fn resolve(&mut self, ctx: &Ctx, me: &str, id: &str, choice: Choice) -> WfResult<Value> {
        let budget = self.budget();
        let key = self
            .saved
            .folders
            .values()
            .find(|f| f.index.conflicts.iter().any(|c| c.id == id))
            .map(|f| f.id.clone())
            .ok_or_else(|| missing("conflict not found"))?;
        self.scan(ctx, me, &key)?;
        let folder = self.get_mut(&key)?;
        folder.require_active()?;
        if folder.owner == me {
            let settled = folder.settle(me, id, choice, ctx.now(), false, budget)?;
            let mut view = settled_view(folder, &settled);
            view["state"] = json!("resolved");
            self.commit(ctx, me, &key)?;
            return Ok(view);
        }
        folder.live.resolves.insert(id.to_owned(), (choice, None));
        let local_id = folder.local_id.clone();
        self.send_member_resolve(ctx, me, &key, id, choice)?;
        Ok(json!({ "id": id, "folder": local_id, "state": "requested" }))
    }

    /// Asks the owner to settle one held conflict. Members retry until it clears.
    fn send_member_resolve(
        &mut self,
        ctx: &Ctx,
        me: &str,
        key: &str,
        id: &str,
        choice: Choice,
    ) -> WfResult<()> {
        let folder = self.get(key)?;
        let c = folder
            .index
            .conflicts
            .iter()
            .find(|c| c.id == id)
            .ok_or_else(|| missing("conflict not found"))?;
        let held = folder
            .index
            .docs
            .get(&c.remote.path)
            .ok_or_else(|| missing("document not found"))?;
        let membership = folder
            .members
            .get(me)
            .map(|m| m.membership.clone())
            .unwrap_or_default();
        let owner = ctx.live_target(&folder.owner)?;
        // Sides are named from the owner's point of view on the wire.
        let side = match choice {
            Choice::Local => Choice::Remote,
            Choice::Remote => Choice::Local,
            Choice::Both => Choice::Both,
        };
        ctx.send_once(
            &owner,
            NAME,
            "resolve",
            json!({
                "folder": key,
                "membership": membership,
                "owner_revision": c.remote_id,
                "member_revision": held.id,
                "choice": side.name(),
            }),
            &[],
        )?;
        if let Some(entry) = self.get_mut(key)?.live.resolves.get_mut(id) {
            entry.1 = Some(ctx.mono());
        }
        Ok(())
    }

    /// Resends member conflict resolutions the owner has not settled yet.
    fn retry_resolves(&mut self, ctx: &Ctx, me: &str) {
        let now = ctx.mono();
        let keys: Vec<String> = self.saved.folders.keys().cloned().collect();
        for key in keys {
            let pending = {
                let Ok(folder) = self.get_mut(&key) else {
                    continue;
                };
                if folder.owner == me {
                    folder.live.resolves.clear();
                    continue;
                }
                folder
                    .live
                    .resolves
                    .retain(|id, _| folder.index.conflicts.iter().any(|c| c.id == *id));
                folder
                    .live
                    .resolves
                    .iter()
                    .filter(|(_, (_, sent))| {
                        sent.is_none_or(|at| now.saturating_sub(at) >= RESOLVE_RETRY_MS)
                    })
                    .map(|(id, (choice, _))| (id.clone(), *choice))
                    .collect::<Vec<_>>()
            };
            for (id, choice) in pending {
                drop(self.send_member_resolve(ctx, me, &key, &id, choice));
                if let Ok(folder) = self.get_mut(&key)
                    && let Some(entry) = folder.live.resolves.get_mut(&id)
                    && entry
                        .1
                        .is_none_or(|at| now.saturating_sub(at) >= RESOLVE_RETRY_MS)
                {
                    entry.1 = Some(now);
                }
            }
        }
    }
}

fn disk_edit(
    ctx: &Ctx,
    folder: &mut Folder,
    me: &str,
    path: &str,
    body: Option<&[u8]>,
    budget: u64,
) -> WfResult<()> {
    if folder
        .index
        .docs
        .get(path)
        .is_some_and(|d| d.disk != d.rev.digest)
    {
        folder.edit_unseen(ctx, me, path, body, budget)
    } else {
        folder.edit(ctx, me, path, body, budget).map(drop)
    }
}

fn set_error(ctx: &Ctx, folder: &mut Folder, error: String) {
    if folder.live.error != error {
        folder.live.error = error;
        ctx.changed();
    }
}

fn disk_digest(root: &std::path::Path, path: &str) -> WfResult<String> {
    match disk::read(root, path)? {
        Some(bytes) => Ok(net_sync::folder::content_digest(&bytes)?.0),
        None => Ok(String::new()),
    }
}

/// Brings the bound directory in line with the index, never overwriting a
/// file that changed since it was last scanned.
fn materialize(ctx: &Ctx, folder: &mut Folder) {
    let root = PathBuf::from(&folder.root);
    if let Err(error) = disk::check_root(&root) {
        set_error(ctx, folder, error.to_string());
        return;
    }
    let mut pending: Vec<String> = folder
        .index
        .docs
        .iter()
        .filter(|(_, d)| d.disk != d.rev.digest)
        .map(|(p, _)| p.clone())
        .collect();
    // Deletions first so a replaced name is free.
    pending.sort_by_key(|p| !folder.index.docs[p].rev.deleted);
    for path in pending {
        let doc = folder.index.docs[&path].clone();
        let result = (|| -> WfResult<bool> {
            let now = disk_digest(&root, &path)?;
            if !now.is_empty() && !disk::exact(&root, &path) {
                return Err(denied("another file has an equivalent name"));
            }
            if now == doc.rev.digest {
                return Ok(true);
            }
            if now != doc.disk {
                return Ok(false);
            }
            if doc.rev.deleted {
                disk::remove(&root, &path)?;
            } else {
                disk::write(&root, &path, &content(ctx, &folder.id, &doc.rev)?)?;
            }
            Ok(true)
        })();
        match result {
            Ok(true) => {
                if let Some(d) = folder.index.docs.get_mut(&path) {
                    d.disk = doc.rev.digest;
                    folder.live.dirty = true;
                }
                folder.live.stamps.remove(&path);
            }
            Ok(false) => {
                folder.live.stamps.remove(&path);
            }
            Err(error) => {
                let reason = error.to_string();
                if folder.live.skipped.len() < 32
                    && !folder.live.skipped.iter().any(|(p, _)| *p == path)
                {
                    folder.live.skipped.push((path, reason));
                }
            }
        }
    }
}

/// Reflects conflicts in the workspace records.
fn mirror(ctx: &Ctx, folder: &mut Folder) {
    let now = ctx.now();
    let local = folder.local_id.clone();
    let index = &mut folder.index;
    let result = extras(ctx, |x| {
        for s in &mut index.history {
            if !s.record.is_empty() {
                drop(x.resolve_conflict(&s.record, &s.resolution));
                s.record.clear();
            }
        }
        for c in &mut index.conflicts {
            if c.record.is_empty() {
                if x.sync_conflicts().len() >= MAX_SYNC_CONFLICTS {
                    x.prune_resolved_conflicts();
                }
                let detail = format!("Edited concurrently by {}", c.remote.author);
                if let Ok(id) = x.record_conflict(&local, &c.remote.path, &detail, now) {
                    c.record = id;
                }
            }
        }
        Ok(())
    });
    if let Err(error) = result {
        ctx.log("warn", &format!("cannot record sync conflicts: {error}"));
    }
}

fn mirror_folder(ctx: &Ctx, folder: &Folder) {
    drop(extras(ctx, |x| {
        x.update_sync_folder(
            &folder.local_id,
            folder.policy.name(),
            folder.last_synced_ms,
        );
        Ok(())
    }));
}

fn new_folder(
    id: String,
    name: String,
    owner: String,
    policy: ConflictPolicy,
    root: String,
    now: u64,
) -> Folder {
    Folder {
        id,
        local_id: String::new(),
        name,
        owner,
        policy,
        state: FolderState::Active,
        root,
        epoch: 1,
        members: Default::default(),
        invites: Vec::new(),
        created_ms: now,
        last_synced_ms: 0,
        index: Index::default(),
        live: Live::default(),
    }
}

impl SyncFolders {
    fn run(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let me = me(ctx)?;
        let mut guard = locked(&self.state);
        let st = &mut *guard;
        st.reconcile(ctx, &me)?;
        let now = ctx.now();
        let value = match op {
            "status" => json!({ "available": true, "limits": limits() }),
            "list" => json!({
                "folders": st.saved.folders.values().map(|f| summary(f, &me)).collect::<Vec<_>>(),
                "joins": st.saved.joins.iter().rev().map(join_view).collect::<Vec<_>>(),
                "limits": limits(),
            }),
            "get" => detail(ctx, st.get(arg(&args, "folder")?)?, &me),
            "create" => {
                let a: CreateArgs = parse(args)?;
                let name = folder_name(&a.name)?;
                let policy = ConflictPolicy::parse(&a.conflict_policy)?;
                let root = st.bind(ctx, &a.local_path)?;
                let id = random_id()?;
                st.insert(
                    ctx,
                    new_folder(id.clone(), name, me.clone(), policy, root, now),
                )?;
                st.scan(ctx, &me, &id)?;
                detail(ctx, st.get(&id)?, &me)
            }
            "bind" => {
                let key = st.key(arg(&args, "folder")?)?;
                let folder = st.get(&key)?;
                folder.require_active()?;
                if !folder.root.is_empty() {
                    return Err(invalid("this folder is already bound to a directory"));
                }
                let root = st.bind(ctx, arg(&args, "local_path")?)?;
                if root.is_empty() {
                    return Err(invalid("local_path is required"));
                }
                let folder = st.get_mut(&key)?;
                folder.root = root;
                folder.live.dirty = true;
                st.save(ctx)?;
                st.scan(ctx, &me, &key)?;
                detail(ctx, st.get(&key)?, &me)
            }
            "set_policy" => {
                let policy = ConflictPolicy::parse(arg(&args, "conflict_policy")?)?;
                let key = st.key(arg(&args, "folder")?)?;
                let budget = st.budget();
                let folder = st.owned(&key, &me)?;
                folder.policy = policy;
                folder.epoch += 1;
                let choice = match policy {
                    ConflictPolicy::Prompt => None,
                    ConflictPolicy::PreferLocal => Some(Choice::Local),
                    ConflictPolicy::PreferRemote => Some(Choice::Remote),
                };
                if let Some(choice) = choice {
                    let open: Vec<String> = folder
                        .index
                        .conflicts
                        .iter()
                        .map(|c| c.id.clone())
                        .collect();
                    for id in open {
                        drop(folder.settle(&me, &id, choice, now, true, budget));
                    }
                }
                peer::broadcast_roster(ctx, folder);
                mirror_folder(ctx, folder);
                st.save(ctx)?;
                st.commit(ctx, &me, &key)?;
                detail(ctx, st.get(&key)?, &me)
            }
            "invite" => {
                let a: InviteArgs = parse(args)?;
                let ttl = a.ttl_ms.unwrap_or(DEFAULT_INVITE_MS);
                if !(MIN_INVITE_MS..=MAX_INVITE_MS).contains(&ttl) {
                    return Err(invalid(
                        "invite lifetime must be between 1 second and 30 days",
                    ));
                }
                let uses = a.max_uses.unwrap_or(1);
                if uses == 0 || uses as usize > MAX_MEMBERS {
                    return Err(invalid("max_uses must be between 1 and 16"));
                }
                let target = if a.peer.is_empty() {
                    String::new()
                } else {
                    ctx.target(&a.peer)?
                };
                if !target.is_empty() {
                    if uses != 1 {
                        return Err(invalid("an invite for one peer can be used once"));
                    }
                    if ctx.peer_support(&target) == super::Support::Unsupported {
                        ctx.live_target(&target)?;
                    }
                }
                let folder = st.owned(&a.folder, &me)?;
                if folder.members.contains_key(&target) {
                    return Err(invalid("this peer is already a member"));
                }
                if folder.members.len() >= MAX_MEMBERS {
                    return Err(invalid("this folder has no room for more members"));
                }
                folder.invites.retain(|i| i.expires_ms > now);
                if folder.invites.len() >= MAX_INVITES {
                    return Err(invalid("too many open invites for this folder"));
                }
                let token = random_id()?;
                let invite = Invite {
                    id: random_id()?,
                    digest: token_digest(&folder.id, &token)?,
                    peer: target.clone(),
                    created_ms: now,
                    expires_ms: now + ttl,
                    uses_left: uses,
                };
                folder.invites.push(invite.clone());
                let (key, name, policy) = (folder.id.clone(), folder.name.clone(), folder.policy);
                st.save(ctx)?;
                let mut view = invite_view(&invite);
                if target.is_empty() {
                    view["link"] = json!(invite_link(&me, &key, &token, invite.expires_ms));
                } else if let Err(error) = ctx.send_full(
                    &target,
                    NAME,
                    "invite",
                    json!({
                        "folder": key, "invite": invite.id, "token": token,
                        "name": name, "policy": policy, "expires_ms": invite.expires_ms,
                    }),
                    &[],
                    &format!("{}:{}", tag(&key, &target), invite.id),
                    ttl,
                ) {
                    st.get_mut(&key)?.invites.retain(|i| i.id != invite.id);
                    st.save(ctx)?;
                    return Err(error);
                }
                view
            }
            "revoke_invite" => {
                let id = arg(&args, "invite")?;
                let folder = st.owned(arg(&args, "folder")?, &me)?;
                let at = folder
                    .invites
                    .iter()
                    .position(|i| i.id == id)
                    .ok_or_else(|| missing("invite not found"))?;
                let invite = folder.invites.remove(at);
                if !invite.peer.is_empty() {
                    ctx.withdraw(&format!("{}:{}", tag(&folder.id, &invite.peer), invite.id));
                    ctx.notify(
                        &invite.peer,
                        NAME,
                        "uninvite",
                        json!({ "folder": folder.id, "invite": invite.id }),
                    );
                }
                st.save(ctx)?;
                json!({ "revoked": true })
            }
            "invite.preview" => {
                let link = parse_link(arg(&args, "link")?)?;
                json!({
                    "owner": link.owner,
                    "shared_id": link.folder,
                    "expires_ms": link.expires,
                    "expired": link.expires <= now,
                    "online": ctx.online(&link.owner),
                    "contact": ctx.is_contact(&link.owner),
                    "blocked": ctx.is_blocked(&link.owner),
                    "joined": st.saved.folders.get(&link.folder).is_some_and(Folder::active),
                })
            }
            "join" => {
                let a: JoinArgs = parse(args)?;
                let link = match (a.link.is_empty(), a.request.is_empty()) {
                    (false, true) => parse_link(&a.link)?,
                    (true, false) => {
                        let request = ctx
                            .requests()
                            .into_iter()
                            .find(|r| {
                                r.id == a.request && r.feature == NAME && r.kind == peer::INVITE
                            })
                            .ok_or_else(|| missing("invite request not found"))?;
                        if request.state != RequestState::Pending {
                            return Err(invalid("this request is no longer pending"));
                        }
                        st.request_link(&request)?
                    }
                    _ => return Err(invalid("give either link or request")),
                };
                st.start_join(ctx, &me, link, &a.local_path)?
            }
            "cancel_join" => {
                let id = arg(&args, "join")?;
                let before = st.saved.joins.len();
                st.saved.joins.retain(|j| j.id != id);
                if st.saved.joins.len() == before {
                    return Err(missing("join not found"));
                }
                ctx.withdraw(&format!("syncjoin:{id}"));
                st.save(ctx)?;
                json!({ "cancelled": true })
            }
            "leave" | "delete" => {
                let key = st.key(arg(&args, "folder")?)?;
                if op == "leave" && st.get(&key)?.owner == me {
                    return Err(invalid("the owner cannot leave; delete the folder instead"));
                }
                st.discard(ctx, &me, &key)?;
                json!({ "deleted": true })
            }
            "remove_member" => {
                let peer = endpoint(arg(&args, "peer")?)?;
                let folder = st.owned(arg(&args, "folder")?, &me)?;
                if !peer::drop_member(ctx, folder, &peer) {
                    return Err(missing("this peer is not a member"));
                }
                let key = folder.id.clone();
                st.save(ctx)?;
                detail(ctx, st.get(&key)?, &me)
            }
            "rescan" => {
                let key = st.key(arg(&args, "folder")?)?;
                st.get(&key)?.require_active()?;
                st.get_mut(&key)?.live.stamps.clear();
                st.scan(ctx, &me, &key)?;
                let folder = st.get_mut(&key)?;
                folder.live.ignored.clear();
                folder.wake(&me);
                detail(ctx, folder, &me)
            }
            "document.list" => {
                let folder = st.get(arg(&args, "folder")?)?;
                let docs: Vec<Value> = folder
                    .index
                    .docs
                    .values()
                    .filter(|d| !d.rev.deleted)
                    .map(|d| {
                        let mut v = rev_view(&d.rev, &d.id);
                        v["conflicted"] = json!(
                            folder
                                .index
                                .conflicts
                                .iter()
                                .any(|c| c.remote.path == d.rev.path)
                        );
                        v
                    })
                    .collect();
                json!({ "documents": docs })
            }
            "document.read" => {
                let folder = st.get(arg(&args, "folder")?)?;
                let doc = folder
                    .index
                    .docs
                    .get(arg(&args, "path")?)
                    .filter(|d| !d.rev.deleted)
                    .ok_or_else(|| missing("document not found"))?;
                return with_content(ctx, folder, &doc.rev, &doc.id);
            }
            "document.write" => {
                let a: WriteArgs = parse(args)?;
                validate_path(&a.path)?;
                let body = match &a.text {
                    Some(_) if !payload.is_empty() => {
                        return Err(invalid("give either text or a payload"));
                    }
                    Some(text) => text.as_bytes(),
                    None => payload,
                };
                let key = st.key(&a.folder)?;
                st.get(&key)?.require_active()?;
                st.scan(ctx, &me, &key)?;
                let budget = st.budget();
                let folder = st.get_mut(&key)?;
                check_base(folder, &a.path, a.base.as_deref())?;
                check_disk(folder, &a.path)?;
                folder.edit(ctx, &me, &a.path, Some(body), budget)?;
                let doc = &folder.index.docs[&a.path];
                let view = rev_view(&doc.rev, &doc.id);
                st.commit(ctx, &me, &key)?;
                view
            }
            "document.delete" => {
                let path = arg(&args, "path")?;
                validate_path(path)?;
                let key = st.key(arg(&args, "folder")?)?;
                st.get(&key)?.require_active()?;
                st.scan(ctx, &me, &key)?;
                let folder = st.get_mut(&key)?;
                if folder.held(path).is_none_or(|r| r.deleted) {
                    return Err(missing("document not found"));
                }
                check_base(folder, path, args.get("base").and_then(Value::as_str))?;
                check_disk(folder, path)?;
                folder.edit(ctx, &me, path, None, 0)?;
                st.commit(ctx, &me, &key)?;
                json!({ "deleted": true })
            }
            "conflict.list" => {
                let only = opt_arg(&args, "folder");
                let only = if only.is_empty() {
                    String::new()
                } else {
                    st.key(only)?
                };
                let folders = || {
                    st.saved
                        .folders
                        .values()
                        .filter(|f| only.is_empty() || f.id == only)
                };
                let mut history: Vec<(u64, Value)> = folders()
                    .flat_map(|f| {
                        f.index
                            .history
                            .iter()
                            .map(move |s| (s.resolved_ms, settled_view(f, s)))
                    })
                    .collect();
                history.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
                json!({
                    "conflicts": folders()
                        .flat_map(|f| f.index.conflicts.iter().map(move |c| conflict_view(f, c)))
                        .collect::<Vec<_>>(),
                    "history": history.into_iter().take(64).map(|(_, v)| v).collect::<Vec<_>>(),
                })
            }
            "conflict.read" => {
                let id = arg(&args, "conflict")?;
                let (folder, c) = st
                    .saved
                    .folders
                    .values()
                    .find_map(|f| {
                        f.index
                            .conflicts
                            .iter()
                            .find(|c| c.id == id)
                            .map(|c| (f, c))
                    })
                    .ok_or_else(|| missing("conflict not found"))?;
                return match arg(&args, "side")? {
                    "remote" => with_content(ctx, folder, &c.remote, &c.remote_id),
                    "local" => {
                        let d = folder
                            .index
                            .docs
                            .get(&c.remote.path)
                            .ok_or_else(|| missing("document not found"))?;
                        with_content(ctx, folder, &d.rev, &d.id)
                    }
                    _ => Err(invalid("side must be local or remote")),
                };
            }
            "conflict.resolve" => {
                let choice = Choice::parse(arg(&args, "resolution")?)?;
                st.resolve(ctx, &me, arg(&args, "conflict")?, choice)?
            }
            _ => return Err(unknown(op)),
        };
        Ok(value.into())
    }
}

fn with_content(ctx: &Ctx, folder: &Folder, rev: &Revision, id: &str) -> WfResult<Reply> {
    let bytes = content(ctx, &folder.id, rev)?;
    let mut view = rev_view(rev, id);
    if bytes.len() <= 256 * 1024
        && let Ok(text) = std::str::from_utf8(&bytes)
    {
        view["text"] = json!(text);
    }
    Ok(Reply::with_payload(view, bytes))
}

fn check_base(folder: &Folder, path: &str, base: Option<&str>) -> WfResult<()> {
    let Some(base) = base else { return Ok(()) };
    let current = folder
        .index
        .docs
        .get(path)
        .filter(|d| !d.rev.deleted)
        .map_or("", |d| d.id.as_str());
    if current == base {
        Ok(())
    } else {
        Err(invalid("the document changed since it was read"))
    }
}

/// Refuses an API edit that the bound directory could not take.
fn check_disk(folder: &Folder, path: &str) -> WfResult<()> {
    if folder.root.is_empty() {
        return Ok(());
    }
    let root = std::path::Path::new(&folder.root);
    disk::check_root(root)?;
    let now = disk_digest(root, path)?;
    let seen = folder.index.docs.get(path).map_or("", |d| d.disk.as_str());
    if now != seen || (!now.is_empty() && !disk::exact(root, path)) {
        return Err(invalid(
            "a file at this path in the local directory is not synchronized",
        ));
    }
    Ok(())
}

impl Feature for SyncFolders {
    fn name(&self) -> &'static str {
        NAME
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        if op == "status" && ctx.me().is_empty() {
            return Ok(json!({
                "available": false,
                "reason": "this node has no identity key",
                "limits": limits(),
            })
            .into());
        }
        self.run(ctx, op, args, payload)
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let me = ctx.me();
        let st = locked(&self.state);
        json!({
            "folders": st.saved.folders.values().map(|f| summary(f, &me)).collect::<Vec<_>>(),
            "joins": st.saved.joins.iter().rev().filter(|j| j.state != "joined").map(join_view).collect::<Vec<_>>(),
            "conflict_count": st.saved.folders.values().map(|f| f.index.conflicts.len()).sum::<usize>(),
        })
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let me = me(ctx)?;
        let mut st = locked(&self.state);
        st.reconcile(ctx, &me)?;
        st.receive(ctx, &me, &message)
    }

    fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        if request.kind != peer::INVITE {
            return Err(invalid("this request cannot be decided"));
        }
        if !accept {
            ctx.notify(
                &request.actor,
                NAME,
                "decline",
                json!({ "folder": request.target, "invite": opt_arg(&request.detail, "invite") }),
            );
            return Ok(());
        }
        let me = me(ctx)?;
        let mut st = locked(&self.state);
        let link = st.request_link(request)?;
        st.reconcile(ctx, &me)?;
        st.start_join(ctx, &me, link, "").map(drop)
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        let me = ctx.me();
        let mut st = locked(&self.state);
        for folder in st.saved.folders.values_mut() {
            if folder.links(&me).iter().any(|(p, _)| p == peer) {
                folder.live.peers.insert(
                    peer.to_owned(),
                    PeerSync {
                        due: true,
                        ..PeerSync::default()
                    },
                );
            }
        }
    }

    fn unlinked(&self, _ctx: &Ctx, peer: &str) {
        for folder in locked(&self.state).saved.folders.values_mut() {
            folder.live.peers.remove(peer);
        }
    }

    fn suspend(&self, _ctx: &Ctx) {
        for folder in locked(&self.state).saved.folders.values_mut() {
            folder.live.peers.clear();
        }
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        let me = ctx.me();
        let mut st = locked(&self.state);
        if let Err(error) = st.enforce_blocks(ctx, &me, Some(peer)) {
            ctx.log(
                "warn",
                &format!("cannot apply block to sync folders: {error}"),
            );
        }
    }

    fn tick(&self, ctx: &Ctx) {
        let mut guard = locked(&self.state);
        let st = &mut *guard;
        let mono = ctx.mono();
        let maintain = st
            .maintained
            .is_none_or(|at| mono.saturating_sub(at) >= 1000);
        if st.saved.folders.is_empty() && st.saved.joins.is_empty() && !maintain {
            return;
        }
        let me = ctx.me();
        if me.is_empty() {
            return;
        }
        if maintain {
            st.maintained = Some(mono);
            if let Err(error) = st.maintain(ctx, &me) {
                ctx.log("warn", &format!("sync maintenance failed: {error}"));
            }
        }
        if st.saved.folders.is_empty() || ctx.paused() {
            return;
        }
        st.retry_resolves(ctx, &me);
        let keys: Vec<String> = st.saved.folders.keys().cloned().collect();
        for key in keys {
            let due = st.saved.folders.get(&key).is_some_and(|f| {
                !f.root.is_empty()
                    && f.active()
                    && f.live
                        .scanned
                        .is_none_or(|at| mono.saturating_sub(at) >= SCAN_MS)
            });
            if due && let Err(error) = st.scan(ctx, &me, &key) {
                ctx.log("warn", &format!("sync scan failed: {error}"));
            }
            drop(st.commit(ctx, &me, &key));
            if let Some(folder) = st.saved.folders.get_mut(&key) {
                peer::drive(ctx, &me, folder);
            }
        }
    }
}

impl State {
    fn maintain(&mut self, ctx: &Ctx, me: &str) -> WfResult<()> {
        self.reconcile(ctx, me)?;
        self.enforce_blocks(ctx, me, None)?;
        let now = ctx.now();
        let mut changed = false;
        for folder in self.saved.folders.values_mut() {
            let before = folder.invites.len();
            folder.invites.retain(|i| i.expires_ms > now);
            changed |= folder.invites.len() != before;
        }
        for join in &mut self.saved.joins {
            // Allow a short grace period for an answer already on its way.
            if join.state == "pending" && now > join.expires_ms.saturating_add(30_000) {
                join.state = "expired".into();
                join.reason = "expired".into();
                changed = true;
            }
        }
        if changed {
            self.save(ctx)?;
        }
        Ok(())
    }
}

// ---- bridge for the workspace API ----

impl DaemonState {
    fn sync_call(&self, op: &str, args: Value) -> Option<WfResult<Reply>> {
        let ctx = self.workflow_ctx()?;
        let feature = ctx.feature(NAME)?;
        if ctx.me().is_empty() {
            return None;
        }
        Some(feature.call(&ctx, op, args, &[]))
    }

    /// Settles the live conflict behind a workspace conflict record.
    pub(in crate::service) fn sync_legacy_resolve(
        &self,
        action: &str,
        id: &str,
        resolution: &str,
    ) -> WfResult<()> {
        let resolution = resolution.trim();
        if action != "sync_conflict_resolve" || resolution.is_empty() || resolution.len() > 64 {
            return Ok(());
        }
        let record = locked(&self.extras)
            .sync_conflicts()
            .iter()
            .find(|c| c.id == id && !c.resolved)
            .cloned();
        let Some(record) = record else { return Ok(()) };
        let Some(Ok(list)) = self.sync_call("conflict.list", json!({ "folder": record.folder_id }))
        else {
            return Ok(());
        };
        let found = list.value["conflicts"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|c| c["path"] == record.path.as_str())
            .map(|c| opt_arg(c, "id").to_owned());
        if let Some(conflict) = found {
            // Older clients send a free-form label, which keeps the local copy.
            let choice = Choice::parse(resolution).unwrap_or(Choice::Local);
            if let Some(result) = self.sync_call(
                "conflict.resolve",
                json!({ "conflict": conflict, "resolution": choice.name() }),
            ) {
                result?;
            }
        }
        Ok(())
    }

    /// Aligns a legacy text document with the folder before it is edited.
    pub(in crate::service) fn sync_legacy_pull(&self, folder: &str, action: &str, doc: &str) {
        if action != "append_text" {
            return;
        }
        let Some(Ok(reply)) =
            self.sync_call("document.read", json!({ "folder": folder, "path": doc }))
        else {
            return;
        };
        let Ok(wanted) = String::from_utf8(reply.payload) else {
            return;
        };
        let Some(key) = locked(&self.mesh_link_identity).clone() else {
            return;
        };
        drop(self.with_services(|services| {
            let current = match services.sync_document_text(doc) {
                Ok(text) => text,
                Err(_) => {
                    services.sync_add_document(doc, net_sync::DocumentType::Structured)?;
                    String::new()
                }
            };
            if current == wanted {
                return Ok(());
            }
            let len = u32::try_from(current.chars().count()).unwrap_or(u32::MAX);
            if len > 0 {
                services.sync_apply_local(
                    doc,
                    net_sync::SyncDocumentOp::DeleteText { index: 0, len },
                    &key,
                )?;
            }
            if !wanted.is_empty() {
                services.sync_apply_local(
                    doc,
                    net_sync::SyncDocumentOp::InsertText {
                        index: 0,
                        text: wanted,
                    },
                    &key,
                )?;
            }
            Ok(())
        }));
    }

    /// Shares the text of a legacy document with the folder's members.
    pub(in crate::service) fn sync_legacy_push(
        &self,
        folder: &str,
        action: &str,
        doc: &str,
        text: &str,
    ) {
        if !matches!(action, "create_document" | "append_text" | "apply_delta") {
            return;
        }
        if action == "create_document"
            && matches!(
                self.sync_call("document.read", json!({ "folder": folder, "path": doc })),
                Some(Ok(_))
            )
        {
            return;
        }
        if let Some(ctx) = self.workflow_ctx()
            && let Some(feature) = ctx.feature(NAME)
            && !ctx.me().is_empty()
            && let Err(error) = feature.call(
                &ctx,
                "document.write",
                json!({ "folder": folder, "path": doc }),
                text.as_bytes(),
            )
        {
            ctx.log("warn", &format!("sync document not shared: {error}"));
        }
    }
}
