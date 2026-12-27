// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Operating envelope definitions, per-path selection, and hard cutoffs.

use core::fmt;

use serde::{Deserialize, Serialize};

use crate::error::EnvelopeError;

/// Operating envelope E0–E3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Envelope {
    /// E0 constrained: 5 bps – 10 kbps, parcel store-and-forward.
    E0,
    /// E1 narrowband: 10 kbps – 1 Mbps, parcel + stream.
    E1,
    /// E2 broadband: 1 – 100 Mbps, QUIC.
    E2,
    /// E3 fiber: 100 Mbps – 10 Gbps, QUIC Multipath.
    E3,
}

impl Envelope {
    /// Returns the envelope name (`e0`..`e3`).
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::E0 => "e0",
            Self::E1 => "e1",
            Self::E2 => "e2",
            Self::E3 => "e3",
        }
    }

    /// Returns the static specification table entry for this envelope.
    #[must_use]
    pub const fn spec(self) -> EnvelopeSpec {
        match self {
            Self::E0 => EnvelopeSpec {
                envelope: Self::E0,
                label: "E0 Constrained",
                min_bps: 5,
                max_bps: 10_000,
                min_mtu_bytes: 64,
                max_mtu_bytes: 255,
                min_rtt_ms: 2_000,
                max_rtt_ms: 600_000,
                transport: "parcel (store-and-forward)",
                key_establishment: "PSK + off-air PQ bootstrap; symmetric ratchet on air",
                discovery: "DODAG + on-demand path request",
            },
            Self::E1 => EnvelopeSpec {
                envelope: Self::E1,
                label: "E1 Narrowband",
                min_bps: 10_000,
                max_bps: 1_000_000,
                min_mtu_bytes: 255,
                max_mtu_bytes: 1_200,
                min_rtt_ms: 200,
                max_rtt_ms: 5_000,
                transport: "parcel + stream",
                key_establishment: "session ML-KEM-1024",
                discovery: "DODAG / announce",
            },
            Self::E2 => EnvelopeSpec {
                envelope: Self::E2,
                label: "E2 Broadband",
                min_bps: 1_000_000,
                max_bps: 100_000_000,
                min_mtu_bytes: 1_200,
                max_mtu_bytes: 1_200,
                min_rtt_ms: 20,
                max_rtt_ms: 2_000,
                transport: "QUIC",
                key_establishment: "hybrid PQ",
                discovery: "announce + DHT",
            },
            Self::E3 => EnvelopeSpec {
                envelope: Self::E3,
                label: "E3 Fiber",
                min_bps: 100_000_000,
                max_bps: 10_000_000_000,
                min_mtu_bytes: 1_200,
                max_mtu_bytes: 65_536,
                min_rtt_ms: 0,
                max_rtt_ms: 19,
                transport: "QUIC Multipath",
                key_establishment: "hybrid PQ",
                discovery: "DHT + multipath",
            },
        }
    }
}

impl fmt::Display for Envelope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Static envelope characteristics.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnvelopeSpec {
    /// Envelope identifier.
    pub envelope: Envelope,
    /// Human-readable label.
    pub label: &'static str,
    /// Minimum link rate in bits per second.
    pub min_bps: u64,
    /// Maximum link rate in bits per second.
    pub max_bps: u64,
    /// Minimum MTU in bytes.
    pub min_mtu_bytes: u32,
    /// Maximum MTU in bytes.
    pub max_mtu_bytes: u32,
    /// Minimum representative RTT in milliseconds.
    pub min_rtt_ms: u64,
    /// Maximum representative RTT in milliseconds.
    pub max_rtt_ms: u64,
    /// Transport description.
    pub transport: &'static str,
    /// Key establishment description.
    pub key_establishment: &'static str,
    /// Discovery mechanism description.
    pub discovery: &'static str,
}

/// Measured characteristics of one network path.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathProfile {
    /// Measured or configured link rate in bits per second.
    pub link_rate_bps: u64,
    /// Measured or configured RTT in milliseconds.
    pub rtt_ms: u64,
    /// Path MTU in bytes.
    pub mtu_bytes: u32,
}

impl PathProfile {
    /// Creates a path profile.
    ///
    /// # Errors
    ///
    /// Returns [`EnvelopeError::InvalidPath`] when the rate or MTU is zero.
    pub const fn new(
        link_rate_bps: u64,
        rtt_ms: u64,
        mtu_bytes: u32,
    ) -> Result<Self, EnvelopeError> {
        if link_rate_bps == 0 {
            return Err(EnvelopeError::InvalidPath("link rate must be non-zero"));
        }
        if mtu_bytes == 0 {
            return Err(EnvelopeError::InvalidPath("MTU must be non-zero"));
        }
        Ok(Self {
            link_rate_bps,
            rtt_ms,
            mtu_bytes,
        })
    }
}

