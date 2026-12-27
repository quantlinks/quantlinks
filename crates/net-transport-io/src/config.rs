// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Socket buffer tuning, pacing hooks, constrained-path detection, and
//! transport tuning pass-through.

use net_transport_proto::{CongestionAlgorithm, TransportError, TransportTuning};

use crate::error::IoError;

/// Standard receive/send socket buffer size (8 MiB).
pub const STANDARD_SOCKET_BUFFER_BYTES: usize = 8 * 1024 * 1024;
/// High-bandwidth-delay-product receive/send buffer size (16 MiB).
pub const HIGH_BDP_SOCKET_BUFFER_BYTES: usize = 16 * 1024 * 1024;
/// Constrained-path receive/send buffer size (1 MiB).
pub const CONSTRAINED_SOCKET_BUFFER_BYTES: usize = 1024 * 1024;
/// Maximum accepted socket buffer request (64 MiB).
pub const MAX_SOCKET_BUFFER_BYTES: usize = 64 * 1024 * 1024;
/// Linux sysctl guidance for 16 MiB socket buffers.
pub const RMEM_MAX_GUIDANCE: &str = "net.core.rmem_max=16777216 net.core.wmem_max=16777216";
/// Transport stream window on a constrained path (64 KiB, matching proto policy).
pub const CONSTRAINED_WINDOW_BYTES: u64 = 65_536;
/// Transport stream window on a standard path (8 MiB).
pub const STANDARD_WINDOW_BYTES: u64 = 8_388_608;
/// Transport stream window on a high-BDP path (16 MiB).
pub const HIGH_BDP_WINDOW_BYTES: u64 = 16_777_216;
/// Queue-delay threshold that triggers constrained-path window shrink.
pub const CONSTRAINED_QUEUE_DELAY_MS: u32 = 50;
/// Loss threshold in parts per million that triggers constrained-path shrink.
pub const CONSTRAINED_LOSS_PPM: u32 = 10_000;
/// ECN CE threshold in parts per million that triggers constrained-path shrink.
pub const CONSTRAINED_ECN_CE_PPM: u32 = 100_000;
/// Bandwidth threshold below which a path is considered constrained (1 MiB/s).
pub const CONSTRAINED_BANDWIDTH_BPS: u64 = 8 * 1024 * 1024;

/// Returns operator guidance for raising Linux UDP socket buffer ceilings.
#[must_use]
pub const fn rmem_max_guidance() -> &'static str {
    RMEM_MAX_GUIDANCE
}

/// Receive and send socket buffer sizing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SocketBuffers {
    /// `SO_RCVBUF` request in bytes.
    pub recv_bytes: usize,
    /// `SO_SNDBUF` request in bytes.
    pub send_bytes: usize,
}

impl Default for SocketBuffers {
    fn default() -> Self {
        Self::standard()
    }
}

impl SocketBuffers {
    /// Standard 8 MiB buffers.
    #[must_use]
    pub const fn standard() -> Self {
        Self {
            recv_bytes: STANDARD_SOCKET_BUFFER_BYTES,
            send_bytes: STANDARD_SOCKET_BUFFER_BYTES,
        }
    }

    /// High-BDP 16 MiB buffers.
    #[must_use]
    pub const fn high_bdp() -> Self {
        Self {
            recv_bytes: HIGH_BDP_SOCKET_BUFFER_BYTES,
            send_bytes: HIGH_BDP_SOCKET_BUFFER_BYTES,
        }
    }

    /// Constrained-path 1 MiB buffers.
    #[must_use]
    pub const fn constrained() -> Self {
        Self {
            recv_bytes: CONSTRAINED_SOCKET_BUFFER_BYTES,
            send_bytes: CONSTRAINED_SOCKET_BUFFER_BYTES,
        }
    }

    /// Selects buffers from the transport tuning profile.
    #[must_use]
    pub const fn from_transport_tuning(tuning: &TransportTuning) -> Self {
        if tuning.constrained {
            Self::constrained()
        } else if tuning.high_bdp {
            Self::high_bdp()
        } else {
            Self::standard()
        }
    }

    /// Validates buffer sizes.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for zero or absurdly large buffer sizes.
    pub const fn validate(&self) -> Result<(), IoError> {
        if self.recv_bytes == 0 || self.send_bytes == 0 {
            return Err(IoError::InvalidConfig(
                "socket buffer sizes must be non-zero",
            ));
        }
        if self.recv_bytes > MAX_SOCKET_BUFFER_BYTES || self.send_bytes > MAX_SOCKET_BUFFER_BYTES {
            return Err(IoError::InvalidConfig(
                "socket buffer size exceeds 64 MiB ceiling",
            ));
        }
        Ok(())
    }
}

