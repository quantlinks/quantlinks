//! Time-confidence estimation from NTS/Roughtime anchors plus peer-median
//! offsets. All inputs are injected; this crate never reads a wall clock.

use alloc::string::String;
use alloc::vec::Vec;

use net_auth::TimeConfidence;
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Source of a clock-offset sample.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSourceKind {
    /// Authenticated NTS time sample.
    Nts,
    /// Authenticated Roughtime sample.
    Roughtime,
    /// Peer-reported offset used for median cross-checking.
    Peer,
}

/// One injected time sample: local clock minus true clock in milliseconds.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TimeSample {
    /// Sample source.
    pub source: TimeSourceKind,
    /// Offset to add to local time to reach true time, in milliseconds.
    pub offset_ms: i64,
    /// Source uncertainty in milliseconds.
    pub uncertainty_ms: u64,
}

impl TimeSample {
    /// Creates a sample.
    #[must_use]
    pub const fn new(source: TimeSourceKind, offset_ms: i64, uncertainty_ms: u64) -> Self {
        Self {
            source,
            offset_ms,
            uncertainty_ms,
        }
    }
}

/// Maximum authenticated-vs-peer median disagreement tolerated (60 seconds).
pub const MAX_PEER_MEDIAN_DISAGREEMENT_MS: u64 = 60_000;
/// Minimum uncertainty floor applied to a confidence interval (250 ms).
pub const BASE_UNCERTAINTY_MS: u64 = 250;

/// Time-confidence input configuration stored by the daemon.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TimeConfig {
    /// Precomputed confidence interval for deterministic tests/embedded use.
    Fixed(TimeConfidence),
    /// Estimate a confidence interval from injected NTS/Roughtime/peer samples.
    Samples {
        /// Local Unix time in milliseconds at sample collection time.
        local_unix_ms: u64,
        /// Collected offset samples.
        samples: Vec<TimeSample>,
    },
}

impl TimeConfig {
    /// Resolves this configuration into a validated time-confidence interval.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::TimeUnavailable`] when samples are absent or
    /// inconsistent.
    pub fn resolve(&self) -> Result<TimeConfidence, DaemonError> {
        match self {
            Self::Fixed(confidence) => Ok(*confidence),
            Self::Samples {
                local_unix_ms,
                samples,
            } => TimeConfidenceEstimator::from_samples(samples).estimate(*local_unix_ms),
        }
    }
}

/// Estimates a defensive `TimeConfidence` interval.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TimeConfidenceEstimator {
    /// NTS and Roughtime anchors.
    authenticated: Vec<TimeSample>,
    /// Peer samples used only for median cross-checking.
    peers: Vec<TimeSample>,
}

impl TimeConfidenceEstimator {
    /// Creates an estimator from collected samples.
    #[must_use]
    pub fn from_samples(samples: &[TimeSample]) -> Self {
        let mut estimator = Self::default();
        for sample in samples {
            match sample.source {
                TimeSourceKind::Nts | TimeSourceKind::Roughtime => {
                    estimator.authenticated.push(*sample);
                }
                TimeSourceKind::Peer => estimator.peers.push(*sample),
            }
        }
        estimator
    }

    /// Adds an authenticated sample.
    pub fn add_authenticated(&mut self, sample: TimeSample) {
        if matches!(
            sample.source,
            TimeSourceKind::Nts | TimeSourceKind::Roughtime
        ) {
            self.authenticated.push(sample);
        }
    }

    /// Adds a peer median sample.
    pub fn add_peer(&mut self, sample: TimeSample) {
        if sample.source == TimeSourceKind::Peer {
            self.peers.push(sample);
        }
    }

    /// Returns the current authenticated sample count.
    #[must_use]
    pub const fn authenticated_count(&self) -> usize {
        self.authenticated.len()
    }

    /// Returns the current peer sample count.
    #[must_use]
    pub const fn peer_count(&self) -> usize {
        self.peers.len()
    }

