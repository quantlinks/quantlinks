// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Listen-before-talk and CSMA retry/backoff state.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "exponential backoff windows are bounded by configuration and saturating arithmetic"
)]

use crate::error::AirError;

/// CSMA/LBT configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LbtConfig {
    /// Minimum backoff window in milliseconds.
    pub backoff_min_ms: u64,
    /// Maximum backoff window in milliseconds.
    pub backoff_max_ms: u64,
    /// Maximum retry attempts before failure.
    pub max_retries: u32,
}

impl LbtConfig {
    /// Creates a validated LBT configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for invalid backoff bounds.
    pub const fn new(
        backoff_min_ms: u64,
        backoff_max_ms: u64,
        max_retries: u32,
    ) -> Result<Self, AirError> {
        if backoff_min_ms == 0 || backoff_max_ms < backoff_min_ms {
            return Err(AirError::InvalidConfig(
                "LBT backoff requires 0 < min <= max",
            ));
        }
        Ok(Self {
            backoff_min_ms,
            backoff_max_ms,
            max_retries,
        })
    }
}

/// LBT/CSMA state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LbtState {
    /// Ready to assess the channel.
    Idle,
    /// Waiting for a backoff deadline.
    Backoff {
        /// Retry attempt count.
        retry: u32,
        /// Virtual deadline in milliseconds.
        deadline_ms: u64,
    },
    /// Channel was clear and transmission is permitted.
    Ready,
    /// Retries exhausted.
    Failed,
}

/// Decision returned by an LBT evaluation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LbtDecision {
    /// Transmit now.
    Transmit,
    /// Defer until the deadline.
    Defer {
        /// Virtual time in milliseconds.
        until_ms: u64,
    },
    /// Retries exhausted.
    Failed {
        /// Number of retries attempted.
        retries: u32,
    },
}

/// Deterministic LBT/CSMA controller with exponential backoff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LbtController {
    /// Configuration.
    config: LbtConfig,
    /// Current state.
    state: LbtState,
    /// Retry count.
    retries: u32,
}

impl LbtController {
    /// Creates an idle LBT controller.
    #[must_use]
    pub const fn new(config: LbtConfig) -> Self {
        Self {
            config,
            state: LbtState::Idle,
            retries: 0,
        }
    }

    /// Returns the current state.
    #[must_use]
    pub const fn state(&self) -> LbtState {
        self.state
    }

    /// Returns the retry count.
    #[must_use]
    pub const fn retries(&self) -> u32 {
        self.retries
    }

    /// Resets to idle.
    pub const fn reset(&mut self) {
        self.state = LbtState::Idle;
        self.retries = 0;
    }

    /// Evaluates a channel-busy observation at `now_ms` with deterministic RNG.
    pub fn evaluate(&mut self, now_ms: u64, channel_busy: bool, rng_value: u64) -> LbtDecision {
        if channel_busy {
            return self.schedule_backoff(now_ms, rng_value);
        }
        match self.state {
            LbtState::Backoff { deadline_ms, .. } => {
                if now_ms >= deadline_ms {
                    self.state = LbtState::Ready;
                    LbtDecision::Transmit
                } else {
                    LbtDecision::Defer {
                        until_ms: deadline_ms,
                    }
                }
            }
            LbtState::Failed => LbtDecision::Failed {
                retries: self.retries,
            },
            LbtState::Idle | LbtState::Ready => {
                self.state = LbtState::Ready;
                LbtDecision::Transmit
            }
        }
    }

    /// Confirms a successful transmission and resets retries/state.
    pub const fn confirm_transmit(&mut self) {
        self.state = LbtState::Idle;
        self.retries = 0;
    }

    /// Handles a transmit failure by scheduling backoff.
    pub fn on_transmit_failure(&mut self, now_ms: u64, rng_value: u64) -> LbtDecision {
        self.schedule_backoff(now_ms, rng_value)
    }

    /// Schedules exponential backoff or returns failure when retries are exhausted.
    fn schedule_backoff(&mut self, now_ms: u64, rng_value: u64) -> LbtDecision {
        if self.state == LbtState::Failed || self.retries >= self.config.max_retries {
            self.state = LbtState::Failed;
            return LbtDecision::Failed {
                retries: self.retries,
            };
        }
        self.retries = self.retries.saturating_add(1);
        let shift = self.retries.min(16);
        let factor = 1_u64.checked_shl(shift).unwrap_or(u64::MAX);
        let window = self
            .config
            .backoff_min_ms
            .saturating_mul(factor)
            .min(self.config.backoff_max_ms);
        let half = window / 2;
        let delay = if half == 0 {
            1
        } else {
            half.saturating_add(rng_value % half.saturating_add(1))
        };
        let deadline_ms = now_ms.saturating_add(delay);
        self.state = LbtState::Backoff {
            retry: self.retries,
            deadline_ms,
        };
        LbtDecision::Defer {
            until_ms: deadline_ms,
        }
    }
}
