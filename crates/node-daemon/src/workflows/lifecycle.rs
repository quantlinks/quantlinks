// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Node lifecycle: graceful shutdown, emergency-stop recovery, logs, and the
//! per-user background service.

#[path = "lifecycle/logs.rs"]
mod logs;
#[path = "lifecycle/process.rs"]
pub(crate) mod process;
#[path = "lifecycle/service.rs"]
pub(crate) mod user_service;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use net_supervisor::{BudgetGovernor, HealthConfig, RestartPolicy, WorkloadSupervisor};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::{
    DaemonInner, EMERGENCY_STOP_FILE_NAME, EmergencyStopLatch, HostEmergencyHooks, bring_up,
    persist_stopped_network_intent, push_event, push_log, workload_kind,
};
use super::status::codes::coded;
use super::util::*;
use super::{Ctx, DaemonState, Feature, Reply, unknown};
use crate::error::DaemonError;
use crate::web::ShutdownController;

pub(crate) use logs::RotatingLog;

pub(crate) fn open(ctx: &Ctx) -> WfResult<Vec<Arc<dyn Feature>>> {
    let log = ctx
        .daemon
        .state_dir
        .as_ref()
        .map(|dir| RotatingLog::new(dir.join("logs").join("netd.log")));
    Ok(vec![Arc::new(Lifecycle {
        control: Arc::clone(&ctx.lifecycle),
        log: Mutex::new(log.map(|log| (log, 0))),
        serial: Mutex::new(()),
    })])
}

/// Outcome of one graceful shutdown.
#[derive(Debug, Clone, Default, Serialize)]
pub(crate) struct ShutdownReport {
    pub(crate) completed: bool,
    pub(crate) steps: Vec<String>,
    pub(crate) failures: Vec<Failure>,
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct Failure {
    pub(crate) step: String,
    pub(crate) error: String,
}

impl ShutdownReport {
    fn step(&mut self, name: &str, result: Result<String, DaemonError>) {
        match result {
            Ok(step) => self.steps.push(step),
            Err(error) => self.fail(name, error.to_string()),
        }
    }

    fn fail(&mut self, name: &str, error: String) {
        self.steps.push(format!("{name}=failed: {error}"));
        self.failures.push(Failure {
            step: name.to_owned(),
            error,
        });
    }

    pub(crate) fn summary(&self) -> String {
        self.failures
            .iter()
            .map(|f| format!("{}: {}", f.step, f.error))
            .collect::<Vec<_>>()
            .join("; ")
    }
}

/// Process-level coordination shared with the daemon entrypoint.
#[derive(Default)]
pub(crate) struct Control {
    controller: OnceLock<Arc<ShutdownController>>,
    /// Set once an entrypoint waits for shutdown and will exit the process.
    supervised: AtomicBool,
    managed_by: Mutex<String>,
    report: Mutex<Option<ShutdownReport>>,
    trigger: Mutex<String>,
}

impl Control {
    fn controller(&self) -> &Arc<ShutdownController> {
        self.controller.get_or_init(Arc::default)
    }

    pub(crate) fn shutting_down(&self) -> bool {
        self.controller().is_requested()
    }

    fn managed_by(&self) -> String {
        let value = locked(&self.managed_by).clone();
        if value.is_empty() {
            "foreground".into()
        } else {
            value
        }
    }
}

/// Runs shutdown once and records its outcome.
fn shut_down(ctx: &Ctx, trigger: &str) -> ShutdownReport {
    let control = &ctx.lifecycle;
    let mut slot = locked(&control.report);
    if let Some(report) = slot.as_ref() {
        return report.clone();
    }
    *locked(&control.trigger) = trigger.to_owned();
    ctx.log("info", &format!("shutdown requested by {trigger}"));
    for feature in ctx.features() {
        feature.suspend(ctx);
    }
    ctx.stopped.store(true, Ordering::Relaxed);
    ctx.port.wake();
    let report = ctx.daemon.run_shutdown();
    for feature in ctx.features() {
        // Gives the log writer a final pass after the worker stopped.
        if feature.name() == "lifecycle" {
            feature.tick(ctx);
        }
    }
    *slot = Some(report.clone());
    control.controller().request();
    report
}

fn audit(daemon: &DaemonState, action: &str, outcome: &str, detail: &str) -> WfResult<()> {
    let mut inner = daemon.lock()?;
    let at = inner.clock_ms.max(inner.virtual_ms);
    let detail: String = detail
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    let detail = if detail.trim().is_empty() {
        "-".to_owned()
    } else {
        detail
    };
    inner
        .audit
        .record(action, "session:config", outcome, &detail, at)
        .map(drop)
}

fn fresh_supervisor(role: crate::role::NodeRole) -> WfResult<WorkloadSupervisor> {
    let mut supervisor = WorkloadSupervisor::new(
        RestartPolicy::default(),
        HealthConfig::default(),
        Box::new(BudgetGovernor::default()),
    );
    for id in crate::workloads::workload_ids_for_role(role) {
        supervisor.register_workload(id, workload_kind(id))?;
        bring_up(&mut supervisor, id)?;
        supervisor.record_health(id, net_supervisor::HealthStatus::Healthy)?;
    }
    Ok(supervisor)
}

impl DaemonState {
    /// Shares the daemon's shutdown signal with workflow operations.
    pub(crate) fn attach_shutdown(&self, controller: &Arc<ShutdownController>) {
        if let Some(ctx) = self.workflow_ctx() {
            drop(ctx.lifecycle.controller.set(Arc::clone(controller)));
        }
    }

