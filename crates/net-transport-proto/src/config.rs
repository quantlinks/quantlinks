// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! noq-proto transport tuning and session policy configuration.

use alloc::sync::Arc;
use core::time::Duration;

use net_envelope::{Envelope, TranscriptPolicy};
use noq_proto::congestion::{Bbr3Config, ControllerFactory, CubicConfig};
use noq_proto::{IdleTimeout, TransportConfig, VarInt};

use crate::alpn::Plane;
use crate::auth::AuthPolicy;
use crate::error::TransportError;

/// Congestion controller selection.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CongestionAlgorithm {
    /// BBR3 (BBR-family) primary controller.
    Bbr,
    /// CUBIC fallback controller.
    Cubic,
}

/// Platform-independent transmission tuning passed to `noq-proto`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransportTuning {
    /// Congestion controller.
    pub congestion: CongestionAlgorithm,
    /// Enable ECN marking hooks where the OS path supports it.
    pub ecn_enabled: bool,
    /// Enable packet pacing.
    pub pacing_enabled: bool,
    /// `High-BDP` fiber profile (`8–16 MiB` windows).
    pub high_bdp: bool,
    /// Constrained profile (shrink windows and disable aggressive probing).
    pub constrained: bool,
    /// Datagram receive buffer bytes.
    pub datagram_receive_buffer_bytes: usize,
    /// Datagram send buffer bytes.
    pub datagram_send_buffer_bytes: usize,
    /// Optional connection idle timeout in milliseconds.
    pub max_idle_timeout_ms: Option<u64>,
    /// Maximum concurrent QUIC Multipath paths (zero disables multipath).
    pub multipath_paths: u32,
}

impl Default for TransportTuning {
    fn default() -> Self {
        Self {
            congestion: CongestionAlgorithm::Bbr,
            ecn_enabled: true,
            pacing_enabled: true,
            high_bdp: false,
            constrained: false,
            datagram_receive_buffer_bytes: 1_048_576,
            datagram_send_buffer_bytes: 1_048_576,
            max_idle_timeout_ms: Some(30_000),
            multipath_paths: 4,
        }
    }
}

impl TransportTuning {
    /// Builds a `noq-proto::TransportConfig` applying these tuning values.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidConfig`] for unrepresentable `VarInt`
    /// window sizes or idle timeout values.
    pub fn to_noq_transport_config(&self) -> Result<TransportConfig, TransportError> {
        let mut config = TransportConfig::default();
        let factory: Arc<dyn ControllerFactory + Send + Sync> = match self.congestion {
            CongestionAlgorithm::Bbr => Arc::new(Bbr3Config::default()),
            CongestionAlgorithm::Cubic => Arc::new(CubicConfig::default()),
        };
        config.congestion_controller_factory(factory);

        let window_bytes = if self.constrained {
            65_536
        } else if self.high_bdp {
            16_777_216
        } else {
            8_388_608
        };
        let window = VarInt::try_from(window_bytes)
            .map_err(|_| TransportError::InvalidConfig("stream window VarInt overflow"))?;
        config.stream_receive_window(window);
        config.receive_window(window);
        config.send_window(window_bytes);
        config.datagram_receive_buffer_size(Some(self.datagram_receive_buffer_bytes));
        config.datagram_send_buffer_size(self.datagram_send_buffer_bytes);
        config.enable_segmentation_offload(!self.constrained);
        config.send_observed_address_reports(true);
        config.receive_observed_address_reports(true);
        if self.multipath_paths > 0 {
            config.max_concurrent_multipath_paths(self.multipath_paths);
        }
        if let Some(timeout_ms) = self.max_idle_timeout_ms {
            let timeout = IdleTimeout::try_from(Duration::from_millis(timeout_ms))
                .map_err(|_| TransportError::InvalidConfig("idle timeout VarInt overflow"))?;
            config.max_idle_timeout(Some(timeout));
        }
        Ok(config)
    }
}

/// Complete session policy and configuration.
#[derive(Debug, Clone)]
pub struct SessionConfig {
    /// Selected operating envelope for this path.
    pub envelope: Envelope,
    /// Transcript/suite/envelope downgrade-pinning policy.
    pub transcript_policy: TranscriptPolicy,
    /// Minimum accepted wire protocol version.
    pub min_protocol_version: u32,
    /// Maximum accepted wire protocol version.
    pub max_protocol_version: u32,
    /// Peer authentication policy.
    pub auth_policy: AuthPolicy,
    /// ALPN planes permitted on this connection.
    pub allowed_planes: Vec<Plane>,
    /// Whether this session uses Profile C anonymous routing.
    pub profile_anonymous: bool,
    /// Whether 0-RTT early data is enabled at all.
    pub allow_0rtt: bool,
    /// Maximum acceptable width of the time-confidence interval in seconds.
    pub max_time_uncertainty_secs: u64,
    /// noq-proto transport tuning.
    pub tuning: TransportTuning,
}

impl SessionConfig {
    /// Creates a default session configuration for an envelope and policy.
    ///
    /// # Returns
    ///
    /// Validated configuration, or [`TransportError::InvalidPolicy`].
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidPolicy`] when version bounds are inverted.
    pub fn new(
        envelope: Envelope,
        transcript_policy: TranscriptPolicy,
        auth_policy: AuthPolicy,
    ) -> Result<Self, TransportError> {
        if auth_policy.allowed_modes.is_empty() {
            return Err(TransportError::InvalidPolicy(
                "at least one authentication mode is required",
            ));
        }
        let mut tuning = TransportTuning::default();
        if auth_policy.constrained_profile {
            tuning.constrained = true;
        }
        if envelope == Envelope::E3 {
            tuning.high_bdp = true;
        }
        Ok(Self {
            envelope,
            transcript_policy,
            min_protocol_version: 1,
            max_protocol_version: 1,
            auth_policy,
            allowed_planes: Plane::ALL.to_vec(),
            profile_anonymous: false,
            allow_0rtt: true,
            max_time_uncertainty_secs: 60,
            tuning,
        })
    }

    /// Returns whether a plane is allowed.
    #[must_use]
    pub fn allows_plane(&self, plane: Plane) -> bool {
        self.allowed_planes.contains(&plane)
    }

    /// Validates version bounds and policy consistency.
    ///
    /// # Errors
    ///
    /// Returns [`TransportError::InvalidPolicy`] if bounds are inverted or the
    /// allowed-plane list is empty.
    pub const fn validate(&self) -> Result<(), TransportError> {
        if self.min_protocol_version == 0 || self.min_protocol_version > self.max_protocol_version {
            return Err(TransportError::InvalidPolicy(
                "invalid protocol version bounds",
            ));
        }
        if self.allowed_planes.is_empty() {
            return Err(TransportError::InvalidPolicy("no ALPN planes allowed"));
        }
        if self.auth_policy.allowed_modes.is_empty() {
            return Err(TransportError::InvalidPolicy(
                "at least one authentication mode is required",
            ));
        }
        Ok(())
    }
}
