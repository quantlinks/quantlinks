// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Virtual-time airtime simulator, per-message byte-budget regression gate,
//! 5 bps feasibility assertions, and constrained-plane duty-cycle adapter.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "virtual-time airtime simulation is bounded by validated budgets and fixed feasibility scenarios"
)]

use alloc::string::String;
use alloc::vec;

use net_constrained::{
    DagNodeId, DutyCycleHook, E0_MAX_MTU, E0_PARCEL_OVERHEAD, FOUNTAIN_SYMBOL_ID_LEN,
    SCHC_HEADER_LEN,
};
use net_policy::PolicyBundle;
use serde::{Deserialize, Serialize};

use crate::error::AirError;
use crate::fragment::{FRAGMENT_HEADER_LEN, PassthroughFec, fragment_payload};
use crate::ledger::{
    AirtimeLedger, AirtimeModel, DEFAULT_DUTY_WINDOW_MS, EnergyModel, LedgerConfig,
};
use crate::regulatory::RegulatoryProfile;
use crate::types::{AirNodeId, InterfaceId, LedgerKey, TransmitRequest};

/// Minimum link rate feasibility target in bits per second.
pub const MIN_LINK_RATE_BPS: u64 = 5;
/// 100 KiB reference object size for 5 bps feasibility reporting.
pub const FEASIBILITY_OBJECT_BYTES: u64 = 100 * 1024;
/// Minimum expected 100 KiB time at 5 bps (45 hours in milliseconds).
pub const MIN_FIVE_BPS_100KIB_MS: u64 = 45 * 3_600 * 1_000;

/// Per-message airtime byte-budget regression baseline.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirBudgetBaseline {
    /// Maximum E0 frame bytes (MTU).
    pub max_e0_frame_bytes: u64,
    /// Maximum per-message fragmented byte budget.
    pub max_e0_message_budget_bytes: u64,
    /// Maximum E0 per-message overhead bytes.
    pub max_e0_overhead_bytes: u64,
    /// Maximum SCHC header bytes.
    pub max_e0_schc_header_bytes: u64,
    /// Maximum E0 fountain-profile symbol id bytes (ADR 0014).
    pub max_e0_raptorq_symbol_id_bytes: u64,
    /// Minimum supported link rate in bits per second.
    pub min_link_rate_bps: u64,
    /// Link rate used for the virtual-time duty-cycle simulation.
    pub simulation_link_rate_bps: u64,
    /// Maximum allowed duty cycle in permille.
    pub max_duty_cycle_permille: u16,
}

impl AirBudgetBaseline {
    /// Parses a baseline JSON document.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for malformed JSON.
    pub fn from_json(json: &str) -> Result<Self, AirError> {
        serde_json::from_str(json)
            .map_err(|_| AirError::InvalidConfig("invalid air budget baseline JSON"))
    }

    /// Verifies compiled E0 constants against the regression baseline.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::SimulatorAssertion`] when any compiled budget
    /// exceeds the baseline.
    pub fn check_compiled(&self) -> Result<(), AirError> {
        let compiled = [
            (
                "frame_bytes",
                u64::try_from(E0_MAX_MTU).unwrap_or(u64::MAX),
                self.max_e0_frame_bytes,
            ),
            (
                "overhead_bytes",
                u64::try_from(E0_PARCEL_OVERHEAD).unwrap_or(u64::MAX),
                self.max_e0_overhead_bytes,
            ),
            (
                "schc_header_bytes",
                u64::try_from(SCHC_HEADER_LEN).unwrap_or(u64::MAX),
                self.max_e0_schc_header_bytes,
            ),
            (
                "raptorq_symbol_id_bytes",
                u64::try_from(FOUNTAIN_SYMBOL_ID_LEN).unwrap_or(u64::MAX),
                self.max_e0_raptorq_symbol_id_bytes,
            ),
            ("link_rate_bps", MIN_LINK_RATE_BPS, self.min_link_rate_bps),
        ];
        for (name, current, baseline) in compiled {
            if current > baseline {
                return Err(AirError::SimulatorAssertion(match name {
                    "frame_bytes" => "compiled frame budget exceeds baseline",
                    "overhead_bytes" => "compiled overhead exceeds baseline",
                    "schc_header_bytes" => "compiled SCHC header exceeds baseline",
                    "raptorq_symbol_id_bytes" => "compiled RaptorQ symbol id exceeds baseline",
                    _ => "compiled link rate exceeds baseline",
                }));
            }
        }
        Ok(())
    }
}

