//! Observability hook points for daemon lifecycle, config, and emergency stop.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

/// Structured daemon observability event.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObservabilityEvent {
    /// Daemon started and reconciled boot state.
    Started {
        /// Node role key.
        role: String,
        /// Whether journaled state was restored.
        restored_from_journal: bool,
    },
    /// Configuration plan/apply completed.
    ConfigApplied {
        /// New generation.
        generation: u64,
        /// Changed key count.
        changed_keys: usize,
    },
    /// Workload action completed.
    WorkloadAction {
        /// Workload identifier.
        workload_id: String,
        /// Requested action.
        action: String,
        /// Resulting state.
        state: String,
    },
    /// Emergency stop completed.
    EmergencyStop {
        /// Reason supplied by the operator.
        reason: String,
        /// Whether every emergency hook succeeded.
        all_ok: bool,
    },
    /// Doctor repair completed.
    DoctorRepair {
        /// Whether a journal was restored.
        restored_from_journal: bool,
        /// Orphan routes removed.
        orphan_routes_removed: usize,
    },
}

/// Sink for daemon observability hooks.
pub trait ObservabilityHook: Send {
    /// Records one observability event.
    fn on_event(&mut self, event: &ObservabilityEvent);
}

/// No-op observability sink.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct NoopObservability;

impl ObservabilityHook for NoopObservability {
    fn on_event(&mut self, _event: &ObservabilityEvent) {}
}

/// In-memory observability sink for tests and headless diagnostics.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MemoryObservability {
    /// Events recorded in order.
    events: Vec<ObservabilityEvent>,
}

impl MemoryObservability {
    /// Creates an empty recorder.
    #[must_use]
    pub const fn new() -> Self {
        Self { events: Vec::new() }
    }

    /// Returns recorded events.
    #[must_use]
    pub fn events(&self) -> &[ObservabilityEvent] {
        &self.events
    }
}

impl ObservabilityHook for MemoryObservability {
    fn on_event(&mut self, event: &ObservabilityEvent) {
        self.events.push(event.clone());
    }
}

impl fmt::Display for ObservabilityEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Started {
                role,
                restored_from_journal,
            } => write!(
                f,
                "started role={role} restored_from_journal={restored_from_journal}"
            ),
            Self::ConfigApplied {
                generation,
                changed_keys,
            } => write!(
                f,
                "config_applied generation={generation} changed_keys={changed_keys}"
            ),
            Self::WorkloadAction {
                workload_id,
                action,
                state,
            } => write!(
                f,
                "workload_action id={workload_id} action={action} state={state}"
            ),
            Self::EmergencyStop { reason, all_ok } => {
                write!(f, "emergency_stop reason={reason} all_ok={all_ok}")
            }
            Self::DoctorRepair {
                restored_from_journal,
                orphan_routes_removed,
            } => write!(
                f,
                "doctor_repair restored_from_journal={restored_from_journal} orphan_routes_removed={orphan_routes_removed}"
            ),
        }
    }
}
