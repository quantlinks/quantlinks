// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Envelope guards for live vs async media and async parcel budgeting.

use alloc::vec::Vec;

use net_constrained::{E0_MAX_PAYLOAD, E0_PARCEL_OVERHEAD};
use net_envelope::{Envelope, HardCutoff, enforce_cutoff};

use crate::codec::MediaClass;
use crate::error::MediaError;

/// Async media parcel budget limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaBudget {
    /// Maximum number of parcels for one async note.
    pub max_parcels: usize,
    /// Maximum total wire bytes (payload + parcel overhead).
    pub max_total_bytes: u64,
}

impl Default for MediaBudget {
    fn default() -> Self {
        Self {
            max_parcels: 4_096,
            max_total_bytes: 2 * 1024 * 1024,
        }
    }
}

impl MediaBudget {
    /// Creates a validated media budget.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero limits.
    pub const fn new(max_parcels: usize, max_total_bytes: u64) -> Result<Self, MediaError> {
        if max_parcels == 0 || max_total_bytes == 0 {
            return Err(MediaError::InvalidConfig(
                "media budget limits must be non-zero",
            ));
        }
        Ok(Self {
            max_parcels,
            max_total_bytes,
        })
    }
}

/// Async media parcel plan with per-message byte budget accounting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AsyncParcelPlan {
    /// Envelope used for the parcel plan.
    pub envelope: Envelope,
    /// Payload bytes per parcel limit.
    pub max_payload_per_parcel: usize,
    /// Number of parcels required.
    pub parcel_count: usize,
    /// Total payload bytes.
    pub payload_bytes: u64,
    /// Total parcel overhead bytes.
    pub overhead_bytes: u64,
    /// Total wire bytes (payload + overhead).
    pub total_wire_bytes: u64,
    /// Parcel chunks (each `<= max_payload_per_parcel`).
    pub chunks: Vec<Vec<u8>>,
}

/// Rejects live media at E0; accepts async notes at any envelope.
///
/// # Errors
///
/// Returns [`MediaError::LiveMediaAtE0`] for live media at E0 or
/// [`MediaError::PolicyRejected`] for other envelope cutoffs.
pub fn ensure_media_envelope(envelope: Envelope, class: MediaClass) -> Result<(), MediaError> {
    if !class.is_live() {
        return Ok(());
    }
    if envelope == Envelope::E0 {
        return Err(MediaError::LiveMediaAtE0);
    }
    enforce_cutoff(envelope, HardCutoff::InteractiveMedia)
        .map_err(|_| MediaError::PolicyRejected("live media requires E1 or above"))
}

/// Plans async note parcel chunks and wire-byte budget for an envelope.
///
/// # Errors
///
/// Returns envelope/config/budget errors if live or oversized.
pub fn plan_async_parcels(
    encoded_bundle: &[u8],
    envelope: Envelope,
    budget: MediaBudget,
) -> Result<AsyncParcelPlan, MediaError> {
    ensure_media_envelope(envelope, MediaClass::AsyncNote)?;
    if encoded_bundle.is_empty() {
        return Err(MediaError::InvalidConfig(
            "async media bundle must be non-empty",
        ));
    }
    let mtu = usize::try_from(envelope.spec().max_mtu_bytes)
        .map_err(|_| MediaError::InvalidConfig("MTU overflow"))?;
    let max_payload_per_parcel = if envelope == Envelope::E0 {
        E0_MAX_PAYLOAD
    } else {
        mtu.saturating_sub(E0_PARCEL_OVERHEAD)
    };
    if max_payload_per_parcel == 0 {
        return Err(MediaError::InvalidConfig(
            "parcel payload limit must be non-zero",
        ));
    }
    let parcel_count = encoded_bundle.len().div_ceil(max_payload_per_parcel);
    if parcel_count > budget.max_parcels {
        return Err(MediaError::FrameTooLarge);
    }
    let payload_bytes =
        u64::try_from(encoded_bundle.len()).map_err(|_| MediaError::FrameTooLarge)?;
    let parcel_count_u64 = u64::try_from(parcel_count).map_err(|_| MediaError::FrameTooLarge)?;
    let overhead_bytes = parcel_count_u64
        .checked_mul(u64::try_from(E0_PARCEL_OVERHEAD).unwrap_or(24))
        .ok_or(MediaError::FrameTooLarge)?;
    let total_wire_bytes = payload_bytes
        .checked_add(overhead_bytes)
        .ok_or(MediaError::FrameTooLarge)?;
    if total_wire_bytes > budget.max_total_bytes {
        return Err(MediaError::FrameTooLarge);
    }
    let mut chunks = Vec::with_capacity(parcel_count);
    for index in 0..parcel_count {
        let start = index.saturating_mul(max_payload_per_parcel);
        let end = start
            .saturating_add(max_payload_per_parcel)
            .min(encoded_bundle.len());
        let chunk = encoded_bundle
            .get(start..end)
            .ok_or(MediaError::InvalidConfig("parcel chunk range invalid"))?;
        chunks.push(chunk.to_vec());
    }
    Ok(AsyncParcelPlan {
        envelope,
        max_payload_per_parcel,
        parcel_count,
        payload_bytes,
        overhead_bytes,
        total_wire_bytes,
        chunks,
    })
}
