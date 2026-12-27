// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Idempotent emergency stop with deterministic hook ordering.

use alloc::string::String;
use alloc::vec::Vec;

/// Emergency stop step identifiers in deterministic execution order.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EmergencyStep {
    /// Abort active transfers.
    AbortTransfers,
    /// Request teardown of tunnels.
    TeardownTunnels,
    /// Unannounce services/addresses.
    Unannounce,
    /// Restore host routing.
    RestoreHostRouting,
    /// Restore resolver configuration.
    RestoreResolver,
    /// Restore firewall rules.
    RestoreFirewall,
    /// Clear transmit queue.
    ClearTransmitQueue,
}

impl EmergencyStep {
    /// Returns the step name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::AbortTransfers => "abort_transfers",
            Self::TeardownTunnels => "teardown_tunnels",
            Self::Unannounce => "unannounce",
            Self::RestoreHostRouting => "restore_host_routing",
            Self::RestoreResolver => "restore_resolver",
            Self::RestoreFirewall => "restore_firewall",
            Self::ClearTransmitQueue => "clear_transmit_queue",
        }
    }

    /// Returns all steps in required order.
    #[must_use]
    pub const fn ordered() -> [Self; 7] {
        [
            Self::AbortTransfers,
            Self::TeardownTunnels,
            Self::Unannounce,
            Self::RestoreHostRouting,
            Self::RestoreResolver,
            Self::RestoreFirewall,
            Self::ClearTransmitQueue,
        ]
    }
}

/// Result of one emergency stop step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyStepResult {
    /// Step executed.
    pub step: EmergencyStep,
    /// Whether hook succeeded.
    pub ok: bool,
    /// Error message if failed.
    pub error: Option<String>,
}

/// Emergency stop report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmergencyStopReport {
    /// Whether this call actually executed hooks (false on idempotent replay).
    pub executed: bool,
    /// Ordered step results.
    pub steps: Vec<EmergencyStepResult>,
    /// Identity material was preserved.
    pub identity_preserved: bool,
    /// Regulatory transmit ledger was preserved.
    pub ledger_preserved: bool,
}

impl EmergencyStopReport {
    /// Returns whether all steps succeeded.
    #[must_use]
    pub fn all_ok(&self) -> bool {
        self.steps.iter().all(|step| step.ok)
    }

    /// Returns step names in execution order.
    #[must_use]
    pub fn step_names(&self) -> Vec<&'static str> {
        self.steps.iter().map(|step| step.step.name()).collect()
    }
}

/// Registered hooks invoked during emergency stop.
pub trait EmergencyStopHooks: Send {
    /// Aborts active transfers.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn abort_transfers(&mut self) -> Result<(), String>;
    /// Tears down tunnels.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn teardown_tunnels(&mut self) -> Result<(), String>;
    /// Unannounces services/addresses.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn unannounce(&mut self) -> Result<(), String>;
    /// Restores host routing.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn restore_host_routing(&mut self) -> Result<(), String>;
    /// Restores resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn restore_resolver(&mut self) -> Result<(), String>;
    /// Restores firewall rules.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn restore_firewall(&mut self) -> Result<(), String>;
    /// Clears transmit queue.
    ///
    /// # Errors
    ///
    /// Returns an error message if the hook fails.
    fn clear_transmit_queue(&mut self) -> Result<(), String>;
}

/// Emergency stop controller guaranteeing deterministic ordering and idempotency.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EmergencyStopController {
    /// Cached report after first execution.
    report: Option<EmergencyStopReport>,
}

impl EmergencyStopController {
    /// Creates a controller.
    #[must_use]
    pub const fn new() -> Self {
        Self { report: None }
    }

    /// Returns whether emergency stop was already triggered.
    #[must_use]
    pub const fn is_triggered(&self) -> bool {
        self.report.is_some()
    }

    /// Executes all hooks in deterministic order; repeated calls replay a fully
    /// successful report and retry only previously failed steps.
    pub fn trigger(&mut self, hooks: &mut dyn EmergencyStopHooks) -> EmergencyStopReport {
        if let Some(report) = &self.report
            && report.all_ok()
        {
            let mut replay = report.clone();
            replay.executed = false;
            return replay;
        }
        let previous = self.report.clone();
        let mut steps = Vec::with_capacity(EmergencyStep::ordered().len());
        for step in EmergencyStep::ordered() {
            if let Some(prior) = previous
                .as_ref()
                .and_then(|report| report.steps.iter().find(|result| result.step == step))
                && prior.ok
            {
                steps.push(prior.clone());
                continue;
            }
            let result = match step {
                EmergencyStep::AbortTransfers => hooks.abort_transfers(),
                EmergencyStep::TeardownTunnels => hooks.teardown_tunnels(),
                EmergencyStep::Unannounce => hooks.unannounce(),
                EmergencyStep::RestoreHostRouting => hooks.restore_host_routing(),
                EmergencyStep::RestoreResolver => hooks.restore_resolver(),
                EmergencyStep::RestoreFirewall => hooks.restore_firewall(),
                EmergencyStep::ClearTransmitQueue => hooks.clear_transmit_queue(),
            };
            steps.push(match result {
                Ok(()) => EmergencyStepResult {
                    step,
                    ok: true,
                    error: None,
                },
                Err(error) => EmergencyStepResult {
                    step,
                    ok: false,
                    error: Some(error),
                },
            });
        }
        let report = EmergencyStopReport {
            executed: true,
            steps,
            identity_preserved: true,
            ledger_preserved: true,
        };
        self.report = Some(report.clone());
        report
    }
}
