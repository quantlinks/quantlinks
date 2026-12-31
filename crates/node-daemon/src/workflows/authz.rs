// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authorization workflows: telemetry consent, the support inbox, scheduled
//! updates, and the owner overview. Legacy RPCs reach the same state through
//! the `DaemonState` hooks below.

#[path = "authz/owner.rs"]
mod owner;
#[path = "authz/support.rs"]
mod support;
#[path = "authz/telemetry.rs"]
mod telemetry;
#[path = "authz/updates.rs"]
mod updates;

use std::cell::RefCell;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use net_api::ApiError;

use super::util::*;
use super::{Ctx, DaemonState, Feature};
use crate::error::DaemonError;

/// State shared by the four features and the legacy RPC hooks.
#[derive(Default)]
pub(crate) struct Shared {
    /// Root token of the launch admin chain and its lease.
    launch: OnceLock<(net_auth::TokenId, net_auth::Lease)>,
    access: Mutex<Weak<crate::access::AccessRuntime>>,
    telemetry: telemetry::Telemetry,
    support: support::Support,
    updates: updates::Updates,
}

/// The verified session behind the current call.
#[derive(Debug, Clone, Default)]
pub(crate) struct Caller {
    /// Stable principal: `operator` for the launch admin chain.
    pub(crate) principal: String,
    /// Leaf token of the session, when the call came through the API.
    pub(crate) token: String,
    /// Reader a delegated consume scope is limited to.
    pub(crate) only_reader: Option<String>,
}

pub(crate) const OPERATOR: &str = "operator";

thread_local! {
    static CALLER: RefCell<Option<Caller>> = const { RefCell::new(None) };
}

/// Caller of the operation running on this thread. In-process calls act as
/// the operator.
fn caller() -> Caller {
    CALLER.with_borrow(Clone::clone).unwrap_or_else(|| Caller {
        principal: OPERATOR.into(),
        ..Caller::default()
    })
}

fn with_caller<T>(caller: Caller, action: impl FnOnce() -> T) -> T {
    struct Reset(Option<Caller>);
    impl Drop for Reset {
        fn drop(&mut self) {
            CALLER.set(self.0.take());
        }
    }
    let _reset = Reset(CALLER.replace(Some(caller)));
    action()
}

fn refused(message: impl Into<String>) -> DaemonError {
    DaemonError::Auth(message.into())
}

fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0_u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Time base used by the telemetry and support runtimes.
fn clock(ctx: &Ctx) -> WfResult<u64> {
    Ok(ctx.now())
}

/// Restores one document without failing daemon startup.
fn restore<T: serde::de::DeserializeOwned + Default>(ctx: &Ctx, name: &str) -> T {
    ctx.load(name).unwrap_or_else(|error| {
        ctx.log("warn", &format!("{name} state was reset: {error}"));
        T::default()
    })
}

impl Shared {
    fn access(&self) -> Option<Arc<crate::access::AccessRuntime>> {
        locked(&self.access).upgrade()
    }

    fn owner_key(&self, ctx: &Ctx) -> WfResult<Option<net_access::PublicKey>> {
        if let Some(access) = self.access() {
            return Ok(Some(access.owner().clone()));
        }
        let Some(dir) = &ctx.daemon.state_dir else {
            return Ok(None);
        };
        crate::access::read_owner_public(dir)
            .map_err(|error| storage(format!("cannot read the owner key: {error}")))
    }

    fn caller_of(&self, chain: &net_auth::VerifiedChain) -> Caller {
        let ids = chain.token_ids();
        let token = ids.last().map(|id| hex(id.as_bytes())).unwrap_or_default();
        let launch = ids.len() == 1
            && self
                .launch
                .get()
                .is_some_and(|(root, _)| ids.first() == Some(root));
        Caller {
            principal: if launch {
                OPERATOR.into()
            } else {
                format!("session:{token}")
            },
            token,
            only_reader: net_api::support_consume_reader(chain),
        }
    }
}

struct Part {
    name: &'static str,
    shared: Arc<Shared>,
}

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let shared = Arc::clone(&ctx.authz);
    shared.telemetry.restore(ctx);
    shared.support.restore(ctx);
    shared.updates.restore(ctx);
    Ok(["telemetry", "support", "updates", "owner"]
        .into_iter()
        .map(|name| -> Arc<dyn Feature> {
            Arc::new(Part {
                name,
                shared: Arc::clone(&shared),
            })
        })
        .collect())
}

impl Feature for Part {
    fn name(&self) -> &'static str {
        self.name
    }

    fn call(
        &self,
        ctx: &Ctx,
        op: &str,
        args: serde_json::Value,
        payload: &[u8],
    ) -> WfResult<super::Reply> {
        let shared = &self.shared;
        match self.name {
            "telemetry" => shared.telemetry.call(shared, ctx, op, args, payload),
            "support" => shared.support.call(shared, ctx, op, args, payload),
            "updates" => shared.updates.call(ctx, op, args, payload),
            _ => owner::call(shared, ctx, op),
        }
    }

    fn snapshot(&self, ctx: &Ctx) -> serde_json::Value {
        match self.name {
            "telemetry" => self.shared.telemetry.snapshot(ctx),
            "support" => self.shared.support.snapshot(ctx),
            "updates" => self.shared.updates.snapshot(ctx),
            _ => owner::snapshot(&self.shared),
        }
    }

    fn receive(&self, ctx: &Ctx, message: super::Inbound) -> WfResult<()> {
        if self.name == "support" {
            self.shared.support.receive(ctx, message)
        } else {
            Err(invalid("unexpected peer message"))
        }
    }

    fn decide(&self, ctx: &Ctx, request: &super::Request, accept: bool) -> WfResult<()> {
        if self.name == "support" {
            self.shared.support.decide(ctx, request, accept)
        } else {
            Err(invalid("this request cannot be decided"))
        }
    }

    fn expects_bulk(&self, ctx: &Ctx, peer: &str, total: u64) -> bool {
        self.name == "support" && self.shared.support.expects_bulk(ctx, peer, total)
    }

    fn tick(&self, ctx: &Ctx) {
        match self.name {
            "updates" => updates::tick(ctx),
            "telemetry" => self.shared.telemetry.tick(ctx),
            _ => {}
        }
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(
            (self.name, op),
            ("telemetry", "revoke") | ("support", "revoke" | "cancel_invite")
        )
    }
}