/// Complete socket configuration used when binding a driver.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SocketConfig {
    /// Receive/send buffer sizing.
    pub buffers: SocketBuffers,
    /// Bind in non-blocking mode.
    pub nonblocking: bool,
    /// Request Linux GSO/GRO and batched syscalls when supported.
    pub enable_offload: bool,
    /// Optional read timeout in milliseconds for blocking drivers.
    pub read_timeout_ms: Option<u64>,
}

impl Default for SocketConfig {
    fn default() -> Self {
        Self {
            buffers: SocketBuffers::default(),
            nonblocking: false,
            enable_offload: true,
            read_timeout_ms: None,
        }
    }
}

impl SocketConfig {
    /// Creates a socket configuration from transport tuning.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] when derived buffers are invalid.
    pub fn from_transport_tuning(tuning: &TransportTuning) -> Result<Self, IoError> {
        let buffers = SocketBuffers::from_transport_tuning(tuning);
        buffers.validate()?;
        Ok(Self {
            buffers,
            ..Self::default()
        })
    }

    /// Sets socket buffer sizing.
    #[must_use]
    pub const fn with_buffers(mut self, buffers: SocketBuffers) -> Self {
        self.buffers = buffers;
        self
    }

    /// Sets the optional read timeout in milliseconds.
    #[must_use]
    pub const fn with_read_timeout_ms(mut self, timeout_ms: Option<u64>) -> Self {
        self.read_timeout_ms = timeout_ms;
        self
    }

    /// Enables or disables offload probing.
    #[must_use]
    pub const fn with_offload(mut self, enable_offload: bool) -> Self {
        self.enable_offload = enable_offload;
        self
    }

    /// Sets non-blocking mode.
    #[must_use]
    pub const fn with_nonblocking(mut self, nonblocking: bool) -> Self {
        self.nonblocking = nonblocking;
        self
    }

    /// Validates the configuration.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for invalid buffer sizes or timeouts.
    pub fn validate(&self) -> Result<(), IoError> {
        self.buffers.validate()?;
        if self.read_timeout_ms == Some(0) {
            return Err(IoError::InvalidConfig(
                "read timeout must be absent or non-zero",
            ));
        }
        Ok(())
    }
}

/// Adaptive pacing configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PacingConfig {
    /// Whether pacing is active.
    pub enabled: bool,
    /// Link rate in bits per second.
    pub rate_bps: u64,
    /// Maximum burst credit in bytes.
    pub burst_bytes: u64,
}

impl Default for PacingConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            rate_bps: CONSTRAINED_BANDWIDTH_BPS,
            burst_bytes: 16 * 1024,
        }
    }
}

impl PacingConfig {
    /// Validates pacing parameters.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for zero rate or burst.
    pub const fn validate(&self) -> Result<(), IoError> {
        if self.enabled && (self.rate_bps == 0 || self.burst_bytes == 0) {
            return Err(IoError::InvalidConfig(
                "enabled pacing requires non-zero rate and burst",
            ));
        }
        Ok(())
    }
}

/// Deterministic token-bucket pacer driven by injected millisecond time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenBucketPacer {
    /// Whether pacing is active.
    enabled: bool,
    /// Link rate in bits per second.
    rate_bps: u64,
    /// Maximum burst credit in bytes.
    burst_bytes: u64,
    /// Currently available token credit in bytes.
    available_bytes: u64,
    /// Last injected millisecond timestamp used for refill.
    last_refill_ms: u64,
}

impl TokenBucketPacer {
    /// Creates a pacer from configuration.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] for invalid pacing values.
    pub fn new(config: PacingConfig) -> Result<Self, IoError> {
        config.validate()?;
        Ok(Self {
            enabled: config.enabled,
            rate_bps: config.rate_bps,
            burst_bytes: config.burst_bytes,
            available_bytes: config.burst_bytes,
            last_refill_ms: 0,
        })
    }

    /// Returns whether pacing is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the current link rate in bits per second.
    #[must_use]
    pub const fn rate_bps(&self) -> u64 {
        self.rate_bps
    }

    /// Returns available token credit in bytes.
    #[must_use]
    pub const fn available_bytes(&self) -> u64 {
        self.available_bytes
    }

    /// Updates the link rate from an adaptive link signal.
    pub const fn set_rate_bps(&mut self, rate_bps: u64) {
        if rate_bps > 0 {
            self.rate_bps = rate_bps;
        }
    }

