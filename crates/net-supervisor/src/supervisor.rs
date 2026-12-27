// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Workload supervisor integrating lifecycle, restarts, health, governors, and emergency stop.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use crate::emergency::{EmergencyStopController, EmergencyStopHooks, EmergencyStopReport};
use crate::error::SupervisorError;
use crate::governor::{GovernorVerdict, ResourceGovernor, ResourceSample};
use crate::health::{HealthAction, HealthConfig, HealthMonitor, HealthStatus};
use crate::lifecycle::{WorkloadState, WorkloadStateMachine};
use crate::restart::{RestartDecision, RestartPolicy, RestartTracker};

/// Workload kind label.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkloadKind {
    /// Transfer workload.
    Transfer,
    /// VPN tunnel workload.
    Tunnel,
    /// Media workload.
    Media,
    /// Plugin workload.
    Plugin,
    /// Site gateway workload.
    Site,
    /// Other workload.
    Other,
}

impl WorkloadKind {
    /// Returns the kind name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Transfer => "transfer",
            Self::Tunnel => "tunnel",
            Self::Media => "media",
            Self::Plugin => "plugin",
            Self::Site => "site",
            Self::Other => "other",
        }
    }
}

/// Public workload status snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkloadStatus {
    /// Workload identifier.
    pub id: String,
    /// Workload kind.
    pub kind: WorkloadKind,
    /// Current lifecycle state.
    pub state: WorkloadState,
    /// Restart attempts decided.
    pub restart_count: u32,
    /// Last failure cause, if any.
    pub last_cause: Option<String>,
}

/// Internal workload record.
struct WorkloadRecord {
    /// Workload kind.
    kind: WorkloadKind,
    /// Lifecycle state machine.
    machine: WorkloadStateMachine,
    /// Restart tracker.
    restart: RestartTracker,
    /// Health monitor.
    health: HealthMonitor,
}

/// Supervised workload collection.
pub struct WorkloadSupervisor {
    /// Workloads keyed by id.
    workloads: BTreeMap<String, WorkloadRecord>,
    /// Restart policy applied to new workloads.
    restart_policy: RestartPolicy,
    /// Health config applied to new workloads.
    health_config: HealthConfig,
    /// Resource governor hook.
    governor: Box<dyn ResourceGovernor>,
    /// Emergency stop controller.
    emergency: EmergencyStopController,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug omits the non-Debug resource governor hook"
)]
impl fmt::Debug for WorkloadSupervisor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkloadSupervisor")
            .field("workloads", &self.workloads.len())
            .field("restart_policy", &self.restart_policy)
            .field("health_config", &self.health_config)
            .field("emergency_triggered", &self.emergency.is_triggered())
            .finish()
    }
}

impl WorkloadSupervisor {
    /// Creates a supervisor with policy, health config, and governor hook.
    #[must_use]
    pub fn new(
        restart_policy: RestartPolicy,
        health_config: HealthConfig,
        governor: Box<dyn ResourceGovernor>,
    ) -> Self {
        Self {
            workloads: BTreeMap::new(),
            restart_policy,
            health_config,
            governor,
            emergency: EmergencyStopController::new(),
        }
    }

    /// Returns the restart policy.
    #[must_use]
    pub const fn restart_policy(&self) -> RestartPolicy {
        self.restart_policy
    }

    /// Registers a new workload in `stopped`.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::InvalidConfig`] for empty ids/kinds or
    /// [`SupervisorError::DuplicateWorkload`] for duplicates.
    pub fn register_workload(
        &mut self,
        id: &str,
        kind: WorkloadKind,
    ) -> Result<(), SupervisorError> {
        if id.is_empty() || id.len() > 128 || id.chars().any(char::is_control) {
            return Err(SupervisorError::InvalidConfig("invalid workload id"));
        }
        if self.workloads.contains_key(id) {
            return Err(SupervisorError::DuplicateWorkload(String::from(id)));
        }
        let _previous = self.workloads.insert(
            String::from(id),
            WorkloadRecord {
                kind,
                machine: WorkloadStateMachine::new(),
                restart: RestartTracker::new(self.restart_policy),
                health: HealthMonitor::new(self.health_config),
            },
        );
        Ok(())
    }