/// Virtual-time airtime simulation report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirSimulationReport {
    /// Number of fragment transmissions recorded.
    pub transmissions: usize,
    /// Total transmitted bytes across fragments.
    pub transmitted_bytes: u64,
    /// Total transmitted airtime in milliseconds.
    pub airtime_ms: u64,
    /// Maximum observed duty cycle in permille.
    pub max_duty_cycle_permille_observed: u16,
    /// Regulatory duty-cycle limit in permille.
    pub duty_cycle_limit_permille: u16,
    /// Whether duty-cycle compliance held for every transmission.
    pub duty_cycle_compliant: bool,
    /// Whether per-message/frame byte budgets held.
    pub byte_budget_compliant: bool,
    /// 5 bps feasibility time for a 100 KiB object in milliseconds.
    pub five_bps_feasibility_ms_100kib: u64,
}

/// Simulates a 5 bps fragmented transmission under a policy-derived regulatory
/// profile and asserts duty-cycle, byte-budget, and feasibility gates.
///
/// # Errors
///
/// Returns a typed refusal or [`AirError::SimulatorAssertion`] if any gate fails.
pub fn simulate_airtime_gate(
    bundle: &PolicyBundle,
    baseline: &AirBudgetBaseline,
) -> Result<AirSimulationReport, AirError> {
    baseline.check_compiled()?;
    let profile = RegulatoryProfile::from_policy(bundle)?;
    if profile.max_duty_cycle_permille() > baseline.max_duty_cycle_permille {
        return Err(AirError::SimulatorAssertion(
            "regulatory duty cycle exceeds baseline",
        ));
    }
    if baseline.min_link_rate_bps < MIN_LINK_RATE_BPS {
        return Err(AirError::SimulatorAssertion(
            "baseline link rate below 5 bps",
        ));
    }
    if baseline.simulation_link_rate_bps < baseline.min_link_rate_bps {
        return Err(AirError::SimulatorAssertion(
            "simulation link rate below minimum feasibility rate",
        ));
    }
    let airtime = AirtimeModel::new(baseline.simulation_link_rate_bps)?;
    let energy = EnergyModel::new(100, 50)?;
    let config = LedgerConfig::new(
        DEFAULT_DUTY_WINDOW_MS,
        Some(baseline.max_e0_message_budget_bytes),
        usize::try_from(baseline.max_e0_frame_bytes)
            .map_err(|_| AirError::InvalidConfig("baseline frame bytes overflow"))?,
    )?;
    let mut ledger = AirtimeLedger::new(profile.clone(), airtime, energy, config);
    let dwell_ms = u64::from(profile.max_dwell_time_ms());
    let dwell_chunk_bytes =
        u128::from(airtime.link_rate_bps()).saturating_mul(u128::from(dwell_ms)) / (8 * 1000);
    let dwell_chunk = usize::try_from(dwell_chunk_bytes)
        .map_err(|_| AirError::InvalidConfig("dwell chunk overflow"))?;
    if dwell_chunk == 0 {
        return Err(AirError::DwellTimeExceeded);
    }
    let effective_mtu = FRAGMENT_HEADER_LEN
        .saturating_add(dwell_chunk)
        .min(usize::try_from(baseline.max_e0_frame_bytes).unwrap_or(usize::MAX));
    if effective_mtu <= FRAGMENT_HEADER_LEN {
        return Err(AirError::InvalidConfig("effective MTU too small"));
    }
    let payload = vec![0x5A_u8; 200];
    let mut fec = PassthroughFec;
    let fragments = fragment_payload(&payload, effective_mtu, &mut fec)?;
    let band = profile
        .allowed_bands()
        .iter()
        .next()
        .cloned()
        .ok_or(AirError::BandNotAllowed)?;
    let key = LedgerKey::new(AirNodeId::from_u64(1), InterfaceId::new(0), 0);
    let mut now_ms = 0_u64;
    let mut max_duty = 0_u16;
    let mut transmitted_bytes = 0_u64;
    let mut airtime_total = 0_u64;
    for wire in &fragments {
        let frame_bytes = wire.len();
        if u64::try_from(frame_bytes).unwrap_or(u64::MAX) > baseline.max_e0_frame_bytes {
            return Err(AirError::FrameTooLarge);
        }
        let request = TransmitRequest {
            node: key.node,
            interface: key.interface,
            channel: key.channel,
            band: String::clone(&band),
            channel_width_khz: profile.max_channel_width_khz(),
            tx_power_dbm: profile.max_tx_power_dbm(),
            frame_bytes,
            lbt_clear: true,
        };
        let receipt = ledger.transmit(&request, now_ms)?;
        transmitted_bytes =
            transmitted_bytes.saturating_add(u64::try_from(frame_bytes).unwrap_or(u64::MAX));
        airtime_total = airtime_total.saturating_add(receipt.plan.airtime_ms);
        max_duty = max_duty.max(receipt.plan.duty_cycle_after_permille);
        now_ms = now_ms.saturating_add(1_000);
    }
    let duty_limit = profile.max_duty_cycle_permille();
    let duty_cycle_compliant =
        max_duty <= duty_limit && ledger.duty_cycle_permille(&key, now_ms) <= duty_limit;
    if !duty_cycle_compliant {
        return Err(AirError::SimulatorAssertion(
            "duty-cycle compliance assertion failed",
        ));
    }
    let byte_budget_compliant = transmitted_bytes <= baseline.max_e0_message_budget_bytes
        && ledger.metrics().transmitted_bytes == transmitted_bytes;
    if !byte_budget_compliant {
        return Err(AirError::SimulatorAssertion(
            "per-message byte budget assertion failed",
        ));
    }
    let five_bps_model = AirtimeModel::new(MIN_LINK_RATE_BPS)?;
    let five_bps_feasibility_ms_100kib = five_bps_model.airtime_ms_u64(FEASIBILITY_OBJECT_BYTES)?;
    if five_bps_feasibility_ms_100kib < MIN_FIVE_BPS_100KIB_MS {
        return Err(AirError::SimulatorAssertion(
            "5 bps feasibility assertion failed",
        ));
    }
    Ok(AirSimulationReport {
        transmissions: fragments.len(),
        transmitted_bytes,
        airtime_ms: airtime_total,
        max_duty_cycle_permille_observed: max_duty,
        duty_cycle_limit_permille: duty_limit,
        duty_cycle_compliant,
        byte_budget_compliant,
        five_bps_feasibility_ms_100kib,
    })
}

