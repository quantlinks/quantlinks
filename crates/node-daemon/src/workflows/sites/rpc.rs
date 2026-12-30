// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bounded request/response exchange over the live workflow channel.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;

use serde_json::{Value, json};

use super::super::util::*;
use super::super::{Ctx, Inbound, Support};
use crate::error::DaemonError;

const DEFAULT_TIMEOUT_MS: u64 = 15_000;
const MAX_TIMEOUT_MS: u64 = 60_000;
const RETRY_MS: u64 = 4_000;
const MAX_PENDING: usize = 32;
/// Local IPC has few workers, so only some may wait on peers at once.
const MAX_LOCAL_WAITERS: usize = 2;
const RATE_WINDOW_MS: u64 = 10_000;
const RATE_LIMIT: u32 = 80;
const MAX_TRACKED_PEERS: usize = 256;

/// Error codes a peer may report.
const PEER_CODES: &[&str] = &[
    "not_found",
    "unpublished",
    "expired",
    "revoked",
    "stale",
    "busy",
    "unavailable",
];

/// A failure with a stable code.
#[derive(Debug, Clone)]
pub(crate) struct Fail {
    pub(crate) code: &'static str,
    pub(crate) message: String,
}

pub(crate) type Res<T> = Result<T, Fail>;

pub(crate) fn fail(code: &'static str, message: impl Into<String>) -> Fail {
    Fail {
        code,
        message: message.into(),
    }
}

impl From<DaemonError> for Fail {
    fn from(error: DaemonError) -> Self {
        match error {
            DaemonError::Config(message) => fail("invalid_request", message),
            DaemonError::PolicyRefused(message) => fail("denied", message),
            DaemonError::Unsupported(message) => fail("unavailable", message),
            DaemonError::Operation(message) => fail("not_found", message),
            other => fail("internal", other.to_string()),
        }
    }
}

impl From<Fail> for DaemonError {
    fn from(error: Fail) -> Self {
        let message = format!("[{}] {}", error.code, error.message);
        match error.code {
            "invalid_request" | "invalid_link" | "invalid_path" | "too_large" => invalid(message),
            "blocked" | "denied" | "verification_failed" | "rollback" => denied(message),
            "not_found" | "asset_not_found" | "unpublished" | "expired" | "revoked" => {
                missing(message)
            }
            "internal" => storage(message),
            _ => unavailable(message),
        }
    }
}

pub(crate) fn peer_code(code: &str) -> &'static str {
    PEER_CODES
        .iter()
        .find(|known| **known == code)
        .copied()
        .unwrap_or("unavailable")
}

pub(crate) fn describe(code: &'static str) -> Fail {
    let message = match code {
        "not_found" => "not found or not available to this node",
        "unpublished" => "the publisher removed this site",
        "expired" => "this share link has expired",
        "revoked" => "the publisher revoked this share link",
        "stale" => "the content changed while it was being fetched",
        "busy" => "the publisher is busy; try again shortly",
        _ => "the publisher could not serve this content",
    };
    fail(code, message)
}

/// Absolute monotonic deadline for one local operation.
#[derive(Clone, Copy)]
pub(crate) struct Deadline(pub(crate) u64);

impl Deadline {
    pub(crate) fn from_args(ctx: &Ctx, args: &Value) -> Self {
        let wait = args
            .get("timeout_ms")
            .and_then(Value::as_u64)
            .unwrap_or(DEFAULT_TIMEOUT_MS)
            .clamp(200, MAX_TIMEOUT_MS);
        Self(ctx.mono() + wait)
    }

    pub(crate) fn after(ctx: &Ctx, ms: u64) -> Self {
        Self(ctx.mono() + ms)
    }
}

pub(crate) struct Answer {
    pub(crate) body: Value,
    pub(crate) payload: Vec<u8>,
}

struct Pending {
    peer: String,
    answer: Option<Res<Answer>>,
}

#[derive(Default)]
pub(crate) struct Rpc {
    pending: Mutex<BTreeMap<String, Pending>>,
    ready: Condvar,
    waiters: AtomicUsize,
    rates: Mutex<BTreeMap<String, (u64, u32)>>,
}

/// Holds one of the few slots for local calls waiting on a peer.
pub(crate) struct Waiter<'a>(&'a AtomicUsize);

impl Drop for Waiter<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Relaxed);
    }
}

pub(crate) fn reachable(ctx: &Ctx, peer: &str) -> Res<()> {
    if ctx.is_blocked(peer) {
        return Err(fail("blocked", "this identity is blocked"));
    }
    if ctx.paused() {
        return Err(fail("paused", "networking is paused"));
    }
    match ctx.peer_support(peer) {
        Support::Ready => Ok(()),
        Support::Unsupported => Err(fail(
            "peer_unsupported",
            "this peer runs an older version that does not support this feature",
        )),
        Support::Offline => Err(fail("peer_offline", "the publisher is not connected")),
    }
}