/// Hard cutoffs that must be rejected rather than degraded.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardCutoff {
    /// QUIC requires >= 10 kbps and <= 5 s RTT.
    QuicTransport,
    /// No DHT below E2.
    DhtDiscovery,
    /// No per-message capability chain below E2.
    PerMessageCapabilityChain,
    /// No interactive media below E1.
    InteractiveMedia,
    /// No plugin runtime at E0.
    PluginRuntime,
    /// No TUN/VPN workload at E0.
    TunWorkload,
    /// No full-duplex media in deep-space mode.
    DeepSpaceFullDuplexMedia,
}

/// Selects the operating envelope for a path profile.
///
/// Links below 10 kbps are E0 only. Links at or above 10 kbps that exceed the
/// 5-second QUIC RTT cutoff are rejected rather than silently degraded.
///
/// # Errors
///
/// Returns [`EnvelopeError::HardCutoff`] for RTT beyond the QUIC cutoff or
/// [`EnvelopeError::InvalidPath`] for zero rate/MTU.
pub const fn select_path_envelope(path: &PathProfile) -> Result<Envelope, EnvelopeError> {
    if path.link_rate_bps == 0 {
        return Err(EnvelopeError::InvalidPath("link rate must be non-zero"));
    }
    if path.link_rate_bps < 10_000 {
        return Ok(Envelope::E0);
    }
    if path.rtt_ms > 5_000 {
        return Err(EnvelopeError::HardCutoff(
            "QUIC requires RTT <= 5 s; use a constrained/DTN path profile",
        ));
    }
    if path.link_rate_bps < 1_000_000 {
        Ok(Envelope::E1)
    } else if path.link_rate_bps < 100_000_000 {
        Ok(Envelope::E2)
    } else {
        Ok(Envelope::E3)
    }
}

/// Enforces a hard cutoff on an envelope.
///
/// # Errors
///
/// Returns [`EnvelopeError::HardCutoff`] when the envelope cannot honour the
/// operation and must reject it rather than degrade.
pub const fn enforce_cutoff(envelope: Envelope, cutoff: HardCutoff) -> Result<(), EnvelopeError> {
    match cutoff {
        HardCutoff::QuicTransport => match envelope {
            Envelope::E0 => Err(EnvelopeError::HardCutoff(
                "QUIC requires >= 10 kbps and <= 5 s RTT; E0 is parcel only",
            )),
            _ => Ok(()),
        },
        HardCutoff::DhtDiscovery => match envelope {
            Envelope::E0 | Envelope::E1 => Err(EnvelopeError::HardCutoff(
                "DHT discovery is not permitted below E2",
            )),
            _ => Ok(()),
        },
        HardCutoff::PerMessageCapabilityChain => match envelope {
            Envelope::E0 | Envelope::E1 => Err(EnvelopeError::HardCutoff(
                "per-message capability chains are not permitted below E2",
            )),
            _ => Ok(()),
        },
        HardCutoff::InteractiveMedia => match envelope {
            Envelope::E0 => Err(EnvelopeError::HardCutoff(
                "interactive media is not permitted at E0",
            )),
            _ => Ok(()),
        },
        HardCutoff::PluginRuntime | HardCutoff::TunWorkload => match envelope {
            Envelope::E0 => Err(EnvelopeError::HardCutoff("workload requires E1 or above")),
            _ => Ok(()),
        },
        HardCutoff::DeepSpaceFullDuplexMedia => match envelope {
            Envelope::E0 => Err(EnvelopeError::HardCutoff(
                "full-duplex media is not offered in deep-space mode",
            )),
            _ => Ok(()),
        },
    }
}

/// Enforces hard cutoffs against a path profile, including QUIC rate/RTT rules.
///
/// # Errors
///
/// Returns [`EnvelopeError::HardCutoff`] if the cutoff cannot be honoured.
pub const fn enforce_path_cutoff(
    path: &PathProfile,
    cutoff: HardCutoff,
) -> Result<(), EnvelopeError> {
    let envelope = if path.link_rate_bps < 10_000 {
        Envelope::E0
    } else if path.rtt_ms > 5_000 {
        return Err(EnvelopeError::HardCutoff("QUIC requires RTT <= 5 s"));
    } else if path.link_rate_bps < 1_000_000 {
        Envelope::E1
    } else if path.link_rate_bps < 100_000_000 {
        Envelope::E2
    } else {
        Envelope::E3
    };
    enforce_cutoff(envelope, cutoff)
}