    /// Stops every live component, continuing past failures.
    pub(crate) fn run_shutdown(&self) -> ShutdownReport {
        let mut report = ShutdownReport::default();
        report.step(
            "fast_path_sessions",
            self.stop_all_fast_path_sessions()
                .map(|count| format!("fast_path_sessions={count}")),
        );
        report.step(
            "transport_worker",
            self.stop_transport_worker()
                .map(|()| "transport_worker".into()),
        );
        self.stop_dns_stub();
        report.steps.push("dns_stub".into());
        report.step(
            "telemetry_ingest",
            self.stop_telemetry_ingest()
                .map(|()| "telemetry_ingest".into()),
        );
        report.step(
            "workload_services",
            self.with_services(|services| {
                services.emergency_stop();
                Ok("workload_services".into())
            }),
        );
        match self.lock() {
            Ok(mut guard) => {
                let DaemonInner {
                    supervisor, host, ..
                } = &mut *guard;
                for workload in supervisor.workloads() {
                    report
                        .steps
                        .push(format!("stopped_workload={}", workload.id));
                }
                let mut hooks = HostEmergencyHooks {
                    host: host.as_mut(),
                };
                for step in supervisor.emergency_stop(&mut hooks).steps {
                    if step.ok {
                        report.steps.push(step.step.name().into());
                    } else {
                        report.fail(step.step.name(), step.error.unwrap_or_default());
                    }
                }
                if report.failures.is_empty() {
                    push_log(&mut guard, "info", "daemon shutdown prepared for exit");
                } else {
                    let line = format!("daemon shutdown incomplete: {}", report.summary());
                    push_log(&mut guard, "error", &line);
                }
            }
            Err(error) => report.fail("daemon_state", error.to_string()),
        }
        report.completed = report.failures.is_empty();
        report
    }

    /// Clears a latched emergency stop and brings workloads back. Networking
    /// stays paused unless `resume` is set, and VPN intent stays cleared.
    fn recover_from_emergency_stop(&self, resume: bool) -> WfResult<Value> {
        self.recover_from_emergency_stop_with(None, resume)
    }

