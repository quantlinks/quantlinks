// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regulatory profiles derived entirely from `PolicyBundle` spectrum data.
//! No hardcoded country tables or branches exist.

use alloc::collections::BTreeSet;
use alloc::string::String;

use net_policy::PolicyBundle;

use crate::error::AirError;
use crate::types::TransmitRequest;

/// Regional regulatory profile sourced from `PolicyBundle` data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegulatoryProfile {
    /// Allowed band identifiers.
    allowed_bands: BTreeSet<String>,
    /// Maximum transmit power in dBm.
    max_tx_power_dbm: i16,
    /// Maximum duty cycle in permille (1000 = 100%).
    max_duty_cycle_permille: u16,
    /// Maximum continuous dwell time in milliseconds.
    max_dwell_time_ms: u32,
    /// Whether listen-before-talk is mandatory.
    lbt_required: bool,
    /// Maximum channel width in kHz.
    max_channel_width_khz: u32,
}

impl RegulatoryProfile {
    /// Builds a regulatory profile from a validated `PolicyBundle`.
    ///
    /// All spectrum fields must be supplied by the bundle; missing fields fail
    /// closed instead of falling back to hardcoded regional defaults.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::PolicyRejected`] when the bundle is invalid or
    /// omits required spectrum constraints.
    pub fn from_policy(bundle: &PolicyBundle) -> Result<Self, AirError> {
        bundle
            .validate()
            .map_err(|_| AirError::PolicyRejected("invalid policy bundle"))?;
        let spectrum = bundle.spectrum.as_ref().ok_or(AirError::PolicyRejected(
            "policy bundle has no spectrum section",
        ))?;
        let bands = spectrum
            .allowed_bands
            .as_ref()
            .ok_or(AirError::PolicyRejected(
                "spectrum.allowed_bands is required",
            ))?;
        if bands.is_empty() {
            return Err(AirError::PolicyRejected(
                "spectrum.allowed_bands must be non-empty",
            ));
        }
        let mut allowed_bands = BTreeSet::new();
        for band in bands {
            let _inserted = allowed_bands.insert(band.clone());
        }
        let max_tx_power_dbm = spectrum.max_tx_power_dbm.ok_or(AirError::PolicyRejected(
            "spectrum.max_tx_power_dbm is required",
        ))?;
        let max_duty_cycle_permille =
            spectrum
                .max_duty_cycle_permille
                .ok_or(AirError::PolicyRejected(
                    "spectrum.max_duty_cycle_permille is required",
                ))?;
        if max_duty_cycle_permille > 1000 {
            return Err(AirError::PolicyRejected(
                "spectrum.max_duty_cycle_permille exceeds 1000",
            ));
        }
        let max_dwell_time_ms = spectrum.max_dwell_time_ms.ok_or(AirError::PolicyRejected(
            "spectrum.max_dwell_time_ms is required",
        ))?;
        if max_dwell_time_ms == 0 {
            return Err(AirError::PolicyRejected(
                "spectrum.max_dwell_time_ms must be non-zero",
            ));
        }
        let lbt_required = spectrum.lbt_required.ok_or(AirError::PolicyRejected(
            "spectrum.lbt_required is required",
        ))?;
        let max_channel_width_khz =
            spectrum
                .max_channel_width_khz
                .ok_or(AirError::PolicyRejected(
                    "spectrum.max_channel_width_khz is required",
                ))?;
        if max_channel_width_khz == 0 {
            return Err(AirError::PolicyRejected(
                "spectrum.max_channel_width_khz must be non-zero",
            ));
        }
        Ok(Self {
            allowed_bands,
            max_tx_power_dbm,
            max_duty_cycle_permille,
            max_dwell_time_ms,
            lbt_required,
            max_channel_width_khz,
        })
    }

    /// Returns whether a band is allowed.
    #[must_use]
    pub fn allows_band(&self, band: &str) -> bool {
        self.allowed_bands.contains(band)
    }

    /// Returns the allowed bands.
    #[must_use]
    pub const fn allowed_bands(&self) -> &BTreeSet<String> {
        &self.allowed_bands
    }

    /// Returns the maximum transmit power in dBm.
    #[must_use]
    pub const fn max_tx_power_dbm(&self) -> i16 {
        self.max_tx_power_dbm
    }

    /// Returns the maximum duty cycle in permille.
    #[must_use]
    pub const fn max_duty_cycle_permille(&self) -> u16 {
        self.max_duty_cycle_permille
    }

    /// Returns the maximum dwell time in milliseconds.
    #[must_use]
    pub const fn max_dwell_time_ms(&self) -> u32 {
        self.max_dwell_time_ms
    }

    /// Returns whether listen-before-talk is required.
    #[must_use]
    pub const fn lbt_required(&self) -> bool {
        self.lbt_required
    }

    /// Returns the maximum channel width in kHz.
    #[must_use]
    pub const fn max_channel_width_khz(&self) -> u32 {
        self.max_channel_width_khz
    }

    /// Validates a transmit request against regulatory fields.
    ///
    /// # Errors
    ///
    /// Returns typed band, power, channel-width, or LBT errors.
    pub fn validate_request(&self, request: &TransmitRequest) -> Result<(), AirError> {
        if !self.allows_band(&request.band) {
            return Err(AirError::BandNotAllowed);
        }
        if request.channel_width_khz == 0 || request.channel_width_khz > self.max_channel_width_khz
        {
            return Err(AirError::ChannelWidthExceeded);
        }
        if request.tx_power_dbm > self.max_tx_power_dbm {
            return Err(AirError::TxPowerExceeded);
        }
        if self.lbt_required && !request.lbt_clear {
            return Err(AirError::LbtRequired);
        }
        Ok(())
    }
}
