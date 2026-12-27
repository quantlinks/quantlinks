// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! TAI plan time, UTC display, and mission-time input conversion.

use core::fmt;

use crate::error::DtnError;

/// TAI time in seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct TaiTime(u64);

impl TaiTime {
    /// Creates a TAI timestamp.
    #[must_use]
    pub const fn new(secs: u64) -> Self {
        Self(secs)
    }

    /// Returns seconds since the TAI epoch.
    #[must_use]
    pub const fn secs(self) -> u64 {
        self.0
    }

    /// Adds seconds, returning a config error on overflow.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] on overflow.
    pub const fn checked_add(self, secs: u64) -> Result<Self, DtnError> {
        match self.0.checked_add(secs) {
            Some(value) => Ok(Self(value)),
            None => Err(DtnError::InvalidConfig("TAI time overflow")),
        }
    }

    /// Converts to UTC seconds using an injected TAI-UTC offset.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] if the offset exceeds TAI time.
    pub const fn to_utc(self, tai_minus_utc_secs: u64) -> Result<UtcTime, DtnError> {
        match self.0.checked_sub(tai_minus_utc_secs) {
            Some(value) => Ok(UtcTime(value)),
            None => Err(DtnError::InvalidConfig("TAI-UTC offset exceeds TAI time")),
        }
    }

    /// Converts mission time (seconds since mission epoch) to TAI.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] on overflow.
    pub const fn from_mission(
        mission_epoch_tai: Self,
        mission_secs: u64,
    ) -> Result<Self, DtnError> {
        mission_epoch_tai.checked_add(mission_secs)
    }
}

impl fmt::Display for TaiTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "TAI {}s", self.0)
    }
}

/// UTC display time in seconds (converted from TAI with injected offset).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct UtcTime(u64);

impl UtcTime {
    /// Creates a UTC timestamp.
    #[must_use]
    pub const fn new(secs: u64) -> Self {
        Self(secs)
    }

    /// Returns UTC seconds.
    #[must_use]
    pub const fn secs(self) -> u64 {
        self.0
    }

    /// Converts UTC back to TAI with the injected offset.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] on overflow.
    pub const fn to_tai(self, tai_minus_utc_secs: u64) -> Result<TaiTime, DtnError> {
        match self.0.checked_add(tai_minus_utc_secs) {
            Some(value) => Ok(TaiTime(value)),
            None => Err(DtnError::InvalidConfig("TAI time overflow")),
        }
    }
}

impl fmt::Display for UtcTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "UTC {}s", self.0)
    }
}

/// Mission-time input helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MissionClock {
    /// TAI time corresponding to mission time zero.
    epoch_tai: TaiTime,
}

impl MissionClock {
    /// Creates a mission clock.
    #[must_use]
    pub const fn new(epoch_tai: TaiTime) -> Self {
        Self { epoch_tai }
    }

    /// Converts mission seconds to TAI.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] on overflow.
    pub const fn to_tai(self, mission_secs: u64) -> Result<TaiTime, DtnError> {
        TaiTime::from_mission(self.epoch_tai, mission_secs)
    }

    /// Converts TAI to mission seconds if not before mission epoch.
    ///
    /// # Errors
    ///
    /// Returns [`DtnError::InvalidConfig`] before mission epoch.
    pub const fn from_tai(self, tai: TaiTime) -> Result<u64, DtnError> {
        match tai.secs().checked_sub(self.epoch_tai.secs()) {
            Some(value) => Ok(value),
            None => Err(DtnError::InvalidConfig("TAI time before mission epoch")),
        }
    }
}