    fn recover_from_emergency_stop_with(&self, ctx: Option<&Ctx>, resume: bool) -> WfResult<Value> {
        if !self.emergency_stop_is_latched()? {
            return Ok(json!({
                "cleared": false,
                "connectivity_paused": locked(&self.connectivity).is_paused(),
                "warnings": [],
            }));
        }
        audit(
            self,
            "lifecycle.clear_emergency_stop",
            "requested",
            "operator request",
        )?;
        let (role, config) = {
            let mut guard = self.lock()?;
            let inner = &mut *guard;
            let DaemonInner {
                supervisor, host, ..
            } = inner;
            let mut hooks = HostEmergencyHooks {
                host: host.as_mut(),
            };
            let report = supervisor.emergency_stop(&mut hooks);
            if !report.all_ok() {
                let failed: Vec<String> = report
                    .steps
                    .iter()
                    .filter(|step| !step.ok)
                    .map(|step| {
                        format!(
                            "{}: {}",
                            step.step.name(),
                            step.error.as_deref().unwrap_or("failed")
                        )
                    })
                    .collect();
                return Err(DaemonError::Supervisor(format!(
                    "emergency stop did not finish, so it stays latched: {}",
                    failed.join("; ")
                )));
            }
            if inner.config.vpn.enabled
                || inner.config.vpn.kill_switch
                || !inner.config.vpn.routes.is_empty()
            {
                persist_stopped_network_intent(inner)?;
            }
            (inner.role, inner.config.clone())
        };
        let supervisor = fresh_supervisor(role)?;
        self.release_all_workloads_with(ctx)?;
        self.clear_emergency_stop_latch()?;
        {
            let mut inner = self.lock()?;
            inner.supervisor = supervisor;
            push_log(&mut inner, "info", "emergency stop cleared");
            for id in crate::workloads::workload_ids_for_role(role) {
                push_event(
                    &mut inner,
                    net_api::EventClass::WorkloadTransition,
                    |event| {
                        event.workload = Some(net_api::WorkloadTransitionEvent {
                            workload_id: id.into(),
                            kind: "workload".into(),
                            from_state: "stopped".into(),
                            to_state: "running".into(),
                            cause: "emergency stop cleared".into(),
                        });
                    },
                );
            }
        }
        let mut warnings = Vec::new();
        let shared = Arc::clone(&self.services);
        if let Err(error) = self.with_services(|s| s.reopen_gateway(&shared)) {
            warnings.push(format!("site gateway: {error}"));
        }
        if let Err(error) = self.with_services(|s| s.reopen_radio(&config.radio)) {
            warnings.push(format!("radio: {error}"));
        }
        if config.telemetry.ingest_enabled
            && let Err(error) = self.restart_telemetry_ingest(&config)
        {
            warnings.push(format!("telemetry ingest: {error}"));
        }
        let mut resumed = false;
        if self.state_dir.is_none() {
            match self
                .start_transport_worker()
                .and_then(|()| self.start_dns_stub())
            {
                Ok(()) => resumed = true,
                Err(error) => warnings.push(format!("transport: {error}")),
            }
        } else if resume {
            match self.resume_connectivity() {
                Ok(()) => resumed = true,
                Err(error) => warnings.push(format!("transport: {error}")),
            }
        }
        for warning in &warnings {
            if let Ok(mut inner) = self.lock() {
                push_log(&mut inner, "warn", warning);
            }
        }
        drop(audit(
            self,
            "lifecycle.clear_emergency_stop",
            "success",
            "cleared",
        ));
        Ok(json!({
            "cleared": true,
            "resumed": resumed,
            "connectivity_paused": locked(&self.connectivity).is_paused(),
            "warnings": warnings,
        }))
    }

    fn restart_telemetry_ingest(&self, config: &net_config::ConfigDocument) -> WfResult<()> {
        let telemetry = &config.telemetry;
        let listen = telemetry
            .ingest_listen
            .parse()
            .map_err(|_| invalid("telemetry.ingest_listen is invalid"))?;
        let token_file = telemetry
            .ingest_admin_token_file
            .as_deref()
            .ok_or_else(|| invalid("telemetry.ingest_admin_token_file is not set"))?;
        let admin_token = crate::telemetry_export::load_admin_token_file(token_file)?;
        self.start_telemetry_ingest(
            listen,
            telemetry.ingest_window_ms,
            telemetry.ingest_threshold,
            net_telemetry_collector::CollectorServiceConfig {
                admin_token: Some(admin_token),
                ..net_telemetry_collector::CollectorServiceConfig::default()
            },
        )
        .map(drop)
    }

    fn latch_view(&self) -> Value {
        let latched = self.emergency_stop_is_latched().unwrap_or(true);
        let record = self
            .state_dir
            .as_ref()
            .and_then(|dir| {
                read_file(&dir.join(EMERGENCY_STOP_FILE_NAME), 4096)
                    .ok()
                    .flatten()
            })
            .and_then(|bytes| serde_json::from_slice::<EmergencyStopLatch>(&bytes).ok());
        let (reason, since) = record.map_or((String::new(), 0), |r| (r.reason, r.since_ms));
        json!({
            "latched": latched,
            "reason": net_obs::Redactor::new().redact_text(&reason),
            "since_ms": since,
        })
    }
}

struct Lifecycle {
    control: Arc<Control>,
    log: Mutex<Option<(RotatingLog, u64)>>,
    serial: Mutex<()>,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ShutdownArgs {
    reason: String,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct ClearArgs {
    confirm: bool,
    resume: bool,
}

#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct AutostartArgs {
    enabled: bool,
}

impl Lifecycle {
    fn flush_logs(&self, ctx: &Ctx) {
        let mut slot = locked(&self.log);
        let Some((log, seen)) = slot.as_mut() else {
            return;
        };
        let Ok(inner) = ctx.daemon.lock() else { return };
        if inner.next_log_sequence == *seen {
            return;
        }
        let now = inner.clock_ms.max(inner.virtual_ms);
        let mut batch = String::new();
        for line in inner.logs.iter().filter(|line| line.sequence > *seen) {
            batch.push_str(&format!(
                "{now} {} {} {}\n",
                line.sequence,
                line.level,
                line.message.replace(['\n', '\r'], " ")
            ));
        }
        *seen = inner.next_log_sequence;
        drop(inner);
        // Logging failures must not recurse into the log.
        drop(log.append(batch.as_bytes()));
    }

