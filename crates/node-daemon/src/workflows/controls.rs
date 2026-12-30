// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Delegation records and workload controls that act on real services.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use super::super::TimeConfidence;
use net_api::{DelegationRecord, OperationHandle};
use serde_json::{Value, json};

use super::super::{DaemonInner, push_event, push_log};
use super::status::codes::coded;
use super::util::*;
use super::{Ctx, DaemonState, Feature, Inbound, Reply, Request, unknown};
use crate::error::DaemonError;
use crate::host::NetworkIntent;
use crate::workloads::gating::{PluginContext, stopped_error};
use crate::workloads::{
    WORKLOAD_BLOB_STORE, WORKLOAD_CONTROL_PLANE, WORKLOAD_DTN_CUSTODY, WORKLOAD_MEDIA_ENGINE,
    WORKLOAD_PLUGIN_HOST, WORKLOAD_RELAY_CORE, WORKLOAD_SITE_GATEWAY, WORKLOAD_SYNC_ROOM,
    WORKLOAD_TUN_VPN, ensure_workload_allowed,
};

pub(crate) fn open(_ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    Ok(vec![Arc::new(Controls)])
}

// ---- delegations ----

/// Accepted actions: wire value, canonical value, and a plain description.
const ACTIONS: [(&str, &str, &str); 8] = [
    ("read-files", "read-files", "Read files"),
    ("write-files", "write-files", "Change files"),
    ("send-media", "send-media", "Send media"),
    ("read-site", "read-site", "Read a site"),
    ("write-site", "write-site", "Change a site"),
    ("send-message", "send-message", "Send messages"),
    ("message.send", "send-message", "Send messages"),
    ("read-messages", "read-messages", "Read messages"),
];
const ROLES: [&str; 3] = ["root", "device", "plugin"];
const GENDERS: [&str; 4] = ["", "masculine", "feminine", "other"];
const MAX_HOPS: usize = 8;
const MAX_SCOPES: usize = 32;

fn action(name: &str) -> Option<(&'static str, &'static str)> {
    ACTIONS
        .iter()
        .find(|(wire, ..)| *wire == name)
        .map(|(_, canonical, label)| (*canonical, *label))
}

fn field(value: &str, max: usize, what: &str, required: bool) -> WfResult<()> {
    if required && value.trim().is_empty() {
        return Err(invalid(format!("delegation {what} is required")));
    }
    if value.len() > max || value.chars().any(char::is_control) {
        return Err(invalid(format!(
            "delegation {what} must be at most {max} printable bytes"
        )));
    }
    Ok(())
}

/// Checks a caller-supplied delegation record before it is stored.
pub(crate) fn validate_delegation(record: &DelegationRecord) -> WfResult<()> {
    field(&record.requester, 256, "requester", true)?;
    if !GENDERS.contains(&record.gender.as_str()) {
        return Err(invalid(
            "delegation gender must be masculine, feminine, other, or empty",
        ));
    }
    let effect = record
        .effect
        .as_ref()
        .ok_or_else(|| invalid("delegation effect is required"))?;
    if action(&effect.action).is_none() {
        let known: Vec<&str> = ACTIONS.iter().map(|(wire, ..)| *wire).collect();
        return Err(invalid(format!(
            "unknown delegation action; expected one of {}",
            known.join(", ")
        )));
    }
    field(&effect.resource, 512, "resource", true)?;
    if record.provenance.len() > MAX_HOPS {
        return Err(invalid("delegation provenance is too long"));
    }
    for (index, hop) in record.provenance.iter().enumerate() {
        if !ROLES.contains(&hop.role.as_str()) {
            return Err(invalid(
                "unknown delegation role; expected root, device, or plugin",
            ));
        }
        if (index == 0) != (hop.role == "root") {
            return Err(invalid(
                "delegation provenance must start with its only root",
            ));
        }
        field(&hop.signer, 256, "signer", true)?;
    }
    if record.scopes.len() > MAX_SCOPES {
        return Err(invalid("too many delegation scopes"));
    }
    for scope in &record.scopes {
        field(scope, 128, "scope", true)?;
    }
    if let Some(disclosure) = &record.disclosure {
        field(&disclosure.encoding, 64, "encoding", false)?;
        field(&disclosure.cid, 256, "cid", false)?;
        field(&disclosure.byte_range, 64, "byte range", false)?;
    }
    Ok(())
}

