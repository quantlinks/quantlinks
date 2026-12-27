// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Restart policy with exponential backoff and crash-loop cap.

use alloc::collections::VecDeque;
use alloc::string::String;

use crate::error::SupervisorError;

/// Restart backoff and crash-loop policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RestartPolicy {
    /// Initial restart delay in virtual milliseconds.
    pub base_delay_ms: u64,
    /// Maximum backoff delay in virtual milliseconds.
    pub max_delay_ms: u64,
    /// Maximum restart attempts inside the crash-loop window.
    pub max_restarts: u32,
    /// Crash-loop measurement window in virtual milliseconds.
    pub crash_window_ms: u64,
}

impl Default for RestartPolicy {
    fn default() -> Self {
        Self {
            base_delay_ms: 250,
            max_delay_ms: 30_000,
            max_restarts: 5,
            crash_window_ms: 60_000,
        }
    }
}

impl RestartPolicy {
    /// Creates a validated restart policy.
    ///
    /// # Errors
    ///
    /// Returns [`SupervisorError::InvalidConfig`] for zero/inverted bounds.
    pub const fn new(
        base_delay_ms: u64,
        max_delay_ms: u64,
        max_restarts: u32,
        crash_window_ms: u64,
    ) -> Result<Self, SupervisorError> {
        if base_delay_ms == 0 || max_delay_ms < base_delay_ms {
            return Err(SupervisorError::InvalidConfig(
                "restart delay bounds must be non-zero and ordered",
            ));
        }
        if max_restarts == 0 || crash_window_ms == 0 {
            return Err(SupervisorError::InvalidConfig(
                "restart cap and crash window must be non-zero",
            ));
        }
        Ok(Self {
            base_delay_ms,
            max_delay_ms,
            max_restarts,
            crash_window_ms,
        })
    }
}

/// Restart decision after a failure.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RestartDecision {
    /// Restart after a backoff delay.
    Restart {
        /// Delay in virtual milliseconds.
        delay_ms: u64,
        /// Attempt number (1-based).
        attempt: u32,
        /// Preserved failure cause.
        cause: String,
    },
    /// Crash-loop cap reached; do not restart.
    GiveUp {
        /// Preserved latest failure cause.
        cause: String,
        /// Number of failures observed in the window.
        failures: u32,
    },
}

/// Tracks failures, backoff attempts, and crash-loop windows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestartTracker {
    /// Policy.
    policy: RestartPolicy,
    /// Failure timestamps inside the crash window.
    failures: VecDeque<u64>,
    /// Total restarts decided.
    total_restarts: u32,
    /// Latest failure cause.
    last_cause: Option<String>,
    /// Whether crash-loop cap has been reached.
    capped: bool,
}

impl RestartTracker {
    /// Creates a tracker for a policy.
    #[must_use]
    pub const fn new(policy: RestartPolicy) -> Self {
        Self {
            policy,
            failures: VecDeque::new(),
            total_restarts: 0,
            last_cause: None,
            capped: false,
        }
    }

    /// Returns total restarts decided.
    #[must_use]
    pub const fn total_restarts(&self) -> u32 {
        self.total_restarts
    }

    /// Returns the latest failure cause.
    #[must_use]
    pub fn last_cause(&self) -> Option<&str> {
        self.last_cause.as_deref()
    }

    /// Returns whether the crash-loop cap was reached.
    #[must_use]
    pub const fn is_capped(&self) -> bool {
        self.capped
    }

    /// Records a failure at `now_ms` and returns the restart decision.
    pub fn record_failure(&mut self, now_ms: u64, cause: String) -> RestartDecision {
        self.last_cause = Some(cause.clone());
        self.prune(now_ms);
        if self.capped {
            return RestartDecision::GiveUp {
                cause,
                failures: u32::try_from(self.failures.len()).unwrap_or(u32::MAX),
            };
        }
        self.failures.push_back(now_ms);
        let failures = u32::try_from(self.failures.len()).unwrap_or(u32::MAX);
        if failures > self.policy.max_restarts {
            self.capped = true;
            return RestartDecision::GiveUp { cause, failures };
        }
        let attempt = failures;
        let delay_ms = self.backoff_delay(attempt);
        self.total_restarts = self.total_restarts.saturating_add(1);
        RestartDecision::Restart {
            delay_ms,
            attempt,
            cause,
        }
    }

    /// Clears crash history after a stable ready/running period.
    pub fn record_stable(&mut self) {
        self.failures.clear();
        self.capped = false;
    }

    /// Removes failure timestamps outside the crash window.
    fn prune(&mut self, now_ms: u64) {
        while let Some(front) = self.failures.front().copied() {
            if now_ms.saturating_sub(front) > self.policy.crash_window_ms {
                let _removed = self.failures.pop_front();
            } else {
                break;
            }
        }
        if self.failures.is_empty() {
            self.capped = false;
        }
    }

    /// Computes capped exponential backoff for an attempt.
    fn backoff_delay(&self, attempt: u32) -> u64 {
        let shift = attempt.saturating_sub(1).min(63);
        let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
        self.policy
            .base_delay_ms
            .saturating_mul(factor)
            .min(self.policy.max_delay_ms)
    }
}