    fn view(&self, ctx: &Ctx) -> Value {
        let (paused, pause_reason) = match locked(&ctx.daemon.connectivity).mode() {
            crate::connectivity::ConnectivityMode::Paused { reason, .. } => (true, reason.clone()),
            _ => (false, String::new()),
        };
        let shutting_down = self.control.shutting_down();
        json!({
            "state": if shutting_down { "shutting_down" } else { "running" },
            "pid": std::process::id(),
            "version": env!("CARGO_PKG_VERSION"),
            "uptime_ms": ctx.mono(),
            "managed_by": self.control.managed_by(),
            "can_shut_down": self.control.supervised.load(Ordering::Relaxed),
            "shutdown_trigger": locked(&self.control.trigger).clone(),
            "emergency_stop": ctx.daemon.latch_view(),
            "connectivity": { "paused": paused, "reason": pause_reason },
        })
    }

    fn service(&self, ctx: &Ctx) -> WfResult<user_service::UserService> {
        if !matches!(
            self.control.managed_by().as_str(),
            "launchd" | "systemd" | "task_scheduler"
        ) {
            return Err(unavailable(
                "this node was not started by a per-user service; use `netd service install`",
            ));
        }
        let dir = ctx
            .daemon
            .state_dir
            .clone()
            .ok_or_else(|| unavailable("this node has no state directory"))?;
        let role = ctx.daemon.lock()?.role;
        user_service::UserService::for_current(role, &dir)
    }
}

impl Feature for Lifecycle {
    fn name(&self) -> &'static str {
        "lifecycle"
    }

    fn allowed_when_stopped(&self, op: &str) -> bool {
        matches!(op, "shutdown" | "clear_emergency_stop" | "rotate_logs")
    }

    fn snapshot(&self, ctx: &Ctx) -> Value {
        self.view(ctx)
    }

    fn tick(&self, ctx: &Ctx) {
        self.flush_logs(ctx);
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, _payload: &[u8]) -> WfResult<Reply> {
        match op {
            "status" => {
                let mut view = self.view(ctx);
                let service = self.service(ctx).ok().map(|s| s.describe());
                if let Some(map) = view.as_object_mut() {
                    map.insert("service".into(), service.unwrap_or(Value::Null));
                    let logs = locked(&self.log)
                        .as_ref()
                        .map_or(Value::Null, |(log, _)| log.describe());
                    map.insert("logs".into(), logs);
                }
                Ok(view.into())
            }
            "shutdown" => {
                let args: ShutdownArgs = parse(args)?;
                let reason = text(&args.reason, 200, "reason")?;
                if !self.control.supervised.load(Ordering::Relaxed) {
                    return Err(unavailable(
                        "this node is embedded and has no process to shut down",
                    ));
                }
                // An unwritable audit log must not keep the node from stopping.
                if let Err(error) = audit(&ctx.daemon, "lifecycle.shutdown", "requested", &reason) {
                    ctx.log("warn", &format!("shutdown audit failed: {error}"));
                }
                let report = shut_down(ctx, "api");
                let mut value = to_value(&report)?;
                if let Some(map) = value.as_object_mut() {
                    map.insert("exiting".into(), json!(true));
                }
                Ok(value.into())
            }
            "clear_emergency_stop" => {
                let args: ClearArgs = parse(args)?;
                if !args.confirm {
                    return Err(coded(
                        "confirmation_required",
                        invalid("clearing an emergency stop requires confirm=true"),
                    ));
                }
                let _serial = locked(&self.serial);
                if self.control.shutting_down() || ctx.stopped.load(Ordering::Relaxed) {
                    return Err(coded(
                        "shutting_down",
                        unavailable("the node is shutting down"),
                    ));
                }
                Ok(ctx
                    .daemon
                    .recover_from_emergency_stop_with(Some(ctx), args.resume)?
                    .into())
            }
            "rotate_logs" => {
                self.flush_logs(ctx);
                let mut slot = locked(&self.log);
                let (log, _) = slot
                    .as_mut()
                    .ok_or_else(|| unavailable("this node has no log directory"))?;
                log.rotate()?;
                Ok(log.describe().into())
            }
            "set_autostart" => {
                let args: AutostartArgs = parse(args)?;
                let mut service = self.service(ctx)?;
                service.set_autostart(args.enabled)?;
                drop(audit(
                    &ctx.daemon,
                    "lifecycle.set_autostart",
                    "success",
                    if args.enabled { "enabled" } else { "disabled" },
                ));
                Ok(service.describe().into())
            }
            _ => Err(unknown(op)),
        }
    }
}
