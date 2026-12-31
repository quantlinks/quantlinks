// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! File transfers with recipient consent and the lifecycle of saved files.

#[path = "transfers/links.rs"]
mod links;
#[path = "transfers/ops.rs"]
mod ops;

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex};

use net_mesh::EndpointId;
use net_resource::{EndReason, ResourceError};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::core_state::{DEFAULT_TTL_MS, NewRequest, Request, RequestState};
use super::util::*;
use super::{Ctx, Feature, Reply};
use crate::access_delivery::parse_endpoint;
use crate::error::DaemonError;
use crate::resource::{ResourceRuntime, TransferRecord, TransferState};
use crate::workspace::{NewFile, WorkspaceExtrasStore};

const NAME: &str = "transfers";
const KIND: &str = "file_offer";
const LINK_EVERY_MS: u64 = 1_000;
const PROGRESS_EVERY_MS: u64 = 1_000;
const STORAGE_RETRIES: u32 = 20;
const MAX_RELEASED: usize = 2048;

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let released: Released = ctx.load(NAME).unwrap_or_default();
    {
        let mut runtime = locked(&ctx.daemon.resources);
        runtime.attach_consumer(Arc::clone(&ctx.daemon.contacts));
        runtime.set_wall_clock(ctx.now());
    }
    let feature = Transfers {
        state: Mutex::new(State {
            released,
            ..State::default()
        }),
    };
    feature.reverify(ctx);
    Ok(vec![Arc::new(feature)])
}

/// Bookkeeping stored with each transfer record.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
struct Meta {
    attachment_id: String,
    /// Local id of the linked message.
    linked: String,
    /// The linked message was deleted locally.
    detached: bool,
    request_id: String,
    auto_accepted: bool,
    /// The offer was examined on arrival.
    seen: bool,
    /// The saved file was removed.
    removed: bool,
    hidden: bool,
    /// The message was deleted with its files while this was being stored.
    discard: bool,
    retries: u32,
}

impl Meta {
    fn of(record: &TransferRecord) -> Self {
        serde_json::from_value(record.meta.clone()).unwrap_or_default()
    }

    fn value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Released {
    #[serde(default)]
    messages: VecDeque<String>,
}

#[derive(Default)]
struct State {
    released: Released,
    revision: u64,
    progress: u64,
    linked_at: u64,
    progress_at: u64,
}

struct Transfers {
    state: Mutex<State>,
}

fn runtime<T>(ctx: &Ctx, act: impl FnOnce(&mut ResourceRuntime) -> T) -> T {
    let now = ctx.now();
    let mut guard = locked(&ctx.daemon.resources);
    guard.set_wall_clock(now);
    act(&mut guard)
}

fn peer_id(peer: &str) -> WfResult<EndpointId> {
    parse_endpoint(peer).ok_or_else(|| invalid("a 32-character peer endpoint is required"))
}

fn refused(error: ResourceError) -> DaemonError {
    match error {
        ResourceError::LimitExceeded(what) => unavailable(format!("limit reached: {what}")),
        ResourceError::InvalidEncoding(what) => invalid(what),
        other => invalid(other.to_string()),
    }
}

fn files_dir(ctx: &Ctx) -> WfResult<&Path> {
    ctx.daemon
        .state_dir
        .as_deref()
        .ok_or_else(|| unavailable("file storage is unavailable on this node"))
}

/// Applies a change to the file store and persists it.
fn update_files<T>(
    ctx: &Ctx,
    change: impl FnOnce(&mut WorkspaceExtrasStore, &Path) -> WfResult<T>,
) -> WfResult<T> {
    let dir = files_dir(ctx)?;
    let mut guard = locked(&ctx.daemon.extras);
    let mut next = guard.clone();
    let out = change(&mut next, dir)?;
    if next != *guard {
        next.save(dir)?;
        *guard = next;
        ctx.changed();
    }
    Ok(out)
}

fn find(ctx: &Ctx, id: &str) -> WfResult<TransferRecord> {
    runtime(ctx, |r| r.transfer(id))
        .filter(|record| !Meta::of(record).hidden)
        .ok_or_else(|| missing("transfer not found"))
}

fn set_meta(ctx: &Ctx, id: &str, meta: &Meta) {
    runtime(ctx, |r| r.set_meta(id, meta.value()));
}

fn share_link(resource: &str) -> String {
    format!("p2p://file/{resource}")
}

impl Transfers {
    /// Re-verifies saved bytes of completed transfers after a restart.
    fn reverify(&self, ctx: &Ctx) {
        let Ok(dir) = files_dir(ctx) else {
            return;
        };
        let mut extras = locked(&ctx.daemon.extras);
        extras.sweep_files(dir);
        let mut corrupt = Vec::new();
        for record in runtime(ctx, |r| r.transfers()) {
            let meta = Meta::of(&record);
            if record.state != TransferState::Complete || meta.attachment_id.is_empty() {
                continue;
            }
            let live = extras
                .file(&meta.attachment_id)
                .is_some_and(|file| file.state != "deleted");
            if !live {
                continue;
            }
            let intact = extras
                .read_file(dir, &meta.attachment_id)
                .is_ok_and(|bytes| digest_hex(&bytes).is_ok_and(|d| d == record.digest));
            if !intact {
                corrupt.push((record.id, meta.attachment_id));
            }
        }
        if corrupt.is_empty() {
            return;
        }
        for (id, file) in &corrupt {
            drop(extras.remove_file(dir, file));
            runtime(ctx, |r| r.mark_corrupt(id));
        }
        drop(extras.save(dir));
        drop(extras);
        ctx.log(
            "warn",
            &format!("{} saved transfer files failed verification", corrupt.len()),
        );
    }