/// Runs the embedded airtime/budget gate against the reference high-duty-cycle
/// policy bundle.
///
/// # Errors
///
/// Returns a typed refusal or simulator assertion error.
pub fn check_airtime_gate() -> Result<AirSimulationReport, AirError> {
    let baseline = AirBudgetBaseline::from_json(include_str!("../budgets/baseline.json"))?;
    let bundle = net_policy::reference_bundle("high-duty-cycle")
        .map_err(|_| AirError::PolicyRejected("reference policy bundle missing"))?;
    simulate_airtime_gate(&bundle, &baseline)
}

/// Constrained-plane duty-cycle hook backed by the airtime ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirDutyCycleHook {
    /// Regulatory ledger.
    ledger: AirtimeLedger,
    /// Band for constrained transmissions.
    band: String,
    /// Interface id.
    interface: InterfaceId,
    /// Channel id.
    channel: u16,
    /// Channel width in kHz.
    channel_width_khz: u32,
    /// Transmit power in dBm.
    tx_power_dbm: i16,
}

impl AirDutyCycleHook {
    /// Creates a duty-cycle hook from a ledger and transmit template.
    #[must_use]
    pub fn new(
        ledger: AirtimeLedger,
        band: impl Into<String>,
        interface: InterfaceId,
        channel: u16,
        channel_width_khz: u32,
        tx_power_dbm: i16,
    ) -> Self {
        Self {
            ledger,
            band: band.into(),
            interface,
            channel,
            channel_width_khz,
            tx_power_dbm,
        }
    }

    /// Returns the underlying ledger.
    #[must_use]
    pub const fn ledger(&self) -> &AirtimeLedger {
        &self.ledger
    }
}

impl DutyCycleHook for AirDutyCycleHook {
    fn allow_transmission(&mut self, node: DagNodeId, bytes: usize, now_ms: u64) -> bool {
        let mut node_bytes = [0_u8; 8];
        if let Some(slot) = node_bytes.get_mut(..4) {
            slot.copy_from_slice(node.as_bytes());
        }
        let request = TransmitRequest {
            node: AirNodeId::from_bytes(node_bytes),
            interface: self.interface,
            channel: self.channel,
            band: self.band.clone(),
            channel_width_khz: self.channel_width_khz,
            tx_power_dbm: self.tx_power_dbm,
            frame_bytes: bytes,
            lbt_clear: true,
        };
        self.ledger.transmit(&request, now_ms).is_ok()
    }
}