fn delegation_view(record: &DelegationRecord, now: u64) -> Value {
    let effect = record.effect.clone().unwrap_or_default();
    let (canonical, label) = action(&effect.action).unwrap_or(("unknown", "Unknown action"));
    let provenance: Vec<Value> = record
        .provenance
        .iter()
        .map(|hop| {
            let role = if ROLES.contains(&hop.role.as_str()) {
                hop.role.as_str()
            } else {
                "unknown"
            };
            json!({ "role": role, "raw_role": hop.role, "signer": hop.signer })
        })
        .collect();
    json!({
        "id": record.id,
        "requester": record.requester,
        "gender": if record.gender.is_empty() { "other" } else { record.gender.as_str() },
        "action": canonical,
        "raw_action": effect.action,
        "action_label": label,
        "resource": effect.resource,
        "expires_at_ms": effect.expires_at_ms,
        "expired": effect.expires_at_ms != 0 && effect.expires_at_ms <= now,
        "provenance": provenance,
        "scopes": record.scopes,
        "disclosure": record.disclosure.as_ref().map(|d| json!({
            "encoding": d.encoding, "cid": d.cid, "byte_range": d.byte_range,
        })),
        "valid": validate_delegation(record).is_ok(),
        "grants_authority": false,
    })
}

// ---- workloads ----

/// What stopping each workload turns off.
fn describe(id: &str) -> (&'static str, &'static str) {
    match id {
        WORKLOAD_CONTROL_PLANE => (
            "Local control of this node",
            "The control plane carries every command, including the one that would start it again. Use lifecycle.shutdown to stop the node.",
        ),
        WORKLOAD_SITE_GATEWAY => ("Site hosting, the site gateway, and share links", ""),
        WORKLOAD_BLOB_STORE => ("Verified blob storage", ""),
        WORKLOAD_SYNC_ROOM => ("Sync rooms and shared folders", ""),
        WORKLOAD_MEDIA_ENGINE => ("Calls and media sessions", ""),
        WORKLOAD_PLUGIN_HOST => ("Running plugins", ""),
        WORKLOAD_DTN_CUSTODY => ("Store-and-forward custody and the radio bridge", ""),
        WORKLOAD_RELAY_CORE => ("Forwarding traffic for other nodes", ""),
        WORKLOAD_TUN_VPN => (
            "VPN tunnels and routes. An armed kill switch stays in place.",
            "",
        ),
        _ => ("", "This workload has no backing service."),
    }
}

/// Workflow feature namespaces served by each workload.
fn gated_features(id: &str) -> &'static [&'static str] {
    match id {
        WORKLOAD_SITE_GATEWAY => &["sites", "shares"],
        WORKLOAD_SYNC_ROOM => &["sync"],
        WORKLOAD_MEDIA_ENGINE => &["media"],
        WORKLOAD_TUN_VPN => &["vpn"],
        _ => &[],
    }
}

const GATED: [&str; 4] = [
    WORKLOAD_SITE_GATEWAY,
    WORKLOAD_SYNC_ROOM,
    WORKLOAD_MEDIA_ENGINE,
    WORKLOAD_TUN_VPN,
];

/// Shared flags for the wrapped features.
#[derive(Default)]
pub(crate) struct Gates {
    flags: [AtomicBool; 4],
    serial: Mutex<()>,
}

impl Gates {
    fn flag(&self, id: &str) -> Option<&AtomicBool> {
        GATED
            .iter()
            .position(|gated| *gated == id)
            .and_then(|index| self.flags.get(index))
    }

    fn set(&self, id: &str, stopped: bool) {
        if let Some(flag) = self.flag(id) {
            flag.store(stopped, Ordering::Relaxed);
        }
    }

    fn stopped(&self, id: &str) -> bool {
        self.flag(id)
            .is_some_and(|flag| flag.load(Ordering::Relaxed))
    }
}

