// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Virtual-time DTN simulator with contact schedules, blackout, BER, clock skew,
//! custody/lease checks, and delivery/non-expiry assertions.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    reason = "virtual-time contact simulation is bounded by validated TAI windows and bundle limits"
)]

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use net_auth::Lease;

use crate::bundle::{Bundle, BundleId, PartitionAuthority};
use crate::contact::ContactPlan;
use crate::error::DtnError;
use crate::time::TaiTime;

/// DTN simulation configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SimulationConfig {
    /// Simulation start TAI.
    pub start_tai: TaiTime,
    /// Simulation end TAI.
    pub end_tai: TaiTime,
    /// Blackout start TAI.
    pub blackout_start: TaiTime,
    /// Blackout end TAI.
    pub blackout_end: TaiTime,
    /// Bit error rate in parts per million (1000 = 1e-3).
    pub ber_ppm: u32,
    /// Clock-skew tolerance supplied to lease checks in seconds.
    pub clock_skew_secs: u64,
    /// Deterministic channel RNG seed.
    pub rng_seed: u64,
}

impl SimulationConfig {
    /// Creates a validated simulation configuration.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid windows or BER bounds.
    pub const fn new(
        start_tai: TaiTime,
        end_tai: TaiTime,
        blackout_start: TaiTime,
        blackout_end: TaiTime,
        ber_ppm: u32,
        clock_skew_secs: u64,
        rng_seed: u64,
    ) -> Result<Self, DtnError> {
        if start_tai.secs() >= end_tai.secs() {
            return Err(DtnError::InvalidConfig("simulation start must precede end"));
        }
        if blackout_start.secs() >= blackout_end.secs()
            || blackout_start.secs() < start_tai.secs()
            || blackout_end.secs() > end_tai.secs()
        {
            return Err(DtnError::InvalidConfig(
                "blackout window must be inside simulation window",
            ));
        }
        if ber_ppm > 1_000_000 {
            return Err(DtnError::InvalidConfig("BER must be <= 1e6 ppm"));
        }
        Ok(Self {
            start_tai,
            end_tai,
            blackout_start,
            blackout_end,
            ber_ppm,
            clock_skew_secs,
            rng_seed,
        })
    }
}

/// Delivery status for one simulated bundle.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryStatus {
    /// Delivered through a contact.
    Delivered,
    /// Expired before delivery.
    Expired,
    /// No feasible contact/route.
    NoRoute,
    /// Lease/authority check rejected delivery.
    LeaseRejected,
}

/// Delivery result for one bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleDelivery {
    /// Bundle id.
    pub bundle_id: BundleId,
    /// Delivery status.
    pub status: DeliveryStatus,
    /// Delivery TAI time, if delivered.
    pub delivered_at: Option<TaiTime>,
    /// Contact attempts made.
    pub attempts: u32,
}

/// DTN simulation report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationReport {
    /// Per-bundle delivery results.
    pub deliveries: Vec<BundleDelivery>,
    /// Contacts successfully used.
    pub contacts_used: usize,
    /// Contacts skipped due to blackout overlap.
    pub contacts_skipped_blackout: usize,
    /// Frames corrupted by BER/reliability.
    pub frames_corrupted: u32,
    /// Lease/authority checks performed.
    pub authority_checks: u32,
    /// Virtual elapsed TAI time (latest delivery or simulation start).
    pub elapsed_tai: TaiTime,
    /// Blackout window start.
    pub blackout_start: TaiTime,
    /// Blackout window end.
    pub blackout_end: TaiTime,
    /// Clock-skew tolerance used for lease checks.
    pub clock_skew_secs: u64,
}