    fn check_room(ctx: &Ctx, size: u64) -> WfResult<()> {
        if ctx.daemon.state_dir.is_some() && !locked(&ctx.daemon.extras).has_room(size) {
            return Err(unavailable("file storage is full"));
        }
        Ok(())
    }

    fn accept(&self, ctx: &Ctx, record: &TransferRecord) -> WfResult<()> {
        if !record.incoming {
            return Err(invalid("only incoming transfers can be accepted"));
        }
        if matches!(
            record.state,
            TransferState::Active | TransferState::Verifying | TransferState::Complete
        ) {
            return Ok(());
        }
        if record.state != TransferState::Pending {
            return Err(invalid("this transfer is no longer pending"));
        }
        if ctx.is_blocked(&record.peer) {
            return Err(denied("this identity is blocked"));
        }
        Self::check_room(ctx, record.size)?;
        runtime(ctx, |r| r.accept_offer(&record.id)).map_err(refused)?;
        ctx.settle(NAME, &record.id, RequestState::Accepted);
        ctx.daemon.wake_transport_worker();
        Ok(())
    }

    fn decline(&self, ctx: &Ctx, record: &TransferRecord, reason: EndReason) -> WfResult<()> {
        if !record.incoming {
            return Err(invalid("only incoming transfers can be declined"));
        }
        if record.state == TransferState::Declined {
            return Ok(());
        }
        if record.state != TransferState::Pending {
            return Err(invalid("this transfer is no longer pending"));
        }
        runtime(ctx, |r| r.consent_decline(&record.id, reason)).map_err(refused)?;
        ctx.settle(
            NAME,
            &record.id,
            if reason == EndReason::Expired {
                RequestState::Expired
            } else {
                RequestState::Declined
            },
        );
        ctx.daemon.wake_transport_worker();
        Ok(())
    }

    fn cancel(&self, ctx: &Ctx, record: &TransferRecord, reason: EndReason) -> WfResult<()> {
        if record.state == TransferState::Cancelled {
            return Ok(());
        }
        if !matches!(record.state, TransferState::Pending | TransferState::Active) {
            return Err(invalid("this transfer can no longer be cancelled"));
        }
        runtime(ctx, |r| r.consent_cancel(&record.id, reason)).map_err(refused)?;
        ctx.settle(NAME, &record.id, RequestState::Cancelled);
        ctx.daemon.wake_transport_worker();
        Ok(())
    }

    /// Decides what happens to a newly arrived offer.
    fn arrive(&self, ctx: &Ctx, record: &TransferRecord) {
        let mut meta = Meta::of(record);
        meta.seen = true;
        if !record.incoming {
            set_meta(ctx, &record.id, &meta);
            return;
        }
        if record.state != TransferState::Pending {
            set_meta(ctx, &record.id, &meta);
            return;
        }
        let auto = locked(&ctx.daemon.contacts).auto_accepts(&record.peer);
        if auto && self.accept(ctx, record).is_ok() {
            meta.auto_accepted = true;
            set_meta(ctx, &record.id, &meta);
            return;
        }
        let request = ctx.request(NewRequest {
            feature: NAME,
            kind: KIND,
            actor: &record.peer,
            target: &record.id,
            summary: &format!("Incoming file: {}", record.name),
            detail: json!({
                "id": record.id,
                "name": record.name,
                "mime": record.mime,
                "size": record.size,
                "purpose": record.purpose,
            }),
            ttl_ms: DEFAULT_TTL_MS,
            ..NewRequest::default()
        });
        match request {
            Ok(request) => {
                meta.request_id = request.id;
                set_meta(ctx, &record.id, &meta);
            }
            Err(DaemonError::Io(_)) => {}
            Err(_) => {
                set_meta(ctx, &record.id, &meta);
                drop(self.decline(ctx, record, EndReason::Storage));
            }
        }
    }

