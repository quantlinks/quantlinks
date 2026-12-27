// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-supervisor`: workload lifecycle state machine, restart backoff and
//! crash-loop cap, health checks, resource governors, and idempotent emergency
//! stop with deterministic hook ordering.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod emergency;
pub mod error;
pub mod governor;
pub mod health;
pub mod lifecycle;
pub mod restart;
pub mod supervisor;

pub use emergency::{
    EmergencyStep, EmergencyStepResult, EmergencyStopController, EmergencyStopHooks,
    EmergencyStopReport,
};
pub use error::SupervisorError;
pub use governor::{BudgetGovernor, GovernorVerdict, ResourceGovernor, ResourceSample};
pub use health::{HealthAction, HealthConfig, HealthMonitor, HealthStatus};
pub use lifecycle::{WorkloadState, WorkloadStateMachine, is_valid_transition};
pub use restart::{RestartDecision, RestartPolicy, RestartTracker};
pub use supervisor::{WorkloadKind, WorkloadStatus, WorkloadSupervisor};
