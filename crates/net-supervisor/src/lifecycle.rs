// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Workload lifecycle state machine.

use alloc::string::String;

use crate::error::SupervisorError;

/// Workload lifecycle state.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkloadState {
    /// Stopped.
    Stopped,
    /// Starting up.
    Starting,
    /// Ready to serve.
    Ready,
    /// Running workload.
    Running,
    /// Draining with a deadline and remaining-work count.
    Draining {
        /// Drain deadline in virtual milliseconds.
        deadline_ms: u64,
        /// Remaining work units at drain start.
        remaining_work: u64,
    },
    /// Terminal failure with cause.
    Failed {
        /// Failure cause.
        cause: String,
    },
}

impl WorkloadState {
    /// Returns the state name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Stopped => "stopped",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Running => "running",
            Self::Draining { .. } => "draining",
            Self::Failed { .. } => "failed",
        }
    }

    /// Returns whether this is the terminal failed state.
    #[must_use]
    pub const fn is_failed(&self) -> bool {
        matches!(self, Self::Failed { .. })
    }

    /// Returns whether this is the stopped state.
    #[must_use]
    pub const fn is_stopped(&self) -> bool {
        matches!(self, Self::Stopped)
    }
}

/// Returns whether a transition is valid in the lifecycle state machine.
#[must_use]
pub const fn is_valid_transition(from: &WorkloadState, to: &WorkloadState) -> bool {
    matches!(
        (from, to),
        (WorkloadState::Stopped, WorkloadState::Starting)
            | (
                WorkloadState::Starting,
                WorkloadState::Ready | WorkloadState::Failed { .. }
            )
            | (
                WorkloadState::Ready,
                WorkloadState::Running | WorkloadState::Failed { .. }
            )
            | (
                WorkloadState::Running,
                WorkloadState::Draining { .. } | WorkloadState::Failed { .. }
            )
            | (
                WorkloadState::Draining { .. },
                WorkloadState::Stopped | WorkloadState::Failed { .. }
            )
            | (WorkloadState::Failed { .. }, WorkloadState::Stopped)
    )
}

/// Deterministic workload state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkloadStateMachine {
    /// Current state.
    state: WorkloadState,
}

impl Default for WorkloadStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl WorkloadStateMachine {
    /// Creates a machine in `stopped`.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            state: WorkloadState::Stopped,
        }
    }

    /// Returns the current state.
    #[must_use]
    pub const fn state(&self) -> &WorkloadState {
        &self.state
    }

    /// Attempts a validated transition, leaving state unchanged on error.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::InvalidTransition`] for disallowed transitions.
    pub fn transition(&mut self, next: WorkloadState) -> Result<(), SupervisorError> {
        if !is_valid_transition(&self.state, &next) {
            return Err(SupervisorError::InvalidTransition {
                from: self.state.name(),
                to: next.name(),
            });
        }
        self.state = next;
        Ok(())
    }

    /// Resets a failed or stopped workload to stopped.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::InvalidTransition`] for active states.
    pub fn reset(&mut self) -> Result<(), SupervisorError> {
        match self.state {
            WorkloadState::Failed { .. } | WorkloadState::Stopped => {
                self.state = WorkloadState::Stopped;
                Ok(())
            }
            _ => Err(SupervisorError::InvalidTransition {
                from: self.state.name(),
                to: "stopped",
            }),
        }
    }

    /// Forces the workload to stopped during emergency stop.
    pub fn force_stop(&mut self) {
        self.state = WorkloadState::Stopped;
    }
}