/// Wraps features backed by a workload so stopping it also stops them.
pub(crate) fn gate_features(list: Vec<Arc<dyn Feature>>) -> Vec<Arc<dyn Feature>> {
    list.into_iter()
        .map(|feature| {
            let owner = GATED
                .iter()
                .copied()
                .find(|id| gated_features(id).contains(&feature.name()));
            match owner {
                Some(workload) => {
                    let gated: Arc<dyn Feature> = Arc::new(Gated { feature, workload });
                    gated
                }
                None => feature,
            }
        })
        .collect()
}

struct Gated {
    feature: Arc<dyn Feature>,
    workload: &'static str,
}

impl Gated {
    fn off(&self, ctx: &Ctx) -> bool {
        ctx.workload_gates.stopped(self.workload)
    }

    fn check(&self, ctx: &Ctx) -> WfResult<()> {
        if self.off(ctx) {
            Err(stopped_error(self.workload))
        } else {
            Ok(())
        }
    }
}

impl Feature for Gated {
    fn name(&self) -> &'static str {
        self.feature.name()
    }
    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        if !self.feature.allowed_when_stopped(op) {
            self.check(ctx)?;
        }
        self.feature.call(ctx, op, args, payload)
    }
    fn snapshot(&self, ctx: &Ctx) -> Value {
        self.feature.snapshot(ctx)
    }
    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        // Dropped, because holding it would stall other traffic from the peer.
        self.check(ctx)?;
        self.feature.receive(ctx, message)
    }
    fn datagram(&self, ctx: &Ctx, from: &str, bytes: &[u8]) {
        if !self.off(ctx) {
            self.feature.datagram(ctx, from, bytes);
        }
    }
    fn decide(&self, ctx: &Ctx, request: &Request, accept: bool) -> WfResult<()> {
        if accept {
            self.check(ctx)?;
        }
        self.feature.decide(ctx, request, accept)
    }
    fn expired(&self, ctx: &Ctx, request: &Request) {
        self.feature.expired(ctx, request);
    }
    fn linked(&self, ctx: &Ctx, peer: &str) {
        if !self.off(ctx) {
            self.feature.linked(ctx, peer);
        }
    }
    fn unlinked(&self, ctx: &Ctx, peer: &str) {
        self.feature.unlinked(ctx, peer);
    }
    fn blocked(&self, ctx: &Ctx, peer: &str) {
        self.feature.blocked(ctx, peer);
    }
    fn tick(&self, ctx: &Ctx) {
        if !self.off(ctx) {
            self.feature.tick(ctx);
        }
    }
    fn pump(&self, ctx: &Ctx) -> bool {
        !self.off(ctx) && self.feature.pump(ctx)
    }
    fn suspend(&self, ctx: &Ctx) {
        self.feature.suspend(ctx);
    }
    fn expects_bulk(&self, ctx: &Ctx, peer: &str, total: u64) -> bool {
        !self.off(ctx) && self.feature.expects_bulk(ctx, peer, total)
    }
    fn allowed_when_stopped(&self, op: &str) -> bool {
        self.feature.allowed_when_stopped(op)
    }
}

/// Host intent while the tunnel workload is stopped.
fn idle_intent(intent: &NetworkIntent) -> NetworkIntent {
    let mut idle = NetworkIntent::empty();
    idle.firewall_enabled = intent.firewall_enabled;
    idle
}

impl DaemonState {
    pub(crate) fn workload_is_stopped(&self, id: &str) -> bool {
        locked(&self.services).workload_stopped(id)
    }

    /// Applies host intent, holding back tunnel state while it is stopped.
    pub(in crate::service) fn apply_host_intent(
        &self,
        inner: &mut DaemonInner,
        intent: &NetworkIntent,
    ) -> WfResult<()> {
        if self.workload_is_stopped(WORKLOAD_TUN_VPN) {
            inner.host.apply_network_state(&idle_intent(intent))
        } else {
            inner.host.apply_network_state(intent)
        }
    }