impl Rpc {
    pub(crate) fn waiter(&self) -> Res<Waiter<'_>> {
        if self.waiters.fetch_add(1, Ordering::Relaxed) >= MAX_LOCAL_WAITERS {
            self.waiters.fetch_sub(1, Ordering::Relaxed);
            return Err(fail("busy", "other fetches are in progress; try again"));
        }
        Ok(Waiter(&self.waiters))
    }

    /// Sends a request and waits on the calling thread.
    pub(crate) fn call(
        &self,
        ctx: &Ctx,
        peer: &str,
        feature: &str,
        op: &str,
        mut body: Value,
        deadline: Deadline,
    ) -> Res<Answer> {
        if std::thread::current().name() == Some("ql-workflows") {
            return Err(fail("internal", "cannot wait on the workflow worker"));
        }
        reachable(ctx, peer)?;
        let id = random_id()?;
        body["rid"] = json!(id);
        {
            let mut pending = locked(&self.pending);
            if pending.len() >= MAX_PENDING {
                return Err(fail("busy", "too many fetches in progress"));
            }
            pending.insert(
                id.clone(),
                Pending {
                    peer: peer.to_owned(),
                    answer: None,
                },
            );
        }
        let result = self.wait(ctx, peer, feature, op, &body, &id, deadline);
        locked(&self.pending).remove(&id);
        result
    }

    #[allow(clippy::too_many_arguments, reason = "internal wait loop")]
    fn wait(
        &self,
        ctx: &Ctx,
        peer: &str,
        feature: &str,
        op: &str,
        body: &Value,
        id: &str,
        deadline: Deadline,
    ) -> Res<Answer> {
        let mut next_send = 0;
        loop {
            let now = ctx.mono();
            if now >= deadline.0 {
                return Err(fail("timeout", "the publisher did not answer in time"));
            }
            if now >= next_send {
                reachable(ctx, peer)?;
                drop(ctx.send_once(peer, feature, op, body.clone(), &[]));
                next_send = now + RETRY_MS;
            }
            let mut pending = locked(&self.pending);
            if let Some(answer) = pending.get_mut(id).and_then(|p| p.answer.take()) {
                return answer;
            }
            let wait = deadline.0.min(next_send).saturating_sub(now).min(500);
            drop(
                self.ready
                    .wait_timeout(pending, Duration::from_millis(wait.max(1))),
            );
        }
    }

    /// Completes a pending request. Answers from other peers are ignored.
    pub(crate) fn complete(&self, message: Inbound) {
        let id = opt_arg(&message.body, "rid").to_owned();
        let mut pending = locked(&self.pending);
        let Some(entry) = pending.get_mut(&id) else {
            return;
        };
        if entry.peer != message.from || entry.answer.is_some() {
            return;
        }
        let code = opt_arg(&message.body, "error");
        entry.answer = Some(if code.is_empty() {
            Ok(Answer {
                body: message.body,
                payload: message.payload,
            })
        } else {
            Err(describe(peer_code(code)))
        });
        self.ready.notify_all();
    }

    pub(crate) fn abort(&self, peer: Option<&str>, code: &'static str, message: &str) {
        for entry in locked(&self.pending).values_mut() {
            if peer.is_none_or(|peer| peer == entry.peer) && entry.answer.is_none() {
                entry.answer = Some(Err(fail(code, message)));
            }
        }
        self.ready.notify_all();
    }

    /// Admits one inbound request under a per-peer budget.
    pub(crate) fn admit(&self, ctx: &Ctx, peer: &str) -> bool {
        let now = ctx.mono();
        let mut rates = locked(&self.rates);
        if rates.len() >= MAX_TRACKED_PEERS && !rates.contains_key(peer) {
            rates.retain(|_, (start, _)| now.saturating_sub(*start) < RATE_WINDOW_MS);
            if rates.len() >= MAX_TRACKED_PEERS {
                return false;
            }
        }
        let entry = rates.entry(peer.to_owned()).or_insert((now, 0));
        if now.saturating_sub(entry.0) >= RATE_WINDOW_MS {
            *entry = (now, 0);
        }
        entry.1 += 1;
        entry.1 <= RATE_LIMIT
    }
}

/// Serves one inbound request and sends the answer.
pub(crate) fn serve(
    rpc: &Rpc,
    ctx: &Ctx,
    feature: &str,
    message: &Inbound,
    handler: impl FnOnce() -> Result<(Value, Vec<u8>), &'static str>,
) -> WfResult<()> {
    let id = arg(&message.body, "rid")?;
    if !is_hex(id, 32) {
        return Err(invalid("bad request id"));
    }
    let outcome = if rpc.admit(ctx, &message.from) {
        handler()
    } else {
        Err("busy")
    };
    let (mut body, payload) = match outcome {
        Ok(answer) => answer,
        Err(code) => (json!({ "error": code }), Vec::new()),
    };
    body["rid"] = json!(id);
    drop(ctx.send_once(&message.from, feature, "answer", body, &payload));
    Ok(())
}
