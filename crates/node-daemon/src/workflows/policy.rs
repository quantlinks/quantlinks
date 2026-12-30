// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identity policy commands and legacy migration.

use serde_json::{Value, json};

use super::core_state::RequestState;
use super::util::*;
use super::{Ctx, DaemonState, Feature, Reply, unknown};

/// Imports blocks from the retired renderer-owned document. Unsigned VPN,
/// media, and site records and name-based trust grants are discarded.
pub(crate) fn migrate_legacy(ctx: &Ctx) -> WfResult<()> {
    let legacy = locked(&ctx.daemon.extras).workflows_json().to_owned();
    if legacy.is_empty() {
        return Ok(());
    }
    let parsed: Value = serde_json::from_str(&legacy).unwrap_or(Value::Null);
    let now = ctx.now();
    ctx.update_contacts(|contacts| {
        for peer in parsed
            .get("blockedPeers")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            drop(contacts.set_identity_blocked(peer, true, now));
        }
        Ok(())
    })?;
    let mut extras = locked(&ctx.daemon.extras);
    extras.clear_workflows_json();
    if let Some(dir) = &ctx.daemon.state_dir {
        extras.save(dir)?;
    }
    Ok(())
}

impl Ctx {
    /// Mutates and persists the contact store.
    pub(crate) fn update_contacts<T>(
        &self,
        change: impl FnOnce(&mut crate::workspace::ContactStore) -> WfResult<T>,
    ) -> WfResult<T> {
        let mut contacts = locked(&self.daemon.contacts);
        let mut next = contacts.clone();
        let out = change(&mut next)?;
        if let Some(dir) = &self.daemon.state_dir {
            next.save(dir)?;
        }
        *contacts = next;
        self.changed();
        Ok(out)
    }

    /// Ends everything in flight with a newly blocked peer.
    pub(crate) fn enforce_block(&self, peer: &str) {
        self.settle_where(RequestState::Cancelled, |r| r.actor == peer);
        self.withdraw_where(|entry| entry.peer == peer);
        {
            let mut core = locked(&self.core);
            core.once.retain(|(to, _)| to != peer);
            core.datagrams.retain(|(to, _)| to != peer);
        }
        for feature in self.features() {
            feature.blocked(self, peer);
        }
        self.changed();
    }
}

impl DaemonState {
    pub(crate) fn enforce_workflow_block(&self, peer: &str) {
        if let Some(ctx) = self.workflow_ctx() {
            ctx.enforce_block(peer);
        }
    }
}

pub(crate) struct Policy;

impl Policy {
    fn list(ctx: &Ctx) -> Value {
        let contacts = locked(&ctx.daemon.contacts);
        let policy = contacts.policy();
        let mut blocked: Vec<Value> = policy
            .blocked
            .iter()
            .map(|(peer, since)| {
                json!({
                    "peer": peer,
                    "authenticated": true,
                    "since_ms": since,
                    "name": contacts.find_identity(peer).map(|c| c.petname.clone()),
                })
            })
            .collect();
        let mut names = policy.blocked_names.clone();
        names.extend(
            contacts
                .contacts()
                .iter()
                .filter(|c| c.blocked && c.identity().is_none())
                .map(|c| c.peer.clone()),
        );
        blocked.extend(names.into_iter().map(|peer| {
            json!({
                "peer": peer,
                "authenticated": false,
                "since_ms": 0,
                "name": contacts.find(&peer).map(|c| c.petname.clone()),
            })
        }));
        json!({ "blocked": blocked, "auto_accept": policy.auto_accept })
    }

    fn set(ctx: &Ctx, args: &Value, blocked: bool) -> WfResult<Reply> {
        let peer = arg(args, "peer")?.trim().to_owned();
        if blocked && endpoint(&peer).is_ok_and(|id| id == ctx.me()) {
            return Err(invalid("this node cannot block itself"));
        }
        let now = ctx.now();
        let identity = ctx.update_contacts(|contacts| {
            let identity = endpoint(&peer)
                .ok()
                .or_else(|| contacts.find(&peer).and_then(|c| c.identity()));
            contacts.set_identity_blocked(&peer, blocked, now)?;
            Ok(identity)
        })?;
        if blocked && let Some(identity) = identity {
            ctx.enforce_block(&identity);
        }
        Ok(Self::list(ctx).into())
    }
}

impl Feature for Policy {
    fn name(&self) -> &'static str {
        "policy"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        Self::list(ctx)
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "list" => Ok(Self::list(ctx).into()),
            "block" => Self::set(ctx, &args, true),
            "unblock" => Self::set(ctx, &args, false),
            "auto_accept" => {
                let peer = endpoint(arg(&args, "peer")?)?;
                let enabled = args
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .ok_or_else(|| invalid("enabled is required"))?;
                ctx.update_contacts(|contacts| contacts.set_auto_accept(&peer, enabled))?;
                Ok(Self::list(ctx).into())
            }
            _ => Err(unknown(op)),
        }
    }
}