    fn stop_service(&self, id: &str) -> WfResult<()> {
        if id == WORKLOAD_TUN_VPN && !self.workload_is_stopped(id) {
            let mut inner = self.lock()?;
            let intent = NetworkIntent::from_document(&inner.config);
            if intent != NetworkIntent::empty() {
                inner.host.apply_network_state(&idle_intent(&intent))?;
            }
        }
        self.with_services(|services| services.stop_workload(id))?;
        match id {
            WORKLOAD_RELAY_CORE => locked(&self.mesh).set_relay_suspended(true),
            WORKLOAD_TUN_VPN => locked(&self.fastpath).set_suspended(true),
            _ => {}
        }
        Ok(())
    }

    fn start_service(&self, id: &str, restore_host: bool) -> WfResult<Vec<String>> {
        if !self.workload_is_stopped(id) {
            return Ok(Vec::new());
        }
        let (role, config, now) = {
            let mut inner = self.lock()?;
            if id == WORKLOAD_TUN_VPN && restore_host {
                let intent = NetworkIntent::from_document(&inner.config);
                if intent != NetworkIntent::empty() {
                    inner.host.apply_network_state(&intent)?;
                }
            }
            (
                inner.role,
                inner.config.clone(),
                inner.clock_ms.max(inner.virtual_ms),
            )
        };
        let time = TimeConfidence::new(now / 1000, 250)
            .map_err(|error| DaemonError::Operation(error.to_string()))?;
        let revocations = locked(&self.revocations).clone();
        let plugins = PluginContext {
            role,
            envelope: config.node.preset.to_intent_preset().default_envelope(),
            time: &time,
            revocations: &revocations,
        };
        let shared = Arc::clone(&self.services);
        let mut warnings: Vec<String> = self
            .with_services(|services| services.start_workload(id, &shared, &plugins))?
            .into_iter()
            .map(|plugin| format!("plugin {plugin} did not restart"))
            .collect();
        match id {
            WORKLOAD_RELAY_CORE => locked(&self.mesh).set_relay_suspended(false),
            WORKLOAD_TUN_VPN => locked(&self.fastpath).set_suspended(false),
            WORKLOAD_DTN_CUSTODY => {
                if let Err(error) = self.with_services(|s| s.reopen_radio(&config.radio)) {
                    warnings.push(format!("radio: {error}"));
                }
            }
            _ => {}
        }
        Ok(warnings)
    }

    fn notify_features(&self, explicit: Option<&Ctx>, id: &str, stopped: bool) {
        let owned;
        let ctx = if let Some(ctx) = explicit {
            ctx
        } else {
            let Some(ctx) = self.workflow_ctx() else {
                return;
            };
            owned = ctx;
            &owned
        };
        ctx.workload_gates.set(id, stopped);
        let peers = if stopped {
            Vec::new()
        } else {
            ctx.online_peers()
        };
        for name in gated_features(id) {
            let Some(feature) = ctx.feature(name) else {
                continue;
            };
            if stopped {
                feature.suspend(ctx);
            } else {
                for peer in &peers {
                    feature.linked(ctx, peer);
                }
            }
        }
        ctx.changed();
    }

    /// Restores every stopped workload after an emergency stop is cleared.
    pub(crate) fn release_all_workloads(&self) -> WfResult<()> {
        self.release_all_workloads_with(None)
    }

    pub(crate) fn release_all_workloads_with(&self, ctx: Option<&Ctx>) -> WfResult<()> {
        if !locked(&self.services).any_workload_stopped() {
            return Ok(());
        }
        let role = self.lock()?.role;
        for id in crate::workloads::workload_ids_for_role(role) {
            if self.workload_is_stopped(id) {
                self.start_service(id, false)?;
                self.notify_features(ctx, id, false);
            }
        }
        Ok(())
    }

    /// Runs a workload action against both the service and the supervisor.
    pub(crate) fn gated_workload_action(
        &self,
        id: &str,
        action: &str,
    ) -> WfResult<(OperationHandle, Vec<String>)> {
        self.gated_workload_action_with(None, id, action)
    }

