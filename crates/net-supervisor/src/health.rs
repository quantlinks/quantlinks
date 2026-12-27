// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Health check threshold tracking.

use alloc::string::String;

/// Health observation.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthStatus {
    /// Healthy.
    Healthy,
    /// Unhealthy with cause.
    Unhealthy(String),
}

/// Health action emitted after an observation.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HealthAction {
    /// Observation recorded; no action.
    Observe,
    /// Consecutive failure threshold reached; restart required.
    RestartRequired(String),
}

/// Health monitor configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HealthConfig {
    /// Consecutive unhealthy observations required to restart.
    pub failure_threshold: u32,
}

impl Default for HealthConfig {
    fn default() -> Self {
        Self {
            failure_threshold: 3,
        }
    }
}

/// Tracks consecutive health failures.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthMonitor {
    /// Config.
    config: HealthConfig,
    /// Consecutive unhealthy observations.
    consecutive_failures: u32,
    /// Last unhealthy cause.
    last_cause: Option<String>,
}

impl HealthMonitor {
    /// Creates a monitor.
    #[must_use]
    pub const fn new(config: HealthConfig) -> Self {
        Self {
            config,
            consecutive_failures: 0,
            last_cause: None,
        }
    }

    /// Returns consecutive failure count.
    #[must_use]
    pub const fn consecutive_failures(&self) -> u32 {
        self.consecutive_failures
    }

    /// Records a health observation.
    pub fn record(&mut self, status: HealthStatus) -> HealthAction {
        match status {
            HealthStatus::Healthy => {
                self.consecutive_failures = 0;
                self.last_cause = None;
                HealthAction::Observe
            }
            HealthStatus::Unhealthy(cause) => {
                self.consecutive_failures = self.consecutive_failures.saturating_add(1);
                self.last_cause = Some(cause.clone());
                if self.consecutive_failures >= self.config.failure_threshold {
                    HealthAction::RestartRequired(cause)
                } else {
                    HealthAction::Observe
                }
            }
        }
    }
}