/// Simulates bundles over a signed contact plan with blackout, BER, clock skew,
/// custody/lease checks, and non-expiry semantics.
///
/// # Errors
///
/// Returns plan/bundle/config errors.
pub fn simulate_contact_plan(
    plan: &ContactPlan,
    bundles: &[Bundle],
    config: &SimulationConfig,
    authority: &mut PartitionAuthority,
    leases: &BTreeMap<BundleId, Lease>,
) -> Result<SimulationReport, DtnError> {
    plan.verify()?;
    let mut sorted_contacts = plan.contacts().iter().enumerate().collect::<Vec<_>>();
    sorted_contacts.sort_by_key(|(_, contact)| (contact.start.secs(), contact.cost));
    let mut rng_state = config.rng_seed.max(1);
    let mut deliveries = Vec::with_capacity(bundles.len());
    let mut contacts_used = 0_usize;
    let mut contacts_skipped_blackout = 0_usize;
    let mut frames_corrupted = 0_u32;
    let mut authority_checks = 0_u32;
    let mut elapsed = config.start_tai;

    for bundle in bundles {
        bundle.validate()?;
        let mut current = config.start_tai.secs().max(bundle.creation.secs());
        let mut attempts = 0_u32;
        let mut delivered_at = None;
        let mut lease_failed = false;
        let payload_bits = u64::try_from(bundle.payload.len())
            .map_err(|_| DtnError::BundleInvalid("payload length overflow"))?
            .saturating_mul(8);
        if bundle.is_expired_at(TaiTime::new(current)) {
            deliveries.push(BundleDelivery {
                bundle_id: bundle.id,
                status: DeliveryStatus::Expired,
                delivered_at: None,
                attempts: 0,
            });
            continue;
        }
        for (_contact_index, contact) in &sorted_contacts {
            if contact.peer == bundle.source {
                continue;
            }
            let Some((guarded_start, guarded_end)) = contact.guarded_window() else {
                continue;
            };
            let start = current.max(guarded_start);
            if start >= guarded_end {
                continue;
            }
            // Contacts overlapping the blackout are skipped entirely.
            if start < config.blackout_end.secs() && guarded_end > config.blackout_start.secs() {
                contacts_skipped_blackout = contacts_skipped_blackout.saturating_add(1);
                continue;
            }
            let tx_secs = payload_bits.div_ceil(contact.rate_up_bps);
            let finish = start.saturating_add(tx_secs);
            if finish > guarded_end {
                continue;
            }
            let delay_secs = contact.delay_ms.div_ceil(1_000);
            let arrival = finish.saturating_add(delay_secs);
            if arrival > bundle.expiry.secs() {
                continue;
            }
            if let Some(lease) = leases.get(&bundle.id) {
                authority_checks = authority_checks.saturating_add(1);
                if authority
                    .check_lease(lease, TaiTime::new(arrival), config.clock_skew_secs)
                    .is_err()
                {
                    lease_failed = true;
                    continue;
                }
            }
            attempts = attempts.saturating_add(1);
            if frame_corrupted(
                &mut rng_state,
                bundle.payload.len(),
                config.ber_ppm,
                contact.reliability_permille,
            ) {
                frames_corrupted = frames_corrupted.saturating_add(1);
                current = finish;
                continue;
            }
            delivered_at = Some(TaiTime::new(arrival));
            contacts_used = contacts_used.saturating_add(1);
            if arrival > elapsed.secs() {
                elapsed = TaiTime::new(arrival);
            }
            break;
        }
        let status = if delivered_at.is_some() {
            DeliveryStatus::Delivered
        } else if lease_failed {
            DeliveryStatus::LeaseRejected
        } else if bundle.is_expired_at(config.end_tai) {
            DeliveryStatus::Expired
        } else {
            DeliveryStatus::NoRoute
        };
        deliveries.push(BundleDelivery {
            bundle_id: bundle.id,
            status,
            delivered_at,
            attempts,
        });
    }
    Ok(SimulationReport {
        deliveries,
        contacts_used,
        contacts_skipped_blackout,
        frames_corrupted,
        authority_checks,
        elapsed_tai: elapsed,
        blackout_start: config.blackout_start,
        blackout_end: config.blackout_end,
        clock_skew_secs: config.clock_skew_secs,
    })
}

/// Deterministic per-bit BER/reliability corruption model.
fn frame_corrupted(
    rng_state: &mut u64,
    bytes: usize,
    ber_ppm: u32,
    reliability_permille: u16,
) -> bool {
    if reliability_permille < 1000 {
        let sample = next_random(rng_state) % 1_000;
        if sample >= u64::from(reliability_permille) {
            return true;
        }
    }
    if ber_ppm == 0 {
        return false;
    }
    let bits = bytes.saturating_mul(8);
    for _ in 0..bits {
        if next_random(rng_state) % 1_000_000 < u64::from(ber_ppm) {
            return true;
        }
    }
    false
}

/// Advances the deterministic xorshift channel RNG.
const fn next_random(state: &mut u64) -> u64 {
    let mut value = *state;
    value ^= value.wrapping_shl(13);
    value ^= value.wrapping_shr(7);
    value ^= value.wrapping_shl(17);
    *state = value;
    value
}