    pub(crate) fn gated_workload_action_with(
        &self,
        ctx: Option<&Ctx>,
        id: &str,
        action: &str,
    ) -> WfResult<(OperationHandle, Vec<String>)> {
        let owned_ctx = self.workflow_ctx();
        let gate_ctx = ctx.or(owned_ctx.as_deref());
        let _serial = gate_ctx.map(|ctx| locked(&ctx.workload_gates.serial));
        let (from, latched, now) = {
            let inner = self.lock()?;
            ensure_workload_allowed(inner.role, id)?;
            let from = inner
                .supervisor
                .state(id)
                .map(|state| state.name().to_owned())
                .ok_or_else(|| missing(format!("unknown workload {id}")))?;
            (
                from,
                inner.supervisor.is_emergency_stopped(),
                inner.clock_ms.max(inner.virtual_ms),
            )
        };
        if !matches!(action, "start" | "stop" | "restart") {
            return Err(missing(format!("unsupported workload action {action}")));
        }
        if latched {
            if action == "stop" {
                return Ok((
                    self.record_workload_action(id, action, &from, now)?,
                    Vec::new(),
                ));
            }
            return Err(DaemonError::Supervisor("emergency stop is latched".into()));
        }
        let (_, required) = describe(id);
        if !required.is_empty() && action != "start" {
            return Err(DaemonError::Supervisor(format!(
                "workload {id} cannot be stopped: {required}"
            )));
        }
        if action != "start" {
            self.stop_service(id)?;
            self.notify_features(gate_ctx, id, true);
        }
        let mut warnings = Vec::new();
        if action != "stop" {
            match self.start_service(id, true) {
                Ok(list) => warnings = list,
                Err(error) => {
                    // Keep the supervisor in step with the service.
                    drop(self.record_workload_action(id, "stop", &from, now));
                    return Err(error);
                }
            }
            if from != "running" || action == "restart" {
                self.notify_features(gate_ctx, id, false);
            }
        }
        let handle = self.record_workload_action(id, action, &from, now)?;
        if !warnings.is_empty() {
            let mut inner = self.lock()?;
            for warning in &warnings {
                push_log(&mut inner, "warn", warning);
            }
        }
        Ok((handle, warnings))
    }

    fn record_workload_action(
        &self,
        id: &str,
        action: &str,
        from: &str,
        now: u64,
    ) -> WfResult<OperationHandle> {
        let mut inner = self.lock()?;
        let state = Self::apply_workload_action(&mut inner.supervisor, id, action, now)?;
        let health = if matches!(state, net_supervisor::WorkloadState::Running) {
            net_supervisor::HealthStatus::Healthy
        } else {
            net_supervisor::HealthStatus::Unhealthy(format!("workload {action}"))
        };
        drop(inner.supervisor.record_health(id, health));
        drop(inner.supervisor.record_resources(
            id,
            net_supervisor::ResourceSample {
                cpu_permille: 0,
                memory_bytes: 0,
                fuel_used: 0,
            },
            now,
        ));
        inner.next_operation = inner.next_operation.saturating_add(1);
        let operation_id = format!("workload-{}", inner.next_operation);
        let operation = OperationHandle {
            operation_id: operation_id.clone(),
            kind: format!("{action}:{id}"),
            state: "completed".into(),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        };
        inner.operations.insert(operation_id, operation.clone());
        let to = state.name().to_owned();
        push_log(
            &mut inner,
            "info",
            &format!("workload action id={id} action={action} state={to}"),
        );
        push_event(
            &mut inner,
            net_api::EventClass::WorkloadTransition,
            |event| {
                event.workload = Some(net_api::WorkloadTransitionEvent {
                    workload_id: id.into(),
                    kind: "workload".into(),
                    from_state: from.into(),
                    to_state: to.clone(),
                    cause: String::new(),
                });
            },
        );
        super::super::notify(
            &mut inner,
            &super::super::ObservabilityEvent::WorkloadAction {
                workload_id: id.into(),
                action: action.into(),
                state: to,
            },
        );
        Ok(operation)
    }

