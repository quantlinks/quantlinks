//! Single-attempt non-blocking unannounce state machine for host suspend.

use crate::dht::DhtKey;
use crate::error::OverlayError;

/// Default unannounce timeout budget in milliseconds.
pub const DEFAULT_UNANNOUNCE_TIMEOUT_MS: u64 = 250;

/// Single unannounce attempt request emitted when entering standby.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnannounceRequest {
    /// Node key to unannounce.
    pub key: DhtKey,
    /// Absolute deadline tick in milliseconds.
    pub deadline_ms: u64,
    /// Attempt ordinal (always one per suspend cycle).
    pub attempt: u8,
}

impl UnannounceRequest {
    /// Returns whether the attempt deadline has passed at `now_ms`.
    #[must_use]
    pub const fn is_expired(&self, now_ms: u64) -> bool {
        now_ms >= self.deadline_ms
    }
}

/// Outcome of a single unannounce attempt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuspendOutcome {
    /// Attempt still in flight.
    Pending,
    /// Remote peers acknowledged unannounce.
    Acked,
    /// Attempt failed immediately.
    Failed,
    /// Attempt deadline elapsed without completion; no retry is attempted.
    TimedOut,
}

/// Suspend/contact-window lifecycle phase.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuspendPhase {
    /// Awake and in a contact window.
    Awake,
    /// Reached standby with no attempt in flight.
    Standby,
    /// Waiting for the single unannounce attempt or its timeout.
    Attempting {
        /// Attempt deadline tick in milliseconds.
        deadline_ms: u64,
    },
    /// Suspended after the attempt finished or timed out.
    Suspended,
}

/// Deterministic controller for single-attempt non-blocking unannounce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuspendController {
    /// Timeout budget in milliseconds.
    timeout_ms: u64,
    /// Current phase.
    phase: SuspendPhase,
    /// Whether an attempt was already emitted in this suspend cycle.
    attempted: bool,
    /// Total attempts emitted across cycles (for tests/metrics).
    attempts_made: u32,
    /// Last attempt outcome, if resolved.
    last_outcome: Option<SuspendOutcome>,
}

impl SuspendController {
    /// Creates a controller with a non-zero timeout budget.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::InvalidConfig`] for a zero timeout.
    pub const fn new(timeout_ms: u64) -> Result<Self, OverlayError> {
        if timeout_ms == 0 {
            return Err(OverlayError::InvalidConfig(
                "unannounce timeout must be non-zero",
            ));
        }
        Ok(Self {
            timeout_ms,
            phase: SuspendPhase::Awake,
            attempted: false,
            attempts_made: 0,
            last_outcome: None,
        })
    }

    /// Returns the current phase.
    #[must_use]
    pub const fn phase(&self) -> SuspendPhase {
        self.phase
    }

    /// Returns the total attempts emitted.
    #[must_use]
    pub const fn attempts_made(&self) -> u32 {
        self.attempts_made
    }

    /// Returns the last resolved outcome.
    #[must_use]
    pub const fn last_outcome(&self) -> Option<SuspendOutcome> {
        self.last_outcome
    }

    /// Emits the single unannounce attempt for this suspend cycle.
    ///
    /// This method is non-blocking: it only computes a deadline and returns the
    /// request. Any transport work happens asynchronously outside the state
    /// machine. Calling it a second time without starting a new cycle returns
    /// [`OverlayError::UnannounceAlreadyAttempted`]; there are no retries.
    ///
    /// # Errors
    ///
    /// Returns [`OverlayError::UnannounceAlreadyAttempted`] for a second
    /// attempt in the same cycle or [`OverlayError::InvalidConfig`] on deadline
    /// overflow.
    pub fn begin_suspend(
        &mut self,
        key: DhtKey,
        now_ms: u64,
    ) -> Result<UnannounceRequest, OverlayError> {
        if self.attempted {
            return Err(OverlayError::UnannounceAlreadyAttempted);
        }
        let deadline_ms = now_ms
            .checked_add(self.timeout_ms)
            .ok_or(OverlayError::InvalidConfig("unannounce deadline overflow"))?;
        self.attempted = true;
        self.attempts_made = self.attempts_made.saturating_add(1);
        self.phase = SuspendPhase::Attempting { deadline_ms };
        self.last_outcome = None;
        Ok(UnannounceRequest {
            key,
            deadline_ms,
            attempt: 1,
        })
    }

    /// Records an outcome for an in-flight attempt.
    pub const fn observe_outcome(&mut self, outcome: SuspendOutcome, now_ms: u64) {
        if !matches!(self.phase, SuspendPhase::Attempting { .. }) {
            return;
        }
        match outcome {
            SuspendOutcome::Pending => {
                let expired = matches!(
                    self.phase,
                    SuspendPhase::Attempting { deadline_ms } if now_ms >= deadline_ms
                );
                if expired {
                    self.phase = SuspendPhase::Suspended;
                    self.last_outcome = Some(SuspendOutcome::TimedOut);
                }
            }
            SuspendOutcome::Acked | SuspendOutcome::Failed | SuspendOutcome::TimedOut => {
                self.phase = SuspendPhase::Suspended;
                self.last_outcome = Some(outcome);
            }
        }
    }

    /// Advances timeout handling without blocking or retrying.
    ///
    /// Returns the resulting phase. If the deadline elapsed while attempting,
    /// transitions to [`SuspendPhase::Suspended`] with a timeout outcome.
    pub const fn advance(&mut self, now_ms: u64) -> SuspendPhase {
        if let SuspendPhase::Attempting { deadline_ms } = self.phase
            && now_ms >= deadline_ms
        {
            self.phase = SuspendPhase::Suspended;
            self.last_outcome = Some(SuspendOutcome::TimedOut);
        }
        self.phase
    }

    /// Immediately enters standby and starts a fresh suspend cycle.
    ///
    /// Always succeeds even if an unannounce attempt is in flight, ensuring
    /// standby transitions never stall.
    pub const fn enter_standby(&mut self) {
        self.phase = SuspendPhase::Standby;
        self.attempted = false;
        self.last_outcome = None;
    }

    /// Immediately enters an awake contact window and cancels any pending attempt.
    ///
    /// Always succeeds even if an unannounce attempt is in flight, ensuring
    /// contact-window transitions never stall.
    pub const fn enter_contact_window(&mut self) {
        self.phase = SuspendPhase::Awake;
        self.attempted = false;
        self.last_outcome = None;
    }
}