    /// Transitions a workload `stopped -> starting`.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn start(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?
            .machine
            .transition(WorkloadState::Starting)
    }

    /// Transitions a workload `starting -> ready`.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn mark_ready(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?
            .machine
            .transition(WorkloadState::Ready)
    }

    /// Transitions a workload `ready -> running`.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn mark_running(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?
            .machine
            .transition(WorkloadState::Running)
    }

    /// Transitions a running workload to draining.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn begin_drain(
        &mut self,
        id: &str,
        deadline_ms: u64,
        remaining_work: u64,
    ) -> Result<(), SupervisorError> {
        self.workload_mut(id)?
            .machine
            .transition(WorkloadState::Draining {
                deadline_ms,
                remaining_work,
            })
    }

    /// Finishes draining and transitions to stopped.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn finish_drain(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?
            .machine
            .transition(WorkloadState::Stopped)
    }

    /// Marks a workload failed and records a restart decision.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn fail(
        &mut self,
        id: &str,
        cause: &str,
        now_ms: u64,
    ) -> Result<RestartDecision, SupervisorError> {
        let record = self.workload_mut(id)?;
        record.machine.transition(WorkloadState::Failed {
            cause: String::from(cause),
        })?;
        Ok(record.restart.record_failure(now_ms, String::from(cause)))
    }

    /// Resets a failed or stopped workload to stopped.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn reset(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?.machine.reset()
    }

    /// Records a health observation and fails the workload if threshold reached.
    ///
    /// # Errors
    ///
    /// Returns workload/transition errors.
    pub fn record_health(
        &mut self,
        id: &str,
        status: HealthStatus,
    ) -> Result<HealthAction, SupervisorError> {
        let record = self.workload_mut(id)?;
        let action = record.health.record(status);
        if let HealthAction::RestartRequired(cause) = &action {
            match record.machine.state() {
                WorkloadState::Starting
                | WorkloadState::Ready
                | WorkloadState::Running
                | WorkloadState::Draining { .. } => {
                    record.machine.transition(WorkloadState::Failed {
                        cause: cause.clone(),
                    })?;
                }
                _ => {}
            }
        }
        Ok(action)
    }

    /// Evaluates a resource sample through the governor hook, failing the workload on terminate.
    ///
    /// # Errors
    ///
    /// Returns workload/governor/transition errors.
    pub fn record_resources(
        &mut self,
        id: &str,
        sample: ResourceSample,
        now_ms: u64,
    ) -> Result<GovernorVerdict, SupervisorError> {
        if !self.workloads.contains_key(id) {
            return Err(SupervisorError::UnknownWorkload(String::from(id)));
        }
        let verdict = self.governor.check(id, &sample)?;
        if let GovernorVerdict::Terminate(cause) = &verdict {
            let record = self.workload_mut(id)?;
            match record.machine.state() {
                WorkloadState::Starting
                | WorkloadState::Ready
                | WorkloadState::Running
                | WorkloadState::Draining { .. } => {
                    record.machine.transition(WorkloadState::Failed {
                        cause: cause.clone(),
                    })?;
                    let _decision = record.restart.record_failure(now_ms, cause.clone());
                }
                _ => {}
            }
        }
        Ok(verdict)
    }

    /// Clears crash history for a workload after a stable period.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::UnknownWorkload`] for unknown ids.
    pub fn record_stable(&mut self, id: &str) -> Result<(), SupervisorError> {
        self.workload_mut(id)?.restart.record_stable();
        Ok(())
    }

    /// Returns a workload's current state.
    #[must_use]
    pub fn state(&self, id: &str) -> Option<&WorkloadState> {
        self.workloads.get(id).map(|record| record.machine.state())
    }

    /// Returns status snapshots for all workloads.
    #[must_use]
    pub fn workloads(&self) -> Vec<WorkloadStatus> {
        self.workloads
            .iter()
            .map(|(id, record)| WorkloadStatus {
                id: id.clone(),
                kind: record.kind,
                state: record.machine.state().clone(),
                restart_count: record.restart.total_restarts(),
                last_cause: record.restart.last_cause().map(String::from),
            })
            .collect()
    }

    /// Returns whether emergency stop was triggered.
    #[must_use]
    pub const fn is_emergency_stopped(&self) -> bool {
        self.emergency.is_triggered()
    }

    /// Triggers emergency stop hooks in deterministic order and force-stops all workloads.
    pub fn emergency_stop(&mut self, hooks: &mut dyn EmergencyStopHooks) -> EmergencyStopReport {
        let report = self.emergency.trigger(hooks);
        for record in self.workloads.values_mut() {
            record.machine.force_stop();
        }
        report
    }

    /// Returns a mutable workload record.
    fn workload_mut(&mut self, id: &str) -> Result<&mut WorkloadRecord, SupervisorError> {
        self.workloads
            .get_mut(id)
            .ok_or_else(|| SupervisorError::UnknownWorkload(String::from(id)))
    }
}
