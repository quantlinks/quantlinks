// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Resilience modes (best effort / contact aware / deep space), per-path
//! policy selection, and reporting.

use crate::arq::RetransmissionPolicy;
use crate::error::ResilienceError;
use crate::fec::{FecDecision, FecPolicy, FecPreference};
use crate::link::{LinkAdapter, LinkObservation, LinkPolicy, LinkProfile, TxPowerPolicyHook};

/// Resilience operating mode.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResilienceMode {
    /// Best-effort broadband behavior.
    BestEffort,
    /// Contact-aware weak/intermittent links.
    ContactAware,
    /// Deep-space long-latency/blackout links.
    DeepSpace,
}

/// Per-mode resilience policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResilienceModePolicy {
    /// Selected mode.
    pub mode: ResilienceMode,
    /// Preferred FEC family.
    pub fec_preference: FecPreference,
    /// Whether NACK-only ARQ is used.
    pub nack_only_arq: bool,
    /// Control-frame duplication factor.
    pub duplicate_control_frames: u8,
    /// Maximum reordering window in sequence units.
    pub max_reordering_window: u64,
    /// Keepalive interval, if allowed at all.
    pub keepalive_interval_ms: Option<u64>,
    /// RTT-bound timeout, if allowed at all.
    pub rtt_bound_timeout_ms: Option<u64>,
    /// Retransmission policy.
    pub retransmission_policy: RetransmissionPolicy,
}

impl ResilienceModePolicy {
    /// Returns the best-effort mode policy.
    #[must_use]
    pub const fn best_effort() -> Self {
        Self {
            mode: ResilienceMode::BestEffort,
            fec_preference: FecPreference::Ldpc,
            nack_only_arq: false,
            duplicate_control_frames: 1,
            max_reordering_window: 128,
            keepalive_interval_ms: Some(30_000),
            rtt_bound_timeout_ms: Some(30_000),
            retransmission_policy: RetransmissionPolicy::RetransmitFirst,
        }
    }

    /// Returns the contact-aware mode policy (no keepalive/RTT-bound timers).
    #[must_use]
    pub const fn contact_aware() -> Self {
        Self {
            mode: ResilienceMode::ContactAware,
            fec_preference: FecPreference::Ldpc,
            nack_only_arq: true,
            duplicate_control_frames: 2,
            max_reordering_window: 65_536,
            keepalive_interval_ms: None,
            rtt_bound_timeout_ms: None,
            retransmission_policy: RetransmissionPolicy::NackOnly,
        }
    }

    /// Returns the deep-space mode policy (no keepalive/RTT-bound timers).
    #[must_use]
    pub const fn deep_space() -> Self {
        Self {
            mode: ResilienceMode::DeepSpace,
            fec_preference: FecPreference::RaptorQ,
            nack_only_arq: true,
            duplicate_control_frames: 2,
            max_reordering_window: 1_048_576,
            keepalive_interval_ms: None,
            rtt_bound_timeout_ms: None,
            retransmission_policy: RetransmissionPolicy::NackOnly,
        }
    }

    /// Returns the policy for a mode.
    #[must_use]
    pub const fn for_mode(mode: ResilienceMode) -> Self {
        match mode {
            ResilienceMode::BestEffort => Self::best_effort(),
            ResilienceMode::ContactAware => Self::contact_aware(),
            ResilienceMode::DeepSpace => Self::deep_space(),
        }
    }
}

/// Path characteristics used to select a resilience mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathCharacteristics {
    /// Path RTT in milliseconds.
    pub rtt_ms: u64,
    /// Path BER estimate in ppm.
    pub ber_ppm: u32,
    /// Path SNR estimate in tenths dB.
    pub snr_db_x10: i16,
    /// Whether contacts are scheduled.
    pub scheduled_contacts: bool,
    /// Whether the link is intermittent.
    pub intermittent: bool,
}

/// Selects a resilience mode from path characteristics.
#[must_use]
pub const fn select_resilience_mode(path: &PathCharacteristics) -> ResilienceMode {
    if path.rtt_ms >= 2_000 {
        ResilienceMode::DeepSpace
    } else if path.scheduled_contacts
        || path.intermittent
        || path.ber_ppm >= 500
        || path.rtt_ms >= 500
    {
        ResilienceMode::ContactAware
    } else {
        ResilienceMode::BestEffort
    }
}

/// Resilience selection report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResilienceReport {
    /// Selected mode.
    pub mode: ResilienceMode,
    /// Selected mode policy.
    pub policy: ResilienceModePolicy,
    /// Adapted link profile.
    pub link_profile: LinkProfile,
    /// FEC decision.
    pub fec: FecDecision,
}

/// Selects resilience mode/policy and adapts the link for a path/observation.
///
/// # Errors
///
/// Returns config errors for invalid policy/observation inputs.
pub fn select_and_report(
    path: &PathCharacteristics,
    observation: &LinkObservation,
    payload_bytes: usize,
    power_hook: &mut impl TxPowerPolicyHook,
) -> Result<ResilienceReport, ResilienceError> {
    let mode = select_resilience_mode(path);
    let policy = ResilienceModePolicy::for_mode(mode);
    let adapter = LinkAdapter::new(LinkPolicy::default())?;
    let link_profile = adapter.adapt(observation, power_hook)?;
    let fec = FecPolicy::default().select(observation, payload_bytes)?;
    Ok(ResilienceReport {
        mode,
        policy,
        link_profile,
        fec,
    })
}
