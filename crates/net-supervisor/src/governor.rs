// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Resource governor hooks for CPU, memory, and fuel.

use alloc::string::String;

use crate::error::SupervisorError;

/// Resource sample from a workload/plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourceSample {
    /// CPU usage in permille.
    pub cpu_permille: u16,
    /// Memory usage in bytes.
    pub memory_bytes: u64,
    /// Fuel consumed.
    pub fuel_used: u64,
}

/// Governor verdict.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GovernorVerdict {
    /// Within limits.
    Allow,
    /// Near limits; throttle.
    Throttle,
    /// Exceeded limits; terminate with cause.
    Terminate(String),
}

/// Injectable resource governor hook.
pub trait ResourceGovernor: Send {
    /// Evaluates a resource sample for a workload.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::Governor`] on hook failure.
    fn check(
        &mut self,
        workload_id: &str,
        sample: &ResourceSample,
    ) -> Result<GovernorVerdict, SupervisorError>;
}

/// Budget governor enforcing CPU/memory/fuel limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BudgetGovernor {
    /// Maximum CPU permille.
    pub max_cpu_permille: u16,
    /// Maximum memory bytes.
    pub max_memory_bytes: u64,
    /// Maximum fuel.
    pub max_fuel: u64,
}

impl Default for BudgetGovernor {
    fn default() -> Self {
        Self {
            max_cpu_permille: 900,
            max_memory_bytes: 16 * 1024 * 1024,
            max_fuel: 10_000_000,
        }
    }
}

impl BudgetGovernor {
    /// Creates a validated budget governor.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::InvalidConfig`] for zero limits or CPU > 1000.
    pub const fn new(
        max_cpu_permille: u16,
        max_memory_bytes: u64,
        max_fuel: u64,
    ) -> Result<Self, SupervisorError> {
        if max_cpu_permille == 0
            || max_cpu_permille > 1_000
            || max_memory_bytes == 0
            || max_fuel == 0
        {
            return Err(SupervisorError::InvalidConfig(
                "governor limits must be non-zero and CPU <= 1000 permille",
            ));
        }
        Ok(Self {
            max_cpu_permille,
            max_memory_bytes,
            max_fuel,
        })
    }
}

impl ResourceGovernor for BudgetGovernor {
    fn check(
        &mut self,
        _workload_id: &str,
        sample: &ResourceSample,
    ) -> Result<GovernorVerdict, SupervisorError> {
        if sample.cpu_permille > self.max_cpu_permille {
            return Ok(GovernorVerdict::Terminate(String::from(
                "cpu limit exceeded",
            )));
        }
        if sample.memory_bytes > self.max_memory_bytes {
            return Ok(GovernorVerdict::Terminate(String::from(
                "memory limit exceeded",
            )));
        }
        if sample.fuel_used > self.max_fuel {
            return Ok(GovernorVerdict::Terminate(String::from(
                "fuel limit exceeded",
            )));
        }
        if sample.cpu_permille.saturating_mul(4) >= self.max_cpu_permille.saturating_mul(3) {
            Ok(GovernorVerdict::Throttle)
        } else {
            Ok(GovernorVerdict::Allow)
        }
    }
}
