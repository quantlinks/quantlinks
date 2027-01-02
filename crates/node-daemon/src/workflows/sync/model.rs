// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Persistent sync folder state and replication rules.

use std::collections::{BTreeMap, BTreeSet};

use net_sync::folder::{
    Clock, ConflictPolicy, Decision, MAX_DOCUMENTS, MAX_ENTRIES, MAX_FOLDER_BYTES, Order, Revision,
    conflict_copy_path, decide, paths_collide,
};
use serde::{Deserialize, Serialize};

use super::super::Ctx;
use super::super::util::*;

pub(super) const MAX_MEMBERS: usize = 16;
pub(super) const MAX_INVITES: usize = 16;
pub(super) const MAX_CONFLICTS: usize = 32;
pub(super) const MAX_HISTORY: usize = 32;
pub(super) const MAX_JOINS: usize = 32;
pub(super) const MAX_TOTAL_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Saved {
    #[serde(default)]
    pub(super) folders: BTreeMap<String, Folder>,
    #[serde(default)]
    pub(super) joins: Vec<Join>,
    #[serde(default)]
    pub(super) offers: Vec<Offer>,
}

/// A directed invite waiting for this user's decision.
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Offer {
    pub(super) owner: String,
    pub(super) folder: String,
    pub(super) invite: String,
    pub(super) token: String,
    pub(super) expires_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FolderState {
    Active,
    /// The owner removed this node.
    Removed,
    /// The owner deleted the folder.
    Closed,
    /// This node blocked the owner.
    Blocked,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Member {
    /// Distinguishes successive memberships of one endpoint.
    pub(super) membership: String,
    pub(super) join: String,
    pub(super) joined_ms: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Invite {
    pub(super) id: String,
    pub(super) digest: String,
    /// Endpoint allowed to redeem, empty for anyone holding the link.
    pub(super) peer: String,
    pub(super) created_ms: u64,
    pub(super) expires_ms: u64,
    pub(super) uses_left: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Join {
    pub(super) id: String,
    pub(super) folder: String,
    pub(super) owner: String,
    pub(super) root: String,
    /// `pending`, `joined`, `refused`, or `expired`.
    pub(super) state: String,
    pub(super) reason: String,
    pub(super) created_ms: u64,
    pub(super) expires_ms: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Folder {
    /// Shared identifier.
    pub(super) id: String,
    /// Identifier of the workspace record.
    pub(super) local_id: String,
    pub(super) name: String,
    pub(super) owner: String,
    pub(super) policy: ConflictPolicy,
    pub(super) state: FolderState,
    pub(super) root: String,
    pub(super) epoch: u64,
    /// Members other than the owner.
    pub(super) members: BTreeMap<String, Member>,
    pub(super) invites: Vec<Invite>,
    pub(super) created_ms: u64,
    pub(super) last_synced_ms: u64,
    #[serde(skip)]
    pub(super) index: Index,
    #[serde(skip)]
    pub(super) live: Live,
}

/// Volatile per-folder bookkeeping.
#[derive(Clone, Default)]
pub(super) struct Live {
    pub(super) dirty: bool,
    pub(super) touched: bool,
    pub(super) garbage: BTreeSet<String>,
    pub(super) error: String,
    pub(super) skipped: Vec<(String, String)>,
    pub(super) stamps: BTreeMap<String, (super::disk::Stamp, String)>,
    pub(super) scanned: Option<u64>,
    pub(super) peers: BTreeMap<String, PeerSync>,
    /// Revisions ignored because their author is blocked.
    pub(super) ignored: BTreeMap<String, String>,
    /// Member resolutions waiting for the owner to settle the conflict.
    pub(super) resolves: BTreeMap<String, (Choice, Option<u64>)>,
}

#[derive(Clone, Default)]
pub(super) struct PeerSync {
    pub(super) due: bool,
    pub(super) asked: Option<u64>,
    pub(super) queue: Vec<String>,
    pub(super) inflight: Option<(String, u64)>,
    pub(super) again: bool,
    pub(super) served: Option<u64>,
    pub(super) roster: Option<u64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub(super) struct Index {
    pub(super) docs: BTreeMap<String, Doc>,
    pub(super) conflicts: Vec<Conflict>,
    pub(super) history: Vec<Settled>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Doc {
    pub(super) rev: Revision,
    pub(super) id: String,
    /// Digest last seen on disk; empty when absent.
    #[serde(default)]
    pub(super) disk: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Conflict {
    pub(super) id: String,
    pub(super) remote: Revision,
    pub(super) remote_id: String,
    pub(super) created_ms: u64,
    #[serde(default)]
    pub(super) record: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Settled {
    pub(super) id: String,
    pub(super) path: String,
    pub(super) resolution: String,
    pub(super) automatic: bool,
    pub(super) kept_author: String,
    pub(super) dropped_author: String,
    pub(super) copy_path: String,
    pub(super) resolved_ms: u64,
    #[serde(default)]
    pub(super) record: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Local,
    Remote,
    Both,
}

impl Choice {
    pub(super) fn parse(text: &str) -> WfResult<Self> {
        match text {
            "local" | "prefer-local" | "keep-local" => Ok(Self::Local),
            "remote" | "prefer-remote" | "keep-remote" => Ok(Self::Remote),
            "both" | "keep-both" => Ok(Self::Both),
            _ => Err(invalid("resolution must be local, remote, or both")),
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::Remote => "remote",
            Self::Both => "both",
        }
    }
}

pub(super) fn area(folder: &str) -> String {
    format!("sync-{folder}")
}

pub(super) fn store(ctx: &Ctx, folder: &str, rev: &Revision, bytes: &[u8]) -> WfResult<()> {
    if rev.deleted {
        return Ok(());
    }
    let area = area(folder);
    if ctx.blob_len(&area, &rev.digest) != Some(rev.size) {
        ctx.put_blob(&area, &rev.digest, bytes)?;
    }
    Ok(())
}

pub(super) fn content(ctx: &Ctx, folder: &str, rev: &Revision) -> WfResult<Vec<u8>> {
    if rev.deleted {
        return Ok(Vec::new());
    }
    let bytes = ctx
        .get_blob(&area(folder), &rev.digest)?
        .ok_or_else(|| storage("document content is missing"))?;
    rev.verify(&bytes)
        .map_err(|_| storage("document content is corrupt"))?;
    Ok(bytes)
}

impl Folder {
    pub(super) fn active(&self) -> bool {
        self.state == FolderState::Active
    }

    pub(super) fn require_active(&self) -> WfResult<()> {
        if self.active() {
            Ok(())
        } else {
            Err(denied("this node is no longer a member of the folder"))
        }
    }

    /// Peers this node exchanges documents with, and the membership in use.
    pub(super) fn links(&self, me: &str) -> Vec<(String, String)> {
        if !self.active() {
            return Vec::new();
        }
        if self.owner == me {
            self.members
                .iter()
                .map(|(peer, m)| (peer.clone(), m.membership.clone()))
                .collect()
        } else {
            self.members
                .get(me)
                .map(|m| (self.owner.clone(), m.membership.clone()))
                .into_iter()
                .collect()
        }
    }

    pub(super) fn linked_to(&self, me: &str, peer: &str, membership: &str) -> bool {
        self.links(me)
            .iter()
            .any(|(p, m)| p == peer && m == membership)
    }

    pub(super) fn wake(&mut self, me: &str) {
        for (peer, _) in self.links(me) {
            self.live.peers.entry(peer).or_default().due = true;
        }
    }

    pub(super) fn held(&self, path: &str) -> Option<&Revision> {
        self.index.docs.get(path).map(|d| &d.rev)
    }

    pub(super) fn live_count(&self) -> usize {
        self.index.docs.values().filter(|d| !d.rev.deleted).count()
    }

    pub(super) fn bytes(&self) -> u64 {
        self.index.docs.values().map(|d| d.rev.size).sum::<u64>()
            + self
                .index
                .conflicts
                .iter()
                .map(|c| c.remote.size)
                .sum::<u64>()
    }

    pub(super) fn summary(&self) -> WfResult<String> {
        let mut all = String::new();
        for doc in self.index.docs.values() {
            all.push_str(&doc.id);
        }
        Ok(digest_hex(all.as_bytes())?[..32].to_owned())
    }

    pub(super) fn knows(&self, path: &str, id: &str) -> bool {
        self.index.docs.get(path).is_some_and(|d| d.id == id)
            || self.index.conflicts.iter().any(|c| c.remote_id == id)
            || self.live.ignored.get(path).is_some_and(|i| i == id)
    }

    /// Checks that `rev` fits in place of the held revision.
    pub(super) fn fits(&self, rev: &Revision, budget: u64) -> WfResult<()> {
        let held = self.held(&rev.path);
        let held_size = held.map_or(0, |h| h.size);
        if held.is_none() && self.index.docs.len() >= MAX_ENTRIES && !self.has_tombstone() {
            return Err(invalid("folder document limit reached"));
        }
        if rev.deleted {
            return Ok(());
        }
        let was_live = held.is_some_and(|h| !h.deleted);
        if !was_live {
            if self.live_count() >= MAX_DOCUMENTS {
                return Err(invalid("folder document limit reached"));
            }
            if self
                .index
                .docs
                .values()
                .any(|d| !d.rev.deleted && paths_collide(&d.rev.path, &rev.path))
            {
                return Err(invalid("document path collides with another document"));
            }
        }
        if rev.size > held_size {
            let grow = rev.size - held_size;
            if self.bytes() + grow > MAX_FOLDER_BYTES || grow > budget {
                return Err(invalid("folder storage limit reached"));
            }
        }
        Ok(())
    }

    fn has_tombstone(&self) -> bool {
        self.index.docs.values().any(|d| d.rev.deleted)
    }

    fn put(&mut self, rev: Revision) -> WfResult<()> {
        let id = rev.id()?;
        if !self.index.docs.contains_key(&rev.path) && self.index.docs.len() >= MAX_ENTRIES {
            let oldest = self
                .index
                .docs
                .values()
                .filter(|d| d.rev.deleted && d.disk.is_empty())
                .filter(|d| {
                    !self
                        .index
                        .conflicts
                        .iter()
                        .any(|c| c.remote.path == d.rev.path)
                })
                .min_by_key(|d| d.rev.modified_ms)
                .map(|d| d.rev.path.clone())
                .ok_or_else(|| invalid("folder document limit reached"))?;
            self.index.docs.remove(&oldest);
        }
        let disk = match self.index.docs.remove(&rev.path) {
            Some(old) => {
                self.live.garbage.insert(old.rev.digest);
                old.disk
            }
            None => String::new(),
        };
        // Conflicts superseded by the new revision are over.
        let mut kept = Vec::new();
        for conflict in std::mem::take(&mut self.index.conflicts) {
            let over = conflict.remote.path == rev.path
                && matches!(
                    rev.clock.compare(&conflict.remote.clock),
                    Order::Newer | Order::Equal
                );
            if over {
                self.live.garbage.insert(conflict.remote.digest);
                self.record(Settled {
                    id: conflict.id,
                    path: rev.path.clone(),
                    resolution: "superseded".into(),
                    automatic: true,
                    kept_author: rev.author.clone(),
                    dropped_author: String::new(),
                    copy_path: String::new(),
                    resolved_ms: rev.modified_ms,
                    record: conflict.record,
                });
            } else {
                kept.push(conflict);
            }
        }
        self.index.conflicts = kept;
        self.live.ignored.remove(&rev.path);
        self.index
            .docs
            .insert(rev.path.clone(), Doc { rev, id, disk });
        self.live.dirty = true;
        self.live.touched = true;
        Ok(())
    }

    fn record(&mut self, entry: Settled) {
        self.index.history.push(entry);
        if self.index.history.len() > MAX_HISTORY {
            self.index.history.remove(0);
        }
        self.live.dirty = true;
    }

    /// Writes a local edit. Returns false when nothing changed.
    pub(super) fn edit(
        &mut self,
        ctx: &Ctx,
        me: &str,
        path: &str,
        body: Option<&[u8]>,
        budget: u64,
    ) -> WfResult<bool> {
        let clock = self
            .held(path)
            .map_or_else(Clock::default, |h| h.clock.clone());
        let rev = Revision::new(path, clock.next(me)?, me, body, ctx.now())?;
        match self.held(path) {
            Some(held) if held.same_content(&rev) => return Ok(false),
            None if rev.deleted => return Ok(false),
            _ => {}
        }
        self.fits(&rev, budget)?;
        store(ctx, &self.id, &rev, body.unwrap_or(&[]))?;
        self.put(rev)?;
        Ok(true)
    }

    /// Records a disk edit made before the held revision reached the disk.
    /// The edit and the held revision are concurrent.
    pub(super) fn edit_unseen(
        &mut self,
        ctx: &Ctx,
        me: &str,
        path: &str,
        body: Option<&[u8]>,
        budget: u64,
    ) -> WfResult<()> {
        let Some(held) = self.held(path).cloned() else {
            return self.edit(ctx, me, path, body, budget).map(drop);
        };
        let rev = Revision::new(path, Clock::default().next(me)?, me, body, ctx.now())?;
        if rev.same_content(&held) {
            return Ok(());
        }
        // A vector holding only this author's counter is concurrent with
        // any held revision that includes another author's change.
        let mut clock = Clock::default();
        clock.0.insert(me.to_owned(), held.clock.get(me) + 1);
        let rev = Revision { clock, ..rev };
        if rev.clock.compare(&held.clock) != Order::Concurrent {
            return self.edit(ctx, me, path, body, budget).map(drop);
        }
        self.fits(&rev, budget)?;
        if self.owner != me || self.policy == ConflictPolicy::Prompt {
            if self.index.conflicts.len() >= MAX_CONFLICTS {
                return Err(invalid("too many unresolved conflicts"));
            }
        }
        store(ctx, &self.id, &rev, body.unwrap_or(&[]))?;
        let kept = content(ctx, &self.id, &held)?;
        // Install the disk edit, then replay the unseen revision over it.
        self.index.docs.remove(path);
        self.put(rev)?;
        self.apply(ctx, me, &self.owner.clone(), held, &kept, budget)
    }

    /// Applies a verified revision received from `from`.
    pub(super) fn apply(
        &mut self,
        ctx: &Ctx,
        me: &str,
        from: &str,
        rev: Revision,
        body: &[u8],
        budget: u64,
    ) -> WfResult<()> {
        let arbiter = self.owner == me;
        let id = rev.id()?;
        if self.knows(&rev.path, &id) {
            return Ok(());
        }
        if !arbiter && rev.author != me && rev.author != from && ctx.is_blocked(&rev.author) {
            if self.live.ignored.len() < MAX_ENTRIES {
                self.live.ignored.insert(rev.path, id);
            }
            return Ok(());
        }
        let decision = decide(self.held(&rev.path), &rev, self.policy, arbiter);
        let now = ctx.now();
        match decision {
            Decision::Ignore => {}
            Decision::Adopt => {
                self.fits(&rev, budget)?;
                store(ctx, &self.id, &rev, body)?;
                self.put(rev)?;
            }
            Decision::Merge | Decision::KeepHeld | Decision::TakeIncoming => {
                let held = self
                    .held(&rev.path)
                    .cloned()
                    .ok_or_else(|| missing("no document"))?;
                let (kept, dropped) = if decision == Decision::TakeIncoming {
                    (&rev, &held)
                } else {
                    (&held, &rev)
                };
                let next = kept.settle(dropped, me, now)?;
                self.fits(&next, budget)?;
                if decision == Decision::TakeIncoming {
                    store(ctx, &self.id, &rev, body)?;
                }
                if decision != Decision::Merge {
                    self.record(Settled {
                        id: random_id()?,
                        path: rev.path.clone(),
                        resolution: if decision == Decision::KeepHeld {
                            "local".into()
                        } else {
                            "remote".into()
                        },
                        automatic: true,
                        kept_author: kept.author.clone(),
                        dropped_author: dropped.author.clone(),
                        copy_path: String::new(),
                        resolved_ms: now,
                        record: String::new(),
                    });
                }
                self.put(next)?;
            }
            Decision::Hold => {
                let mut slot = None;
                for (i, c) in self.index.conflicts.iter().enumerate() {
                    if c.remote.path != rev.path {
                        continue;
                    }
                    match rev.clock.compare(&c.remote.clock) {
                        Order::Older => return Ok(()),
                        Order::Newer => slot = Some(i),
                        _ if !arbiter => slot = Some(i),
                        _ => {}
                    }
                }
                let freed = slot.map_or(0, |i| self.index.conflicts[i].remote.size);
                if slot.is_none() && self.index.conflicts.len() >= MAX_CONFLICTS {
                    return Err(invalid("too many unresolved conflicts"));
                }
                if rev.size > freed
                    && (self.bytes() + rev.size - freed > MAX_FOLDER_BYTES
                        || rev.size - freed > budget)
                {
                    return Err(invalid("folder storage limit reached"));
                }
                store(ctx, &self.id, &rev, body)?;
                if let Some(i) = slot {
                    let c = &mut self.index.conflicts[i];
                    self.live
                        .garbage
                        .insert(std::mem::take(&mut c.remote.digest));
                    c.remote = rev;
                    c.remote_id = id;
                } else {
                    self.index.conflicts.push(Conflict {
                        id: random_id()?,
                        remote: rev,
                        remote_id: id,
                        created_ms: now,
                        record: String::new(),
                    });
                }
                self.live.dirty = true;
            }
        }
        Ok(())
    }

    /// Settles one held conflict. Only the owner calls this.
    pub(super) fn settle(
        &mut self,
        me: &str,
        conflict: &str,
        choice: Choice,
        now: u64,
        automatic: bool,
        budget: u64,
    ) -> WfResult<Settled> {
        let at = self
            .index
            .conflicts
            .iter()
            .position(|c| c.id == conflict)
            .ok_or_else(|| missing("conflict not found"))?;
        let c = self.index.conflicts[at].clone();
        let held = self
            .held(&c.remote.path)
            .cloned()
            .ok_or_else(|| missing("document not found"))?;
        let (kept, dropped) = if choice == Choice::Remote {
            (&c.remote, &held)
        } else {
            (&held, &c.remote)
        };
        let next = kept.settle(dropped, me, now)?;
        let mut copy = None;
        if choice == Choice::Both && !dropped.deleted && !kept.deleted {
            let path = conflict_copy_path(&held.path, &c.remote_id)?;
            let clock = self
                .held(&path)
                .map_or_else(Clock::default, |h| h.clock.clone());
            let rev = Revision {
                path,
                clock: clock.next(me)?,
                author: me.to_owned(),
                modified_ms: now,
                ..dropped.clone()
            };
            self.fits(&rev, budget)?;
            copy = Some(rev);
        }
        let next = if choice == Choice::Both && kept.deleted {
            // Keeping both never discards the surviving side.
            dropped.settle(kept, me, now)?
        } else {
            next
        };
        self.index.conflicts.remove(at);
        let checked = self.fits(&next, budget + c.remote.size);
        if let Err(error) = checked {
            self.index.conflicts.insert(at, c);
            return Err(error);
        }
        let (kept_author, dropped_author) = if choice == Choice::Both && kept.deleted {
            (dropped.author.clone(), kept.author.clone())
        } else {
            (kept.author.clone(), dropped.author.clone())
        };
        self.live.garbage.insert(c.remote.digest.clone());
        self.put(next)?;
        let copy_path = copy.as_ref().map(|r| r.path.clone()).unwrap_or_default();
        if let Some(rev) = copy {
            self.put(rev)?;
        }
        let entry = Settled {
            id: c.id,
            path: held.path,
            resolution: choice.name().into(),
            automatic,
            kept_author,
            dropped_author,
            copy_path,
            resolved_ms: now,
            record: c.record,
        };
        self.record(entry.clone());
        Ok(entry)
    }

    /// Persists the index and frees content nothing references.
    pub(super) fn flush(&mut self, ctx: &Ctx) -> WfResult<()> {
        if !self.live.dirty {
            return Ok(());
        }
        let area = area(&self.id);
        let bytes = serde_json::to_vec(&self.index).map_err(|_| storage("cannot encode index"))?;
        ctx.put_blob(&area, "index", &bytes)?;
        self.live.dirty = false;
        ctx.changed();
        let used: BTreeSet<&str> = self
            .index
            .docs
            .values()
            .map(|d| d.rev.digest.as_str())
            .chain(
                self.index
                    .conflicts
                    .iter()
                    .map(|c| c.remote.digest.as_str()),
            )
            .collect();
        for digest in std::mem::take(&mut self.live.garbage) {
            if !digest.is_empty() && !used.contains(digest.as_str()) {
                ctx.drop_blob(&area, &digest);
            }
        }
        Ok(())
    }

    pub(super) fn purge(&self, ctx: &Ctx) {
        let area = area(&self.id);
        if let Some(dir) = ctx.dir(&area) {
            drop(std::fs::remove_dir_all(dir));
            return;
        }
        for doc in self.index.docs.values() {
            ctx.drop_blob(&area, &doc.rev.digest);
        }
        for c in &self.index.conflicts {
            ctx.drop_blob(&area, &c.remote.digest);
        }
        ctx.drop_blob(&area, "index");
    }
}
