// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Lease windows and injected time-confidence estimates.

use crate::error::AuthError;

/// A validity window for a delegation, invocation, or revocation bundle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    /// Optional start time (Unix seconds).
    not_before: Option<u64>,
    /// Expiry time (Unix seconds).
    not_after: u64,
}

impl Lease {
    /// Creates a validated lease window.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidLease`] if the window is inverted or empty.
    pub const fn new(not_before: Option<u64>, not_after: u64) -> Result<Self, AuthError> {
        if not_after == 0 {
            return Err(AuthError::InvalidLease("not_after must be non-zero"));
        }
        if let Some(start) = not_before
            && start >= not_after
        {
            return Err(AuthError::InvalidLease(
                "not_before must be before not_after",
            ));
        }
        Ok(Self {
            not_before,
            not_after,
        })
    }

    /// Returns the optional start time.
    #[must_use]
    pub const fn not_before(&self) -> Option<u64> {
        self.not_before
    }

    /// Returns the expiry time.
    #[must_use]
    pub const fn not_after(&self) -> u64 {
        self.not_after
    }

    /// Checks whether this window contains `child` (no lease expansion).
    #[must_use]
    pub fn contains(&self, child: &Self) -> bool {
        let parent_start = self.not_before.unwrap_or(0);
        let child_start = child.not_before.unwrap_or(0);
        child_start >= parent_start && child.not_after <= self.not_after
    }

    /// Validates the lease against an injected time-confidence estimate.
    ///
    /// Fails closed whenever any instant in the confidence interval could be
    /// outside the lease window.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::TokenExpired`], [`AuthError::TokenNotYetValid`], or
    /// [`AuthError::InsufficientTimeConfidence`].
    pub fn check_time(&self, time: &TimeConfidence) -> Result<(), AuthError> {
        if self.not_after < time.earliest_unix {
            return Err(AuthError::TokenExpired);
        }
        if let Some(start) = self.not_before
            && start > time.latest_unix
        {
            return Err(AuthError::TokenNotYetValid);
        }
        if self.not_after < time.latest_unix
            || self
                .not_before
                .is_some_and(|start| start > time.earliest_unix)
        {
            return Err(AuthError::InsufficientTimeConfidence);
        }
        Ok(())
    }
}

/// Time-confidence interval supplied by the daemon (never read from a clock here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeConfidence {
    /// Earliest plausible true time (Unix seconds).
    earliest_unix: u64,
    /// Latest plausible true time (Unix seconds).
    latest_unix: u64,
}

impl TimeConfidence {
    /// Builds a confidence interval around `point_unix` with ±`uncertainty_secs`.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidLease`] if the interval overflows.
    pub fn new(point_unix: u64, uncertainty_secs: u64) -> Result<Self, AuthError> {
        let earliest_unix = point_unix.saturating_sub(uncertainty_secs);
        let latest_unix = point_unix
            .checked_add(uncertainty_secs)
            .ok_or(AuthError::InvalidLease("time confidence overflow"))?;
        Ok(Self {
            earliest_unix,
            latest_unix,
        })
    }

    /// Builds a confidence interval from explicit bounds.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidLease`] if `earliest_unix > latest_unix`.
    pub const fn from_interval(earliest_unix: u64, latest_unix: u64) -> Result<Self, AuthError> {
        if earliest_unix > latest_unix {
            return Err(AuthError::InvalidLease("inverted time interval"));
        }
        Ok(Self {
            earliest_unix,
            latest_unix,
        })
    }

    /// Returns the earliest plausible time.
    #[must_use]
    pub const fn earliest(&self) -> u64 {
        self.earliest_unix
    }

    /// Returns the latest plausible time.
    #[must_use]
    pub const fn latest(&self) -> u64 {
        self.latest_unix
    }
}
