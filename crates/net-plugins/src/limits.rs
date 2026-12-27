// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Plugin resource limits and accounting for fuel, memory, and disk quota.

use serde::{Deserialize, Serialize};

use crate::error::PluginError;

/// Default maximum linear memory per plugin instance (16 MiB).
pub const DEFAULT_MAX_MEMORY_BYTES: u64 = 16 * 1024 * 1024;
/// Default maximum fuel per plugin instance.
pub const DEFAULT_MAX_FUEL: u64 = 10_000_000;
/// Default maximum disk quota per plugin (64 MiB).
pub const DEFAULT_MAX_DISK_BYTES: u64 = 64 * 1024 * 1024;
/// Hard cap on plugin linear memory (`1 GiB`) to bound host memory use.
pub const HARD_MAX_MEMORY_BYTES: u64 = 1024 * 1024 * 1024;
/// Hard cap on plugin fuel per instance.
pub const HARD_MAX_FUEL: u64 = 10_000_000_000;

/// Per-plugin memory, fuel, and disk limits from a signed manifest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PluginLimits {
    /// Maximum linear memory bytes per instance.
    pub max_memory_bytes: u64,
    /// Maximum fuel units per instance.
    pub max_fuel: u64,
    /// Maximum disk bytes charged to this plugin.
    pub max_disk_bytes: u64,
}

impl Default for PluginLimits {
    fn default() -> Self {
        Self {
            max_memory_bytes: DEFAULT_MAX_MEMORY_BYTES,
            max_fuel: DEFAULT_MAX_FUEL,
            max_disk_bytes: DEFAULT_MAX_DISK_BYTES,
        }
    }
}

impl PluginLimits {
    /// Creates validated limits.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::InvalidConfig`] for zero or excessive limits.
    pub const fn new(
        max_memory_bytes: u64,
        max_fuel: u64,
        max_disk_bytes: u64,
    ) -> Result<Self, PluginError> {
        if max_memory_bytes == 0 || max_memory_bytes > HARD_MAX_MEMORY_BYTES {
            return Err(PluginError::InvalidConfig(
                "plugin memory limit must be 1 byte to 1 GiB",
            ));
        }
        if max_fuel == 0 || max_fuel > HARD_MAX_FUEL {
            return Err(PluginError::InvalidConfig(
                "plugin fuel limit must be non-zero and bounded",
            ));
        }
        if max_disk_bytes == 0 {
            return Err(PluginError::InvalidConfig(
                "plugin disk limit must be non-zero",
            ));
        }
        Ok(Self {
            max_memory_bytes,
            max_fuel,
            max_disk_bytes,
        })
    }

    /// Validates limits loaded from a manifest.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::InvalidConfig`] when invalid.
    pub fn validate(&self) -> Result<(), PluginError> {
        Self::new(self.max_memory_bytes, self.max_fuel, self.max_disk_bytes)?;
        Ok(())
    }
}

/// Runtime resource accounting exposed to the control plane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceAccounting {
    /// Fuel consumed by the current/last instance.
    pub fuel_used: u64,
    /// Current accounted memory bytes.
    pub memory_bytes: u64,
    /// Peak accounted memory bytes.
    pub peak_memory_bytes: u64,
    /// Current disk bytes charged to the plugin.
    pub disk_bytes: u64,
}

impl ResourceAccounting {
    /// Creates zeroed accounting.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            fuel_used: 0,
            memory_bytes: 0,
            peak_memory_bytes: 0,
            disk_bytes: 0,
        }
    }

    /// Records fuel usage against a limit.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::FuelExhausted`] when usage reaches/exceeds the limit.
    pub const fn record_fuel(&mut self, used: u64, limit: u64) -> Result<(), PluginError> {
        self.fuel_used = self.fuel_used.saturating_add(used);
        if used >= limit || self.fuel_used >= limit {
            return Err(PluginError::FuelExhausted);
        }
        Ok(())
    }

    /// Records current memory usage against a limit.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::MemoryLimitExceeded`] when bytes exceed the limit.
    pub const fn record_memory(&mut self, bytes: u64, limit: u64) -> Result<(), PluginError> {
        if bytes > limit {
            return Err(PluginError::MemoryLimitExceeded);
        }
        self.memory_bytes = bytes;
        if bytes > self.peak_memory_bytes {
            self.peak_memory_bytes = bytes;
        }
        Ok(())
    }

    /// Charges disk bytes against a limit.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::DiskQuotaExceeded`] when the new total exceeds the limit.
    pub fn charge_disk(&mut self, bytes: u64, limit: u64) -> Result<(), PluginError> {
        let new_total = self
            .disk_bytes
            .checked_add(bytes)
            .ok_or(PluginError::DiskQuotaExceeded)?;
        if new_total > limit {
            return Err(PluginError::DiskQuotaExceeded);
        }
        self.disk_bytes = new_total;
        Ok(())
    }

    /// Releases disk bytes (saturating at zero).
    pub const fn release_disk(&mut self, bytes: u64) {
        self.disk_bytes = self.disk_bytes.saturating_sub(bytes);
    }

    /// Returns remaining disk bytes under a limit.
    #[must_use]
    pub const fn remaining_disk(&self, limit: u64) -> u64 {
        limit.saturating_sub(self.disk_bytes)
    }
}