    fn workload_views(&self) -> WfResult<Vec<Value>> {
        let (list, latched) = {
            let inner = self.lock()?;
            (
                inner.supervisor.workloads(),
                inner.supervisor.is_emergency_stopped(),
            )
        };
        let services = locked(&self.services);
        Ok(list
            .into_iter()
            .map(|w| {
                let (affects, required) = describe(&w.id);
                let stoppable = required.is_empty();
                let running = w.state.name() == "running";
                let actions: &[&str] = match (latched, stoppable, running) {
                    (true, ..) | (false, false, true) => &[],
                    (false, false, false) | (false, true, false) => &["start"],
                    (false, true, true) => &["stop", "restart"],
                };
                json!({
                    "id": w.id,
                    "kind": w.kind.name(),
                    "state": w.state.name(),
                    "cause": w.last_cause.unwrap_or_default(),
                    "restart_count": w.restart_count,
                    "stoppable": stoppable,
                    "required_reason": required,
                    "affects": affects,
                    "features": gated_features(&w.id),
                    "backed": services.workload_backed(&w.id),
                    "actions": actions,
                })
            })
            .collect())
    }

    /// Removes a delegation record. Returns whether one existed.
    pub(crate) fn dismiss_delegation(&self, id: &str) -> WfResult<bool> {
        let mut inner = self.lock()?;
        let Some(index) = inner.delegations.iter().position(|d| d.id == id) else {
            return Ok(false);
        };
        let removed = inner.delegations.remove(index);
        if let Err(error) =
            super::super::persist_delegations(self.state_dir.as_deref(), &inner.delegations)
        {
            inner.delegations.insert(index, removed);
            return Err(error);
        }
        push_log(&mut inner, "info", &format!("delegation dismissed id={id}"));
        Ok(true)
    }
}

struct Controls;

impl Feature for Controls {
    fn name(&self) -> &'static str {
        "controls"
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        op == "delegations.dismiss"
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        let Ok(inner) = ctx.daemon.lock() else {
            return Value::Null;
        };
        let stopped: Vec<String> = inner
            .supervisor
            .workloads()
            .into_iter()
            .filter(|w| w.state.name() != "running")
            .map(|w| w.id)
            .collect();
        json!({ "delegations": inner.delegations.len(), "stopped_workloads": stopped })
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        let daemon = &ctx.daemon;
        match op {
            "delegations.list" => {
                let now = ctx.now();
                let list: Vec<Value> = daemon
                    .lock()?
                    .delegations
                    .iter()
                    .map(|record| delegation_view(record, now))
                    .collect();
                let mut actions: Vec<Value> = Vec::new();
                for (wire, canonical, label) in ACTIONS {
                    if wire == canonical {
                        actions.push(json!({ "action": canonical, "label": label }));
                    }
                }
                Ok(json!({
                    "delegations": list,
                    "grants_authority": false,
                    "removal": "dismiss",
                    "actions": actions,
                    "roles": ROLES,
                })
                .into())
            }
            "delegations.add" => {
                let record: DelegationRecord = parse(args)?;
                validate_delegation(&record)?;
                let id = record.id.clone();
                let added = daemon.enqueue_delegation(record)?;
                Ok(json!({ "id": id, "added": added }).into())
            }
            "delegations.dismiss" => {
                let id = arg(&args, "id")?;
                if !daemon.dismiss_delegation(id)? {
                    return Err(coded("not_found", missing("delegation not found")));
                }
                Ok(json!({ "id": id, "dismissed": true }).into())
            }
            "workloads.list" => Ok(json!({ "workloads": daemon.workload_views()? }).into()),
            "workloads.start" | "workloads.stop" | "workloads.restart" => {
                let id = arg(&args, "id")?;
                let action = op.trim_start_matches("workloads.");
                let (handle, warnings) =
                    daemon.gated_workload_action_with(Some(ctx), id, action)?;
                let view = daemon
                    .workload_views()?
                    .into_iter()
                    .find(|view| view.get("id").and_then(Value::as_str) == Some(id));
                Ok(json!({
                    "operation_id": handle.operation_id,
                    "workload": view,
                    "warnings": warnings,
                })
                .into())
            }
            _ => Err(unknown(op)),
        }
    }
}