    /// Promotes verified quarantined bytes into saved files.
    fn promote(&self, ctx: &Ctx, state: &State, record: &TransferRecord, bytes: &[u8]) {
        let mut meta = Meta::of(record);
        if ctx.is_blocked(&record.peer) {
            if let Ok(peer) = peer_id(&record.peer) {
                runtime(ctx, |r| r.drop_peer(peer));
            }
            return;
        }
        if meta.discard {
            meta.removed = true;
            meta.hidden = true;
            set_meta(ctx, &record.id, &meta);
            drop(runtime(ctx, |r| r.settle_transfer(&record.id, Ok(false))));
            return;
        }
        if ctx.daemon.state_dir.is_none() {
            drop(runtime(ctx, |r| r.settle_transfer(&record.id, Ok(true))));
            return;
        }
        if meta.linked.is_empty() && !meta.detached && !record.message_id.is_empty() {
            let index = links::Index::load(ctx);
            if let Some(local) = index.inbound(&record.message_id, &record.peer) {
                if state.released.messages.contains(&local) {
                    meta.detached = true;
                } else {
                    meta.linked = local;
                }
            }
        }
        let now = ctx.now();
        let stored = update_files(ctx, |files, dir| {
            if let Some(existing) = files.file_for_transfer(&record.id) {
                return Ok(existing);
            }
            files.store_file(
                dir,
                &NewFile {
                    conversation: &record.peer,
                    received: true,
                    name: &record.name,
                    mime: &record.mime,
                    purpose: &record.purpose,
                    peer: &record.peer,
                    transfer: &record.id,
                    share_link: &share_link(&record.resource_id),
                    message_id: &meta.linked,
                    now,
                },
                bytes,
            )
        });
        match stored {
            Ok(id) => {
                meta.attachment_id = id;
                meta.retries = 0;
                meta.seen = true;
                set_meta(ctx, &record.id, &meta);
                drop(runtime(ctx, |r| r.settle_transfer(&record.id, Ok(false))));
            }
            Err(DaemonError::Io(error)) if meta.retries < STORAGE_RETRIES => {
                if meta.retries == 0 {
                    ctx.log("warn", &format!("cannot store received file: {error}"));
                }
                meta.retries += 1;
                set_meta(ctx, &record.id, &meta);
                runtime(ctx, |r| r.retry_verified(&record.id));
            }
            Err(error) => {
                ctx.log("warn", &format!("received file was not stored: {error}"));
                drop(runtime(ctx, |r| {
                    r.settle_transfer(&record.id, Err(EndReason::Storage))
                }));
            }
        }
    }

    /// Links transfers whose message arrived after them.
    fn link_pending(&self, ctx: &Ctx, state: &State) {
        let waiting: Vec<(TransferRecord, Meta)> = runtime(ctx, |r| r.transfers())
            .into_iter()
            .filter(|t| t.incoming && !t.message_id.is_empty())
            .map(|t| {
                let meta = Meta::of(&t);
                (t, meta)
            })
            .filter(|(_, meta)| meta.linked.is_empty() && !meta.detached && !meta.hidden)
            .collect();
        if waiting.is_empty() {
            return;
        }
        let index = links::Index::load(ctx);
        for (record, mut meta) in waiting {
            let Some(local) = index.inbound(&record.message_id, &record.peer) else {
                continue;
            };
            if state.released.messages.contains(&local) {
                meta.detached = true;
            } else {
                if !meta.attachment_id.is_empty() {
                    let linked = update_files(ctx, |files, _| {
                        if files.has_attachment(&meta.attachment_id) {
                            files.link_file(&meta.attachment_id, &local)?;
                        }
                        Ok(())
                    });
                    if linked.is_err() {
                        continue;
                    }
                }
                meta.linked = local;
            }
            set_meta(ctx, &record.id, &meta);
        }
    }

