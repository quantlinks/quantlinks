// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Link adaptation: SNR/BER inputs, spreading factor, bandwidth, coding rate,
//! frame size, and TX power policy hooks.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "link adaptation thresholds are integer tenths-of-dB and bounded modulation parameters"
)]

use crate::error::ResilienceError;

/// LoRa-style coding rate.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodingRate {
    /// 4/5.
    FourFifths,
    /// 4/6.
    FourSixths,
    /// 4/7.
    FourSevenths,
    /// 4/8.
    FourEighths,
}

impl CodingRate {
    /// Returns the denominator (5..=8).
    #[must_use]
    pub const fn denominator(self) -> u8 {
        match self {
            Self::FourFifths => 5,
            Self::FourSixths => 6,
            Self::FourSevenths => 7,
            Self::FourEighths => 8,
        }
    }
}

/// Link quality observation inputs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkObservation {
    /// SNR in tenths of a dB (for example 75 = 7.5 dB).
    pub snr_db_x10: i16,
    /// Bit error rate estimate in parts per million.
    pub ber_ppm: u32,
}

impl LinkObservation {
    /// Creates a validated observation.
    ///
    /// # Errors
    ///
    /// Returns config errors for SNR outside -400..=600 tenths dB or BER > 1e6 ppm.
    pub const fn new(snr_db_x10: i16, ber_ppm: u32) -> Result<Self, ResilienceError> {
        if snr_db_x10 < -400 || snr_db_x10 > 600 || ber_ppm > 1_000_000 {
            return Err(ResilienceError::InvalidConfig(
                "SNR/BER observation out of bounds",
            ));
        }
        Ok(Self {
            snr_db_x10,
            ber_ppm,
        })
    }
}

/// Adapted link profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkProfile {
    /// Spreading factor (5..=12).
    pub spreading_factor: u8,
    /// Bandwidth in kHz.
    pub bandwidth_khz: u16,
    /// Coding rate.
    pub coding_rate: CodingRate,
    /// Frame size in bytes.
    pub frame_size_bytes: u16,
    /// TX power in dBm after policy hook.
    pub tx_power_dbm: i16,
}

/// Link adaptation policy bounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkPolicy {
    /// Minimum allowed spreading factor.
    pub min_spreading_factor: u8,
    /// Maximum allowed spreading factor.
    pub max_spreading_factor: u8,
    /// Maximum allowed bandwidth in kHz.
    pub max_bandwidth_khz: u16,
    /// Maximum allowed frame size in bytes.
    pub max_frame_size_bytes: u16,
    /// Maximum allowed TX power in dBm.
    pub max_tx_power_dbm: i16,
    /// Minimum allowed TX power in dBm.
    pub min_tx_power_dbm: i16,
}

impl Default for LinkPolicy {
    fn default() -> Self {
        Self {
            min_spreading_factor: 7,
            max_spreading_factor: 12,
            max_bandwidth_khz: 250,
            max_frame_size_bytes: 255,
            max_tx_power_dbm: 22,
            min_tx_power_dbm: 2,
        }
    }
}

impl LinkPolicy {
    /// Validates policy bounds.
    ///
    /// # Errors
    ///
    /// Returns config errors for inverted/invalid bounds.
    pub const fn validate(&self) -> Result<(), ResilienceError> {
        if self.min_spreading_factor < 5
            || self.max_spreading_factor > 12
            || self.min_spreading_factor > self.max_spreading_factor
            || self.max_bandwidth_khz == 0
            || self.max_frame_size_bytes == 0
            || self.min_tx_power_dbm > self.max_tx_power_dbm
        {
            return Err(ResilienceError::InvalidConfig("link policy bounds invalid"));
        }
        Ok(())
    }
}

/// TX power policy hook.
pub trait TxPowerPolicyHook {
    /// Adjusts a requested TX power for an observation.
    fn adjust_power(&mut self, requested_dbm: i16, observation: &LinkObservation) -> i16;
}

/// Default hook that preserves the requested power.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopTxPowerHook;

impl TxPowerPolicyHook for NoopTxPowerHook {
    fn adjust_power(&mut self, requested_dbm: i16, _observation: &LinkObservation) -> i16 {
        requested_dbm
    }
}

/// Deterministic SNR/BER link adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkAdapter {
    /// Policy bounds.
    policy: LinkPolicy,
}

impl LinkAdapter {
    /// Creates a link adapter.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid policy bounds.
    pub const fn new(policy: LinkPolicy) -> Result<Self, ResilienceError> {
        match policy.validate() {
            Ok(()) => Ok(Self { policy }),
            Err(error) => Err(error),
        }
    }

    /// Returns the policy.
    #[must_use]
    pub const fn policy(&self) -> LinkPolicy {
        self.policy
    }

    /// Adapts spreading factor, bandwidth, coding rate, frame size, and power.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid observations.
    pub fn adapt(
        &self,
        observation: &LinkObservation,
        power_hook: &mut impl TxPowerPolicyHook,
    ) -> Result<LinkProfile, ResilienceError> {
        if !(-400..=600).contains(&observation.snr_db_x10) || observation.ber_ppm > 1_000_000 {
            return Err(ResilienceError::InvalidConfig(
                "SNR/BER observation out of bounds",
            ));
        }
        let (sf, bandwidth, coding, frame, base_power) =
            if observation.ber_ppm <= 100 && observation.snr_db_x10 >= 100 {
                (7_u8, 250_u16, CodingRate::FourFifths, 255_u16, 14_i16)
            } else if observation.ber_ppm <= 1_000 && observation.snr_db_x10 >= 50 {
                (9, 125, CodingRate::FourSixths, 192, 17)
            } else if observation.ber_ppm <= 10_000 && observation.snr_db_x10 >= 0 {
                (10, 125, CodingRate::FourSevenths, 128, 20)
            } else {
                (12, 62, CodingRate::FourEighths, 64, 22)
            };
        let spreading_factor = sf.clamp(
            self.policy.min_spreading_factor,
            self.policy.max_spreading_factor,
        );
        let bandwidth_khz = bandwidth.min(self.policy.max_bandwidth_khz);
        let frame_size_bytes = frame.min(self.policy.max_frame_size_bytes);
        let requested = base_power.min(self.policy.max_tx_power_dbm);
        let adjusted = power_hook
            .adjust_power(requested, observation)
            .clamp(self.policy.min_tx_power_dbm, self.policy.max_tx_power_dbm);
        Ok(LinkProfile {
            spreading_factor,
            bandwidth_khz,
            coding_rate: coding,
            frame_size_bytes,
            tx_power_dbm: adjusted,
        })
    }
}
