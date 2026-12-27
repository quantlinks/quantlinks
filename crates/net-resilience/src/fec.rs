// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! FEC preference policy and resilience-owned FEC hook for `net-air`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    reason = "XOR parity slot indexing is bounded by validated parity byte counts"
)]

use alloc::vec;
use alloc::vec::Vec;

use net_air::AirError;
use net_air::fragment::FecHook;

use crate::error::ResilienceError;
use crate::link::LinkObservation;

/// Preferred FEC codec family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FecPreference {
    /// Low-density parity-check preference.
    Ldpc,
    /// E0 fountain-profile/erasure preference (legacy `RaptorQ` label; non-RFC-6330 ADR 0014).
    RaptorQ,
}

/// FEC selection decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FecDecision {
    /// Preferred codec family.
    pub preference: FecPreference,
    /// Parity overhead in permille of payload.
    pub parity_ratio_permille: u16,
}

/// FEC policy thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FecPolicy {
    /// BER threshold (ppm) above which RaptorQ is preferred.
    pub high_loss_ber_ppm: u32,
    /// Payload size threshold above which RaptorQ is preferred.
    pub large_payload_bytes: usize,
}

impl Default for FecPolicy {
    fn default() -> Self {
        Self {
            high_loss_ber_ppm: 500,
            large_payload_bytes: 4_096,
        }
    }
}

impl FecPolicy {
    /// Selects FEC preference and parity ratio for an observation/payload.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid BER input.
    pub const fn select(
        &self,
        observation: &LinkObservation,
        payload_bytes: usize,
    ) -> Result<FecDecision, ResilienceError> {
        if observation.ber_ppm > 1_000_000 {
            return Err(ResilienceError::InvalidConfig("BER out of bounds"));
        }
        let high_loss = observation.ber_ppm >= self.high_loss_ber_ppm
            || payload_bytes >= self.large_payload_bytes;
        let preference = if high_loss {
            FecPreference::RaptorQ
        } else {
            FecPreference::Ldpc
        };
        let parity_ratio_permille = if observation.ber_ppm >= 10_000 {
            500
        } else if observation.ber_ppm >= 1_000 {
            300
        } else if observation.ber_ppm >= 100 {
            200
        } else {
            100
        };
        Ok(FecDecision {
            preference,
            parity_ratio_permille,
        })
    }
}

/// Resilience-owned FEC hook implementing `net-air`'s `FecHook`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResilienceFecHook {
    /// Preferred codec family metadata.
    preference: FecPreference,
    /// Number of XOR parity bytes appended to each fragment.
    parity_bytes: usize,
}

impl ResilienceFecHook {
    /// Creates a resilience FEC hook.
    ///
    /// # Errors
    ///
    /// Returns config error if parity bytes are outside 1..=32.
    pub const fn new(
        preference: FecPreference,
        parity_bytes: usize,
    ) -> Result<Self, ResilienceError> {
        if parity_bytes == 0 || parity_bytes > 32 {
            return Err(ResilienceError::InvalidConfig(
                "FEC parity bytes must be in 1..=32",
            ));
        }
        Ok(Self {
            preference,
            parity_bytes,
        })
    }

    /// Returns the preference metadata.
    #[must_use]
    pub const fn preference(&self) -> FecPreference {
        self.preference
    }

    /// Returns parity byte count.
    #[must_use]
    pub const fn parity_bytes(&self) -> usize {
        self.parity_bytes
    }
}

/// Computes XOR parity bytes for a fragment payload.
fn xor_parity(payload: &[u8], parity_bytes: usize) -> Vec<u8> {
    let mut parity = vec![0_u8; parity_bytes];
    for (index, byte) in payload.iter().enumerate() {
        let slot = index % parity_bytes;
        if let Some(value) = parity.get_mut(slot) {
            *value ^= *byte;
        }
    }
    parity
}

impl FecHook for ResilienceFecHook {
    fn encode(&mut self, _fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        let parity = xor_parity(payload, self.parity_bytes);
        let mut out = Vec::with_capacity(payload.len().saturating_add(self.parity_bytes));
        out.extend_from_slice(payload);
        out.extend_from_slice(&parity);
        Ok(out)
    }

    fn decode(&mut self, _fragment_index: u32, payload: &[u8]) -> Result<Vec<u8>, AirError> {
        if payload.len() <= self.parity_bytes {
            return Err(AirError::InvalidEncoding(
                "FEC-encoded fragment missing parity",
            ));
        }
        let split = payload.len().saturating_sub(self.parity_bytes);
        let data = payload
            .get(..split)
            .ok_or(AirError::InvalidEncoding("FEC fragment payload missing"))?;
        let received = payload
            .get(split..)
            .ok_or(AirError::InvalidEncoding("FEC fragment parity missing"))?;
        if xor_parity(data, self.parity_bytes) != received {
            return Err(AirError::InvalidEncoding("FEC parity mismatch"));
        }
        Ok(data.to_vec())
    }
}