    fn reconcile(&self, ctx: &Ctx, state: &mut State) {
        let now = ctx.now();
        let records = runtime(ctx, |r| r.transfers());
        let pending: Vec<Request> = ctx
            .requests()
            .into_iter()
            .filter(|r| r.feature == NAME && r.state == RequestState::Pending)
            .collect();
        for request in &pending {
            let live = records
                .iter()
                .any(|t| t.id == request.target && t.state == TransferState::Pending);
            if !live {
                ctx.settle(NAME, &request.target, RequestState::Cancelled);
            }
        }
        for record in &records {
            if record.state.live() && ctx.is_blocked(&record.peer) {
                if let Ok(peer) = peer_id(&record.peer) {
                    runtime(ctx, |r| r.drop_peer(peer));
                }
                continue;
            }
            let meta = Meta::of(record);
            if !meta.seen {
                self.arrive(ctx, record);
            }
            let age = now.saturating_sub(record.created_ms);
            if record.state == TransferState::Pending && record.created_ms > 0 {
                if record.incoming && age > DEFAULT_TTL_MS {
                    drop(self.decline(ctx, record, EndReason::Expired));
                } else if !record.incoming && age > DEFAULT_TTL_MS + 3_600_000 {
                    drop(self.cancel(ctx, record, EndReason::Expired));
                }
            }
        }
        for (record, bytes) in runtime(ctx, |r| r.take_verified()) {
            self.promote(ctx, state, &record, &bytes);
            ctx.daemon.wake_transport_worker();
        }
        let mono = ctx.mono();
        if mono.saturating_sub(state.linked_at) >= LINK_EVERY_MS {
            state.linked_at = mono;
            self.link_pending(ctx, state);
        }
    }
}

impl Feature for Transfers {
    fn name(&self) -> &'static str {
        NAME
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let mut state = locked(&self.state);
        self.operate(ctx, &mut state, op, &args, payload)
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let records = runtime(ctx, |r| r.transfers());
        let count = |wanted: TransferState, incoming: Option<bool>| {
            records
                .iter()
                .filter(|t| t.state == wanted && incoming.is_none_or(|i| i == t.incoming))
                .count()
        };
        json!({
            "pending_incoming": count(TransferState::Pending, Some(true)),
            "pending_outgoing": count(TransferState::Pending, Some(false)),
            "active": count(TransferState::Active, None) + count(TransferState::Verifying, None),
            "limits": ops::limits(),
        })
    }

    fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        let _state = locked(&self.state);
        let record = find(ctx, &request.target)?;
        if accept {
            self.accept(ctx, &record)
        } else {
            self.decline(ctx, &record, EndReason::User)
        }
    }

    fn expired(&self, ctx: &Ctx, request: &Request) {
        let _state = locked(&self.state);
        if let Ok(record) = find(ctx, &request.target)
            && record.state == TransferState::Pending
        {
            drop(self.decline(ctx, &record, EndReason::Expired));
        }
    }

    fn linked(&self, ctx: &Ctx, peer: &str) {
        if let Ok(peer) = peer_id(peer) {
            runtime(ctx, |r| r.peer_linked(peer));
        }
    }

    fn blocked(&self, ctx: &Ctx, peer: &str) {
        let _state = locked(&self.state);
        if let Ok(peer) = peer_id(peer) {
            runtime(ctx, |r| r.drop_peer(peer));
        }
        ctx.changed();
    }

    fn tick(&self, ctx: &Ctx) {
        let mut state = locked(&self.state);
        let mono = ctx.mono();
        let paused = ctx.paused();
        let (revision, progress, verifying) = runtime(ctx, |r| {
            if !paused {
                r.poll(mono);
            }
            let records = r.transfers();
            let progress = records.iter().map(|t| t.progress).sum::<u64>();
            let verifying = records.iter().any(|t| t.state == TransferState::Verifying);
            (r.revision(), progress, verifying)
        });
        let due = mono.saturating_sub(state.linked_at) >= LINK_EVERY_MS;
        if revision != state.revision || verifying || due {
            self.reconcile(ctx, &mut state);
            let after = runtime(ctx, |r| r.revision());
            if after != state.revision {
                state.revision = after;
                ctx.changed();
                ctx.daemon.wake_transport_worker();
            }
        }
        if progress != state.progress && mono.saturating_sub(state.progress_at) >= PROGRESS_EVERY_MS
        {
            state.progress = progress;
            state.progress_at = mono;
            ctx.changed();
        }
    }

    fn suspend(&self, ctx: &Ctx) {
        runtime(ctx, |r| r.flush_quarantine());
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(
            op,
            "cancel" | "decline" | "for_message" | "remove" | "release" | "clear"
        )
    }
}