    /// Refills the bucket up to `now_ms`, saturating on clock movement.
    #[allow(
        clippy::integer_division_remainder_used,
        reason = "pacing converts bits per second and milliseconds into bytes"
    )]
    pub fn refill(&mut self, now_ms: u64) {
        if !self.enabled || now_ms <= self.last_refill_ms {
            self.last_refill_ms = now_ms;
            return;
        }
        let elapsed_ms = now_ms.saturating_sub(self.last_refill_ms);
        let bytes_per_sec = self.rate_bps / 8;
        let credit = (u128::from(bytes_per_sec).saturating_mul(u128::from(elapsed_ms))
            / 1_000_u128)
            .min(u128::from(u64::MAX));
        let credit_u64 = u64::try_from(credit).unwrap_or(u64::MAX);
        self.available_bytes = self
            .available_bytes
            .saturating_add(credit_u64)
            .min(self.burst_bytes);
        self.last_refill_ms = now_ms;
    }

    /// Attempts to consume pacing credit for a packet of `bytes`.
    pub fn try_acquire(&mut self, bytes: u64, now_ms: u64) -> bool {
        if !self.enabled {
            return true;
        }
        self.refill(now_ms);
        if bytes <= self.available_bytes {
            self.available_bytes = self.available_bytes.saturating_sub(bytes);
            true
        } else {
            false
        }
    }

    /// Returns the deterministic delay in milliseconds until `bytes` is sendable.
    #[allow(
        clippy::arithmetic_side_effects,
        clippy::integer_division_remainder_used,
        reason = "pacing converts a byte deficit into a millisecond delay using bounded u128 math"
    )]
    pub fn delay_until_available_ms(&mut self, bytes: u64, now_ms: u64) -> u64 {
        if !self.enabled {
            return 0;
        }
        self.refill(now_ms);
        let deficit = bytes.saturating_sub(self.available_bytes);
        if deficit == 0 {
            return 0;
        }
        let bytes_per_sec = (self.rate_bps / 8).max(1);
        let millis = u128::from(deficit)
            .saturating_mul(1_000_u128)
            .saturating_add(u128::from(bytes_per_sec).saturating_sub(1))
            / u128::from(bytes_per_sec);
        u64::try_from(millis).unwrap_or(u64::MAX)
    }
}

/// Inputs used to detect a constrained path and shrink windows dynamically.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConstrainedPathInputs {
    /// Constrained flag reported by `net-transport-proto` policy.
    pub proto_constrained: bool,
    /// Measured round-trip time in milliseconds.
    pub rtt_ms: u32,
    /// Minimum observed round-trip time in milliseconds.
    pub min_rtt_ms: u32,
    /// Queueing delay in milliseconds.
    pub queue_delay_ms: u32,
    /// Packet loss in parts per million.
    pub loss_ppm: u32,
    /// ECN CE-marked packet ratio in parts per million.
    pub ecn_ce_ppm: u32,
    /// Estimated bottleneck bandwidth in bits per second.
    pub bandwidth_bps: u64,
}

impl Default for ConstrainedPathInputs {
    fn default() -> Self {
        Self {
            proto_constrained: false,
            rtt_ms: 20,
            min_rtt_ms: 20,
            queue_delay_ms: 0,
            loss_ppm: 0,
            ecn_ce_ppm: 0,
            bandwidth_bps: 100_000_000,
        }
    }
}

/// Reason a path was classified as constrained.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShrinkReason {
    /// The proto policy marked the profile constrained.
    ProtoConstrained,
    /// Queueing delay exceeded the constrained threshold.
    QueueDelay,
    /// Packet loss exceeded the constrained threshold.
    Loss,
    /// ECN congestion marking exceeded the constrained threshold.
    Ecn,
    /// Estimated bandwidth fell below the constrained threshold.
    LowBandwidth,
}

/// Result of constrained-path evaluation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConstrainedDecision {
    /// Whether the path should be treated as constrained.
    pub constrained: bool,
    /// Effective stream window bytes.
    pub window_bytes: u64,
    /// Pacing rate passed to the link pacer.
    pub pacing_rate_bps: u64,
    /// Reasons contributing to the decision.
    pub reasons: Vec<ShrinkReason>,
}

