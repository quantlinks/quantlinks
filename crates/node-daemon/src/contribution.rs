// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Runtime bandwidth shaping and storage-contribution limits derived from
//! configuration.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "bounded contribution limit arithmetic uses saturating operations and validated divisors"
)]

use core::time::Duration;

use net_config::ContributionConfig;

/// Effective contribution policy shared with live daemon workers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ContributionLimits {
    /// Outbound traffic limit in kilobits per second (0 unlimited).
    pub upload_kbps: u32,
    /// Inbound traffic limit in kilobits per second (0 unlimited).
    pub download_kbps: u32,
    /// Storage contribution cap in MiB (0 disables contributed storage).
    pub storage_mib: u64,
}

impl ContributionLimits {
    /// Builds runtime limits from the declarative configuration section.
    #[must_use]
    pub const fn from_config(config: &ContributionConfig) -> Self {
        Self {
            upload_kbps: config.upload_limit_kbps,
            download_kbps: config.download_limit_kbps,
            storage_mib: config.storage_limit_mib,
        }
    }

    /// Returns effective store-and-forward bytes after applying a configured
    /// storage contribution cap. A zero contribution limit leaves the custody
    /// quota unchanged; a non-zero limit caps contributed storage.
    #[must_use]
    pub fn effective_storage_bytes(&self, custody_max_bytes: u64) -> u64 {
        if self.storage_mib == 0 {
            return custody_max_bytes;
        }
        let limit = self.storage_mib.saturating_mul(1024 * 1024);
        custody_max_bytes.min(limit)
    }

    /// Computes additional wait time required to keep `bytes` within a limit
    /// over `poll_interval` for either direction.
    #[must_use]
    pub fn throttle_delay(
        &self,
        tx_bytes: u64,
        rx_bytes: u64,
        poll_interval: Duration,
    ) -> Duration {
        let extra_tx = shaping_delay_ms(self.upload_kbps, tx_bytes, poll_interval);
        let extra_rx = shaping_delay_ms(self.download_kbps, rx_bytes, poll_interval);
        Duration::from_millis(extra_tx.max(extra_rx))
    }
}

/// Returns extra milliseconds needed beyond one poll interval to stay under
/// `limit_kbps` when `bytes` were moved during that poll.
fn shaping_delay_ms(limit_kbps: u32, bytes: u64, poll_interval: Duration) -> u64 {
    if limit_kbps == 0 || bytes == 0 {
        return 0;
    }
    let poll_ms = u64::try_from(poll_interval.as_millis()).unwrap_or(u64::MAX);
    let allowed_bytes = u64::from(limit_kbps).saturating_mul(poll_ms) / 8;
    if bytes <= allowed_bytes {
        return 0;
    }
    let excess = bytes.saturating_sub(allowed_bytes);
    excess.saturating_mul(8) / u64::from(limit_kbps)
}

#[cfg(test)]
mod tests {
    use super::{ContributionLimits, shaping_delay_ms};
    use core::time::Duration;
    use net_config::ContributionConfig;

    #[test]
    fn throttling_math_and_storage_caps_are_bounded() {
        let limits = ContributionLimits {
            upload_kbps: 800,
            download_kbps: 400,
            storage_mib: 10,
        };
        // 800 kbps = 100 bytes/ms; 20ms poll allows 2,000 bytes.
        assert_eq!(shaping_delay_ms(800, 1_000, Duration::from_millis(20)), 0);
        assert_eq!(shaping_delay_ms(800, 3_000, Duration::from_millis(20)), 10);
        assert_eq!(shaping_delay_ms(0, 99_999, Duration::from_millis(20)), 0);
        let delay = limits.throttle_delay(3_000, 5_000, Duration::from_millis(20));
        // download 400 kbps = 50 bytes/ms, allowed 1,000 bytes, excess 4,000 -> 80ms.
        assert_eq!(delay, Duration::from_millis(80));
        assert_eq!(
            limits.effective_storage_bytes(100 * 1024 * 1024),
            10 * 1024 * 1024
        );
        let disabled = ContributionLimits::from_config(&ContributionConfig::default());
        assert_eq!(
            disabled.effective_storage_bytes(64 * 1024 * 1024),
            64 * 1024 * 1024
        );
    }
}