impl DaemonState {
    fn authz_ctx(&self) -> WfResult<Arc<Ctx>> {
        self.workflow_ctx()
            .ok_or_else(|| unavailable("workflows are not running"))
    }

    /// Records the launch admin token so its holder is the operator.
    pub(crate) fn authz_bind_launch(&self, root: &net_auth::Delegation) {
        if let (Some(ctx), Ok(id)) = (self.workflow_ctx(), root.id())
            && ctx.authz.launch.set((id, root.lease())).is_err()
        {
            ctx.log("warn", "launch token identity was already recorded");
        }
    }

    /// Lets the owner overview read the access runtime.
    pub(crate) fn authz_attach_access(&self, access: &Arc<crate::access::AccessRuntime>) {
        if let Some(ctx) = self.workflow_ctx() {
            *locked(&ctx.authz.access) = Arc::downgrade(access);
            ctx.changed();
        }
    }

    pub(crate) fn authz_dispatch(
        &self,
        chain: &net_auth::VerifiedChain,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<net_api::WorkflowCallResponse, ApiError> {
        let Some(ctx) = self.workflow_ctx() else {
            return self.workflow_dispatch(operation, args_json, payload);
        };
        let caller = ctx.authz.caller_of(chain);
        with_caller(caller, || {
            self.workflow_dispatch(operation, args_json, payload)
        })
    }

    /// Redeems a verified step-up for the legacy consent RPC.
    pub(crate) fn authz_redeem_consent(
        &self,
        scope: &net_telemetry::TelemetryScope,
    ) -> Result<crate::telemetry::TelemetryConsentStatus, ApiError> {
        let ctx = self.authz_ctx()?;
        Ok(ctx.authz.telemetry.redeem(&ctx, scope)?)
    }

    pub(crate) fn authz_forget_consent(&self) {
        if let Some(ctx) = self.workflow_ctx() {
            ctx.authz.telemetry.forget(&ctx);
        }
    }

    /// Verification code derived from this inbox's identity.
    pub(crate) fn authz_support_code(&self) -> Result<u32, DaemonError> {
        let identity = locked(&self.mesh_link_identity).clone().ok_or_else(|| {
            DaemonError::Operation(String::from(
                "node signing identity is unavailable for support invite signing",
            ))
        })?;
        let inbox = locked(&self.support).inbox_id();
        Ok(net_support::inbox_verification_code(
            inbox,
            identity.public_key().as_bytes(),
        ))
    }

    /// Only a session that may itself consume reads can take over a reader
    /// bound to someone else.
    pub(crate) fn authz_may_bind_reader(
        &self,
        chain: &net_auth::VerifiedChain,
        reader_hex: &str,
    ) -> Result<(), ApiError> {
        let ctx = self.authz_ctx()?;
        let reader = super::super::parse_support_id_hex(reader_hex)?;
        let trusted = chain.capabilities().iter().any(|capability| {
            matches!(capability, net_auth::Capability::AdminSession { scope }
                if net_api::scope_covers(scope, net_api::SCOPE_SUPPORT_CONSUME))
        });
        if trusted {
            return Ok(());
        }
        Ok(ctx
            .authz
            .support
            .may_bind(&ctx, &ctx.authz.caller_of(chain), reader)?)
    }

    pub(crate) fn authz_bind_reader(
        &self,
        chain: &net_auth::VerifiedChain,
        reader_hex: &str,
        ttl_seconds: u64,
    ) -> Result<(), ApiError> {
        let ctx = self.authz_ctx()?;
        let reader = super::super::parse_support_id_hex(reader_hex)?;
        let caller = ctx.authz.caller_of(chain);
        Ok(ctx
            .authz
            .support
            .bind_legacy(&ctx, &caller, reader, ttl_seconds)?)
    }

    pub(crate) fn authz_unbind_reader(&self, reader_hex: &str) {
        if let (Some(ctx), Ok(reader)) = (
            self.workflow_ctx(),
            super::super::parse_support_id_hex(reader_hex),
        ) {
            ctx.authz.support.unbind(&ctx, reader);
        }
    }

    pub(crate) fn authz_require_reader(
        &self,
        chain: &net_auth::VerifiedChain,
        reader_hex: &str,
    ) -> Result<(), ApiError> {
        let ctx = self.authz_ctx()?;
        let reader = super::super::parse_support_id_hex(reader_hex)?;
        let caller = ctx.authz.caller_of(chain);
        ctx.authz.support.resolve(&ctx, &caller, Some(reader))?;
        Ok(())
    }

    pub(crate) fn authz_note_plan(
        &self,
        manifest_url: &str,
        signed: &net_update::SignedReleaseManifest,
    ) {
        if let Some(ctx) = self.workflow_ctx() {
            ctx.authz.updates.note_plan(manifest_url, signed);
        }
    }

    pub(crate) fn authz_check_plan(
        &self,
        manifest_url: &str,
        signed: &net_update::SignedReleaseManifest,
    ) -> Result<(), DaemonError> {
        match self.workflow_ctx() {
            Some(ctx) => ctx.authz.updates.check_plan(manifest_url, signed),
            None => Ok(()),
        }
    }
}