impl ConstrainedDecision {
    /// Evaluates configured transport tuning and path signals.
    #[must_use]
    pub fn evaluate(tuning: &TransportTuning, inputs: &ConstrainedPathInputs) -> Self {
        let mut reasons = Vec::new();
        if tuning.constrained || inputs.proto_constrained {
            reasons.push(ShrinkReason::ProtoConstrained);
        }
        if inputs.queue_delay_ms > CONSTRAINED_QUEUE_DELAY_MS {
            reasons.push(ShrinkReason::QueueDelay);
        }
        if inputs.loss_ppm > CONSTRAINED_LOSS_PPM {
            reasons.push(ShrinkReason::Loss);
        }
        if inputs.ecn_ce_ppm > CONSTRAINED_ECN_CE_PPM {
            reasons.push(ShrinkReason::Ecn);
        }
        if inputs.bandwidth_bps < CONSTRAINED_BANDWIDTH_BPS {
            reasons.push(ShrinkReason::LowBandwidth);
        }
        let constrained = !reasons.is_empty();
        let window_bytes = if constrained {
            CONSTRAINED_WINDOW_BYTES
        } else if tuning.high_bdp {
            HIGH_BDP_WINDOW_BYTES
        } else {
            STANDARD_WINDOW_BYTES
        };
        let pacing_rate_bps = if constrained {
            inputs.bandwidth_bps.max(1)
        } else if inputs.bandwidth_bps == 0 {
            PacingConfig::default().rate_bps
        } else {
            inputs.bandwidth_bps
        };
        Self {
            constrained,
            window_bytes,
            pacing_rate_bps,
            reasons,
        }
    }
}

/// Transport tuning and socket policy passed from `net-transport-proto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportPolicy {
    /// Congestion controller, ECN, pacing, and protocol tuning preserved from proto.
    pub tuning: TransportTuning,
    /// Socket buffer sizing derived from the effective tuning profile.
    pub socket_buffers: SocketBuffers,
    /// Pacing configuration derived from the effective tuning profile.
    pub pacing: PacingConfig,
}

impl TransportPolicy {
    /// Creates a policy, validating that proto can build its `TransportConfig`.
    ///
    /// # Errors
    ///
    /// Maps proto configuration validation failures to [`IoError::InvalidConfig`].
    pub fn new(tuning: TransportTuning) -> Result<Self, IoError> {
        validate_transport_tuning(&tuning)?;
        let socket_buffers = SocketBuffers::from_transport_tuning(&tuning);
        socket_buffers.validate()?;
        let pacing = if tuning.pacing_enabled {
            PacingConfig {
                enabled: true,
                rate_bps: if tuning.constrained {
                    CONSTRAINED_BANDWIDTH_BPS
                } else {
                    10_000_000_000
                },
                burst_bytes: 16 * 1024,
            }
        } else {
            PacingConfig {
                enabled: false,
                rate_bps: 1,
                burst_bytes: 1,
            }
        };
        pacing.validate()?;
        Ok(Self {
            tuning,
            socket_buffers,
            pacing,
        })
    }

    /// Returns the congestion controller configured in proto.
    #[must_use]
    pub const fn congestion(&self) -> CongestionAlgorithm {
        self.tuning.congestion
    }

    /// Returns whether ECN pass-through is enabled.
    #[must_use]
    pub const fn ecn_enabled(&self) -> bool {
        self.tuning.ecn_enabled
    }

    /// Returns whether pacing pass-through is enabled.
    #[must_use]
    pub const fn pacing_enabled(&self) -> bool {
        self.tuning.pacing_enabled
    }

    /// Applies constrained-path detection to shrink windows and socket buffers.
    #[must_use]
    pub fn apply_constrained_path(
        &mut self,
        inputs: &ConstrainedPathInputs,
    ) -> ConstrainedDecision {
        let decision = ConstrainedDecision::evaluate(&self.tuning, inputs);
        self.tuning.constrained = decision.constrained;
        if decision.constrained {
            self.tuning.high_bdp = false;
        }
        self.socket_buffers = SocketBuffers::from_transport_tuning(&self.tuning);
        self.pacing.rate_bps = decision.pacing_rate_bps;
        decision
    }

    /// Validates that the current tuning builds a valid `noq-proto` config.
    ///
    /// # Errors
    ///
    /// Returns [`IoError::InvalidConfig`] when proto rejects the tuning.
    pub fn validate(&self) -> Result<(), IoError> {
        validate_transport_tuning(&self.tuning)
    }
}

/// Validates tuning via `net-transport-proto` without exposing `noq-proto` types.
///
/// # Errors
///
/// Returns [`IoError::InvalidConfig`] when proto cannot build a `TransportConfig`.
pub fn validate_transport_tuning(tuning: &TransportTuning) -> Result<(), IoError> {
    tuning
        .to_noq_transport_config()
        .map(|_config| ())
        .map_err(|error| match error {
            TransportError::InvalidConfig(reason) => IoError::InvalidConfig(reason),
            _ => IoError::InvalidConfig("proto tuning validation failed"),
        })
}