    /// Computes the confidence interval at the injected local time.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::TimeUnavailable`] when no authenticated anchor
    /// exists, the offset overflows, or an outlier peer pulls the peer median
    /// more than [`MAX_PEER_MEDIAN_DISAGREEMENT_MS`] from the anchors.
    #[allow(
        clippy::integer_division_remainder_used,
        reason = "millisecond-to-second scaling is exact integer division"
    )]
    pub fn estimate(&self, local_unix_ms: u64) -> Result<TimeConfidence, DaemonError> {
        if self.authenticated.is_empty() {
            return Err(DaemonError::TimeUnavailable(String::from(
                "no authenticated NTS or Roughtime samples",
            )));
        }
        let auth_offsets: Vec<i64> = self.authenticated.iter().map(|s| s.offset_ms).collect();
        let auth_median = median_i64(&auth_offsets).ok_or_else(|| {
            DaemonError::TimeUnavailable(String::from("no authenticated offset median"))
        })?;
        let auth_min = auth_offsets.iter().copied().min().unwrap_or(auth_median);
        let auth_max = auth_offsets.iter().copied().max().unwrap_or(auth_median);
        let auth_spread = auth_max.abs_diff(auth_min);

        let (disagreement, peer_spread) = if self.peers.is_empty() {
            (0_u64, 0_u64)
        } else {
            let peer_offsets: Vec<i64> = self.peers.iter().map(|s| s.offset_ms).collect();
            let peer_median = median_i64(&peer_offsets).ok_or_else(|| {
                DaemonError::TimeUnavailable(String::from("no peer median offset"))
            })?;
            let disagreement = peer_median.abs_diff(auth_median);
            if disagreement > MAX_PEER_MEDIAN_DISAGREEMENT_MS {
                return Err(DaemonError::TimeUnavailable(alloc::format!(
                    "peer median offset disagrees with authenticated anchors by {disagreement} ms"
                )));
            }
            let peer_min = peer_offsets.iter().copied().min().unwrap_or(peer_median);
            let peer_max = peer_offsets.iter().copied().max().unwrap_or(peer_median);
            (disagreement, peer_max.abs_diff(peer_min))
        };

        let sample_uncertainty = self
            .authenticated
            .iter()
            .map(|sample| sample.uncertainty_ms)
            .max()
            .unwrap_or(0);
        let uncertainty_ms = BASE_UNCERTAINTY_MS
            .saturating_add(auth_spread)
            .saturating_add(peer_spread)
            .saturating_add(disagreement)
            .max(sample_uncertainty);
        let adjusted_ms = apply_offset(local_unix_ms, auth_median)?;
        let point_secs = adjusted_ms / 1_000;
        let uncertainty_secs = uncertainty_ms.saturating_add(999) / 1_000;
        let earliest = point_secs.saturating_sub(uncertainty_secs);
        let latest = point_secs.saturating_add(uncertainty_secs);
        TimeConfidence::from_interval(earliest, latest)
            .map_err(|error| DaemonError::TimeUnavailable(error.to_string()))
    }
}

/// Applies a signed millisecond offset to an unsigned local time.
fn apply_offset(local_unix_ms: u64, offset_ms: i64) -> Result<u64, DaemonError> {
    let local = i128::from(local_unix_ms);
    let offset = i128::from(offset_ms);
    let adjusted = local.saturating_add(offset);
    if adjusted < 0 {
        return Err(DaemonError::TimeUnavailable(String::from(
            "adjusted time predates Unix epoch",
        )));
    }
    u64::try_from(adjusted)
        .map_err(|_| DaemonError::TimeUnavailable(String::from("time confidence overflow")))
}

/// Computes the median of a non-empty i64 slice.
#[allow(
    clippy::integer_division_remainder_used,
    reason = "even-length median averaging is exact integer division"
)]
fn median_i64(values: &[i64]) -> Option<i64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let mid = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        let left = sorted.get(mid.checked_sub(1)?)?;
        let right = sorted.get(mid)?;
        Some(left.saturating_add(*right) / 2)
    } else {
        sorted.get(mid).copied()
    }
}
