// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Airtime ledger, transmit budget accounting, energy metrics, audit snapshots,
//! and persistence hooks.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "airtime arithmetic is bounded by checked conversions and validated ledger windows"
)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;

use net_constrained::wire::{WireReader, put_u8, put_u16, put_u32, put_u64};

use crate::error::AirError;
use crate::regulatory::RegulatoryProfile;
use crate::types::{LedgerKey, TransmitPlan, TransmitRequest, TxReceipt};

/// Default regulatory duty-cycle accounting window in milliseconds (1 hour).
pub const DEFAULT_DUTY_WINDOW_MS: u64 = 3_600_000;
/// Default maximum frame bytes for E0 MTU.
pub const DEFAULT_MAX_FRAME_BYTES: usize = 255;
/// Snapshot magic.
const SNAPSHOT_MAGIC: [u8; 4] = *b"QLAL";
/// Snapshot version.
const SNAPSHOT_VERSION: u8 = 1;
/// Maximum records accepted in a persisted snapshot.
pub const MAX_SNAPSHOT_RECORDS: usize = 65_536;

/// Airtime model converting bytes to milliseconds at a link rate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AirtimeModel {
    /// Link rate in bits per second.
    link_rate_bps: u64,
}

impl AirtimeModel {
    /// Creates an airtime model.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for a zero link rate.
    pub const fn new(link_rate_bps: u64) -> Result<Self, AirError> {
        if link_rate_bps == 0 {
            return Err(AirError::InvalidConfig("link rate must be non-zero"));
        }
        Ok(Self { link_rate_bps })
    }

    /// Returns the link rate in bits per second.
    #[must_use]
    pub const fn link_rate_bps(&self) -> u64 {
        self.link_rate_bps
    }

    /// Predicts airtime in milliseconds for `bytes` (rounded up).
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] if the byte count overflows u64.
    pub fn airtime_ms(&self, bytes: usize) -> Result<u64, AirError> {
        let byte_count =
            u64::try_from(bytes).map_err(|_| AirError::InvalidConfig("byte count overflow"))?;
        let bits = byte_count
            .checked_mul(8)
            .ok_or(AirError::InvalidConfig("bit count overflow"))?;
        let scaled = bits
            .checked_mul(1_000)
            .ok_or(AirError::InvalidConfig("airtime scaling overflow"))?;
        Ok(scaled.div_ceil(self.link_rate_bps))
    }

    /// Predicts airtime for a 64-bit byte count (useful for 5 bps feasibility).
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] if the byte count overflows.
    pub fn airtime_ms_u64(&self, bytes: u64) -> Result<u64, AirError> {
        let bits = bytes
            .checked_mul(8)
            .ok_or(AirError::InvalidConfig("bit count overflow"))?;
        let scaled = bits
            .checked_mul(1_000)
            .ok_or(AirError::InvalidConfig("airtime scaling overflow"))?;
        Ok(scaled.div_ceil(self.link_rate_bps))
    }
}

/// Energy model with transmit and receive microjoule-per-millisecond rates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnergyModel {
    /// Transmit energy rate in microjoules per millisecond.
    tx_uj_per_ms: u32,
    /// Receive energy rate in microjoules per millisecond.
    rx_uj_per_ms: u32,
}

impl EnergyModel {
    /// Creates an energy model.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for zero energy rates.
    pub const fn new(tx_uj_per_ms: u32, rx_uj_per_ms: u32) -> Result<Self, AirError> {
        if tx_uj_per_ms == 0 || rx_uj_per_ms == 0 {
            return Err(AirError::InvalidConfig("energy rates must be non-zero"));
        }
        Ok(Self {
            tx_uj_per_ms,
            rx_uj_per_ms,
        })
    }

    /// Returns transmit energy in microjoules for `airtime_ms`.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] on overflow.
    pub fn tx_energy_uj(&self, airtime_ms: u64) -> Result<u64, AirError> {
        u64::from(self.tx_uj_per_ms)
            .checked_mul(airtime_ms)
            .ok_or(AirError::InvalidConfig("transmit energy overflow"))
    }

    /// Returns receive energy in microjoules for `rx_ms`.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] on overflow.
    pub fn rx_energy_uj(&self, rx_ms: u64) -> Result<u64, AirError> {
        u64::from(self.rx_uj_per_ms)
            .checked_mul(rx_ms)
            .ok_or(AirError::InvalidConfig("receive energy overflow"))
    }
}

/// Ledger window and per-message byte-budget configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LedgerConfig {
    /// Rolling duty-cycle accounting window in milliseconds.
    pub window_ms: u64,
    /// Optional byte budget per window per channel.
    pub max_tx_bytes_per_window: Option<u64>,
    /// Maximum frame bytes accepted.
    pub max_frame_bytes: usize,
}

impl Default for LedgerConfig {
    fn default() -> Self {
        Self {
            window_ms: DEFAULT_DUTY_WINDOW_MS,
            max_tx_bytes_per_window: None,
            max_frame_bytes: DEFAULT_MAX_FRAME_BYTES,
        }
    }
}

impl LedgerConfig {
    /// Creates a validated ledger configuration.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidConfig`] for zero window/frame bounds.
    pub const fn new(
        window_ms: u64,
        max_tx_bytes_per_window: Option<u64>,
        max_frame_bytes: usize,
    ) -> Result<Self, AirError> {
        if window_ms == 0 || max_frame_bytes == 0 {
            return Err(AirError::InvalidConfig(
                "ledger window and max frame bytes must be non-zero",
            ));
        }
        if let Some(max_bytes) = max_tx_bytes_per_window
            && max_bytes == 0
        {
            return Err(AirError::InvalidConfig(
                "ledger byte budget must be non-zero",
            ));
        }
        Ok(Self {
            window_ms,
            max_tx_bytes_per_window,
            max_frame_bytes,
        })
    }
}

/// Energy and delivery metrics exposed by the ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EnergyMetrics {
    /// Transmitted bytes.
    pub transmitted_bytes: u64,
    /// Delivered bytes.
    pub delivered_bytes: u64,
    /// Transmitted airtime in milliseconds.
    pub transmitted_airtime_ms: u64,
    /// Transmit energy in microjoules.
    pub tx_energy_uj: u64,
    /// Receive energy in microjoules.
    pub rx_energy_uj: u64,
}

impl EnergyMetrics {
    /// Returns total energy in microjoules.
    #[must_use]
    pub const fn total_energy_uj(&self) -> u64 {
        self.tx_energy_uj.saturating_add(self.rx_energy_uj)
    }

    /// Returns energy per delivered byte in microjoules, if any delivery occurred.
    #[must_use]
    pub const fn energy_per_delivered_byte_uj(&self) -> Option<u64> {
        self.total_energy_uj().checked_div(self.delivered_bytes)
    }

    /// Returns airtime per delivered byte in milliseconds, if any delivery occurred.
    #[must_use]
    pub const fn airtime_per_delivered_byte_ms(&self) -> Option<u64> {
        self.transmitted_airtime_ms
            .checked_div(self.delivered_bytes)
    }
}

/// One persisted transmit record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerRecord {
    /// Ledger key.
    pub key: LedgerKey,
    /// Virtual transmit time.
    pub at_ms: u64,
    /// Airtime consumed.
    pub airtime_ms: u64,
    /// Bytes transmitted.
    pub bytes: u64,
    /// Energy consumed.
    pub energy_uj: u64,
}

/// Persistable ledger snapshot preserving regulatory audit history.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LedgerSnapshot {
    /// Monotonic transmit sequence.
    pub sequence: u64,
    /// Energy/delivery metrics.
    pub metrics: EnergyMetrics,
    /// Transmit records.
    pub records: Vec<LedgerRecord>,
}

impl LedgerSnapshot {
    /// Encodes the snapshot canonically for persistence hooks.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidEncoding`] if the record count overflows.
    pub fn encode(&self) -> Result<Vec<u8>, AirError> {
        let mut out = Vec::new();
        out.extend_from_slice(&SNAPSHOT_MAGIC);
        put_u8(&mut out, SNAPSHOT_VERSION);
        put_u64(&mut out, self.sequence);
        put_u64(&mut out, self.metrics.transmitted_bytes);
        put_u64(&mut out, self.metrics.delivered_bytes);
        put_u64(&mut out, self.metrics.transmitted_airtime_ms);
        put_u64(&mut out, self.metrics.tx_energy_uj);
        put_u64(&mut out, self.metrics.rx_energy_uj);
        let count = u32::try_from(self.records.len())
            .map_err(|_| AirError::InvalidEncoding("too many ledger records"))?;
        put_u32(&mut out, count);
        for record in &self.records {
            out.extend_from_slice(record.key.node.as_bytes());
            put_u16(&mut out, record.key.interface.get());
            put_u16(&mut out, record.key.channel);
            put_u64(&mut out, record.at_ms);
            put_u64(&mut out, record.airtime_ms);
            put_u64(&mut out, record.bytes);
            put_u64(&mut out, record.energy_uj);
        }
        Ok(out)
    }

    /// Decodes a persisted snapshot strictly.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidEncoding`] for malformed or oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, AirError> {
        let mut reader = WireReader::new(bytes);
        let magic = reader
            .take(4)
            .map_err(|_| AirError::InvalidEncoding("truncated snapshot magic"))?;
        if magic != SNAPSHOT_MAGIC {
            return Err(AirError::InvalidEncoding("invalid ledger snapshot magic"));
        }
        let version = reader
            .u8()
            .map_err(|_| AirError::InvalidEncoding("truncated snapshot version"))?;
        if version != SNAPSHOT_VERSION {
            return Err(AirError::InvalidEncoding(
                "unsupported ledger snapshot version",
            ));
        }
        let sequence = reader
            .u64()
            .map_err(|_| AirError::InvalidEncoding("truncated snapshot sequence"))?;
        let metrics = EnergyMetrics {
            transmitted_bytes: reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot metrics"))?,
            delivered_bytes: reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot metrics"))?,
            transmitted_airtime_ms: reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot metrics"))?,
            tx_energy_uj: reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot metrics"))?,
            rx_energy_uj: reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot metrics"))?,
        };
        let count = usize::try_from(
            reader
                .u32()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot record count"))?,
        )
        .map_err(|_| AirError::InvalidEncoding("snapshot record count overflow"))?;
        if count > MAX_SNAPSHOT_RECORDS {
            return Err(AirError::InvalidEncoding(
                "snapshot record count exceeds limit",
            ));
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            let node_bytes: [u8; 8] = reader
                .take(8)
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot node"))?
                .try_into()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot node"))?;
            let interface = reader
                .u16()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot interface"))?;
            let channel = reader
                .u16()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot channel"))?;
            let at_ms = reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot record"))?;
            let airtime_ms = reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot record"))?;
            let record_bytes = reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot record"))?;
            let energy_uj = reader
                .u64()
                .map_err(|_| AirError::InvalidEncoding("truncated snapshot record"))?;
            records.push(LedgerRecord {
                key: LedgerKey::new(
                    crate::types::AirNodeId::from_bytes(node_bytes),
                    crate::types::InterfaceId::new(interface),
                    channel,
                ),
                at_ms,
                airtime_ms,
                bytes: record_bytes,
                energy_uj,
            });
        }
        reader
            .finish()
            .map_err(|_| AirError::InvalidEncoding("trailing snapshot bytes"))?;
        Ok(Self {
            sequence,
            metrics,
            records,
        })
    }
}

/// Persistence hook for ledger audit snapshots.
pub trait LedgerPersistence {
    /// Saves a ledger snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::Persistence`] on backend failure.
    fn save(&mut self, snapshot: &LedgerSnapshot) -> Result<(), AirError>;

    /// Loads a previously saved snapshot, if any.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::Persistence`] on backend failure.
    fn load(&mut self) -> Result<Option<LedgerSnapshot>, AirError>;
}

/// Deterministic in-memory persistence hook for tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InMemoryLedgerPersistence {
    /// Stored encoded snapshot bytes.
    stored: Option<Vec<u8>>,
}

impl InMemoryLedgerPersistence {
    /// Creates an empty persistence hook.
    #[must_use]
    pub const fn new() -> Self {
        Self { stored: None }
    }

    /// Returns the stored encoded snapshot bytes, if any.
    #[must_use]
    pub fn stored_bytes(&self) -> Option<&[u8]> {
        self.stored.as_deref()
    }
}

impl LedgerPersistence for InMemoryLedgerPersistence {
    fn save(&mut self, snapshot: &LedgerSnapshot) -> Result<(), AirError> {
        self.stored = Some(snapshot.encode()?);
        Ok(())
    }

    fn load(&mut self) -> Result<Option<LedgerSnapshot>, AirError> {
        self.stored
            .as_deref()
            .map(LedgerSnapshot::decode)
            .transpose()
    }
}

/// Per-channel record queue with running totals for windowed queries.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct ChannelLedger {
    /// Records retained for this channel in insertion order.
    records: VecDeque<LedgerRecord>,
    /// Sum of `airtime_ms` over all retained records.
    total_airtime_ms: u64,
    /// Sum of `bytes` over all retained records.
    total_bytes: u64,
    /// Whether retained records are ordered by non-decreasing `at_ms`.
    sorted_by_time: bool,
}

impl ChannelLedger {
    /// Recomputes running totals and sortedness from `records`.
    fn recompute_totals(&mut self) {
        let mut airtime = 0_u64;
        let mut bytes = 0_u64;
        let mut sorted = true;
        let mut previous_at = None;
        for record in &self.records {
            airtime = airtime.saturating_add(record.airtime_ms);
            bytes = bytes.saturating_add(record.bytes);
            if let Some(last) = previous_at
                && record.at_ms < last
            {
                sorted = false;
            }
            previous_at = Some(record.at_ms);
        }
        self.total_airtime_ms = airtime;
        self.total_bytes = bytes;
        self.sorted_by_time = sorted;
    }

    /// Returns active airtime for `now_ms` using prefix expiry when ordered.
    fn used_airtime_ms(&self, now_ms: u64, window_ms: u64) -> u64 {
        if self.records.is_empty() {
            return 0;
        }
        if self.sorted_by_time {
            let mut expired = 0_u64;
            for record in &self.records {
                if record.at_ms.saturating_add(window_ms) > now_ms {
                    break;
                }
                expired = expired.saturating_add(record.airtime_ms);
            }
            return self.total_airtime_ms.saturating_sub(expired);
        }
        let mut total = 0_u64;
        for record in &self.records {
            if record.at_ms.saturating_add(window_ms) > now_ms {
                total = total.saturating_add(record.airtime_ms);
            }
        }
        total
    }

    /// Returns active bytes for `now_ms` using prefix expiry when ordered.
    fn used_bytes(&self, now_ms: u64, window_ms: u64) -> u64 {
        if self.records.is_empty() {
            return 0;
        }
        if self.sorted_by_time {
            let mut expired = 0_u64;
            for record in &self.records {
                if record.at_ms.saturating_add(window_ms) > now_ms {
                    break;
                }
                expired = expired.saturating_add(record.bytes);
            }
            return self.total_bytes.saturating_sub(expired);
        }
        let mut total = 0_u64;
        for record in &self.records {
            if record.at_ms.saturating_add(window_ms) > now_ms {
                total = total.saturating_add(record.bytes);
            }
        }
        total
    }
}

/// Per-node/interface/channel airtime and byte ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AirtimeLedger {
    /// Regulatory profile.
    profile: RegulatoryProfile,
    /// Airtime model.
    airtime: AirtimeModel,
    /// Energy model.
    energy: EnergyModel,
    /// Ledger configuration.
    config: LedgerConfig,
    /// Historical transmit records per channel.
    channels: BTreeMap<LedgerKey, ChannelLedger>,
    /// Monotonic sequence.
    sequence: u64,
    /// Delivery/energy metrics.
    metrics: EnergyMetrics,
}

impl AirtimeLedger {
    /// Creates a new ledger for a regulatory profile and airtime/energy model.
    #[must_use]
    pub fn new(
        profile: RegulatoryProfile,
        airtime: AirtimeModel,
        energy: EnergyModel,
        config: LedgerConfig,
    ) -> Self {
        Self {
            profile,
            airtime,
            energy,
            config,
            channels: BTreeMap::new(),
            sequence: 0,
            metrics: EnergyMetrics::default(),
        }
    }

    /// Returns the regulatory profile.
    #[must_use]
    pub const fn profile(&self) -> &RegulatoryProfile {
        &self.profile
    }

    /// Returns the airtime model.
    #[must_use]
    pub const fn airtime_model(&self) -> AirtimeModel {
        self.airtime
    }

    /// Returns the energy model.
    #[must_use]
    pub const fn energy_model(&self) -> EnergyModel {
        self.energy
    }

    /// Returns the ledger configuration.
    #[must_use]
    pub const fn config(&self) -> LedgerConfig {
        self.config
    }

    /// Returns delivery/energy metrics.
    #[must_use]
    pub const fn metrics(&self) -> EnergyMetrics {
        self.metrics
    }

    /// Returns the monotonic transmit sequence.
    #[must_use]
    pub const fn sequence(&self) -> u64 {
        self.sequence
    }

    /// Returns used airtime in milliseconds for a key within the rolling window.
    #[must_use]
    pub fn used_airtime_ms(&self, key: &LedgerKey, now_ms: u64) -> u64 {
        let Some(channel) = self.channels.get(key) else {
            return 0;
        };
        channel.used_airtime_ms(now_ms, self.config.window_ms)
    }

    /// Returns used bytes for a key within the rolling window.
    #[must_use]
    pub fn used_bytes(&self, key: &LedgerKey, now_ms: u64) -> u64 {
        let Some(channel) = self.channels.get(key) else {
            return 0;
        };
        channel.used_bytes(now_ms, self.config.window_ms)
    }

    /// Returns the duty cycle in permille currently used by a key.
    #[must_use]
    pub fn duty_cycle_permille(&self, key: &LedgerKey, now_ms: u64) -> u16 {
        let used = u128::from(self.used_airtime_ms(key, now_ms));
        let window = u128::from(self.config.window_ms);
        if window == 0 {
            return 0;
        }
        let permille = used.saturating_mul(1000) / window;
        u16::try_from(permille).unwrap_or(u16::MAX)
    }

    /// Projects duty-cycle and byte-budget usage for one candidate transmit.
    fn check_projected_budget(
        &self,
        key: &LedgerKey,
        frame_bytes: usize,
        airtime_ms: u64,
        now_ms: u64,
    ) -> Result<u16, AirError> {
        let bytes = u64::try_from(frame_bytes)
            .map_err(|_| AirError::InvalidConfig("frame byte count overflow"))?;
        let used_airtime = self.used_airtime_ms(key, now_ms);
        let projected = used_airtime
            .checked_add(airtime_ms)
            .ok_or(AirError::DutyCycleExceeded)?;
        let allowance = u128::from(self.config.window_ms)
            .saturating_mul(u128::from(self.profile.max_duty_cycle_permille()))
            / 1000;
        if u128::from(projected) > allowance {
            return Err(AirError::DutyCycleExceeded);
        }
        if let Some(max_bytes) = self.config.max_tx_bytes_per_window {
            let used_bytes = self.used_bytes(key, now_ms);
            let projected_bytes = used_bytes
                .checked_add(bytes)
                .ok_or(AirError::TxBudgetExceeded)?;
            if projected_bytes > max_bytes {
                return Err(AirError::TxBudgetExceeded);
            }
        }
        let permille =
            u128::from(projected).saturating_mul(1000) / u128::from(self.config.window_ms);
        Ok(u16::try_from(permille).unwrap_or(u16::MAX))
    }

    /// Predicts the transmit cost and refuses plans exceeding regulatory or
    /// budget limits before transmitting.
    ///
    /// # Errors
    ///
    /// Returns typed regulatory, dwell, duty-cycle, frame, or byte-budget errors.
    pub fn predict(
        &self,
        request: &TransmitRequest,
        now_ms: u64,
    ) -> Result<TransmitPlan, AirError> {
        if request.frame_bytes == 0 || request.frame_bytes > self.config.max_frame_bytes {
            return Err(AirError::FrameTooLarge);
        }
        self.profile.validate_request(request)?;
        let airtime_ms = self.airtime.airtime_ms(request.frame_bytes)?;
        if airtime_ms > u64::from(self.profile.max_dwell_time_ms()) {
            return Err(AirError::DwellTimeExceeded);
        }
        let key = request.key();
        let duty_cycle_after_permille =
            self.check_projected_budget(&key, request.frame_bytes, airtime_ms, now_ms)?;
        let energy_uj = self.energy.tx_energy_uj(airtime_ms)?;
        Ok(TransmitPlan {
            key,
            frame_bytes: request.frame_bytes,
            airtime_ms,
            energy_uj,
            duty_cycle_after_permille,
        })
    }

    /// Commits a predicted plan to the ledger and returns a receipt.
    ///
    /// # Errors
    ///
    /// Returns budget or configuration errors if the ledger state changed.
    pub fn record(&mut self, plan: &TransmitPlan, now_ms: u64) -> Result<TxReceipt, AirError> {
        if plan.frame_bytes == 0 || plan.frame_bytes > self.config.max_frame_bytes {
            return Err(AirError::FrameTooLarge);
        }
        let airtime_ms = self.airtime.airtime_ms(plan.frame_bytes)?;
        if airtime_ms > u64::from(self.profile.max_dwell_time_ms()) {
            return Err(AirError::DwellTimeExceeded);
        }
        let energy_uj = self.energy.tx_energy_uj(airtime_ms)?;
        let duty_cycle_after_permille =
            self.check_projected_budget(&plan.key, plan.frame_bytes, airtime_ms, now_ms)?;
        let normalized = TransmitPlan {
            key: plan.key,
            frame_bytes: plan.frame_bytes,
            airtime_ms,
            energy_uj,
            duty_cycle_after_permille,
        };
        let bytes = u64::try_from(normalized.frame_bytes)
            .map_err(|_| AirError::InvalidConfig("frame byte count overflow"))?;
        let window_ms = self.config.window_ms;
        let channel = self.channels.entry(normalized.key).or_default();
        let non_monotonic = !channel.sorted_by_time
            || channel
                .records
                .back()
                .is_some_and(|back| now_ms < back.at_ms);
        if non_monotonic {
            channel
                .records
                .retain(|record| record.at_ms.saturating_add(window_ms) > now_ms);
            channel.recompute_totals();
        }
        loop {
            let expired = channel
                .records
                .front()
                .is_some_and(|front| front.at_ms.saturating_add(window_ms) <= now_ms);
            if !expired {
                break;
            }
            let Some(removed) = channel.records.pop_front() else {
                break;
            };
            channel.total_airtime_ms = channel.total_airtime_ms.saturating_sub(removed.airtime_ms);
            channel.total_bytes = channel.total_bytes.saturating_sub(removed.bytes);
        }
        let keeps_order = channel
            .records
            .back()
            .is_none_or(|back| back.at_ms <= now_ms);
        channel.records.push_back(LedgerRecord {
            key: normalized.key,
            at_ms: now_ms,
            airtime_ms: normalized.airtime_ms,
            bytes,
            energy_uj: normalized.energy_uj,
        });
        channel.total_airtime_ms = channel
            .total_airtime_ms
            .saturating_add(normalized.airtime_ms);
        channel.total_bytes = channel.total_bytes.saturating_add(bytes);
        channel.sorted_by_time = channel.sorted_by_time && keeps_order;
        self.sequence = self.sequence.saturating_add(1);
        self.metrics.transmitted_bytes = self.metrics.transmitted_bytes.saturating_add(bytes);
        self.metrics.transmitted_airtime_ms = self
            .metrics
            .transmitted_airtime_ms
            .saturating_add(normalized.airtime_ms);
        self.metrics.tx_energy_uj = self
            .metrics
            .tx_energy_uj
            .saturating_add(normalized.energy_uj);
        Ok(TxReceipt {
            sequence: self.sequence,
            plan: normalized,
            at_ms: now_ms,
        })
    }

    /// Predicts and records one transmission atomically against the ledger.
    ///
    /// # Errors
    ///
    /// Returns prediction or ledger errors.
    pub fn transmit(
        &mut self,
        request: &TransmitRequest,
        now_ms: u64,
    ) -> Result<TxReceipt, AirError> {
        let plan = self.predict(request, now_ms)?;
        self.record(&plan, now_ms)
    }

    /// Records a delivered payload and its receive airtime/energy.
    ///
    /// # Errors
    ///
    /// Returns config errors for zero bytes or overflow.
    pub fn record_delivery(
        &mut self,
        delivered_bytes: usize,
        rx_airtime_ms: u64,
    ) -> Result<(), AirError> {
        if delivered_bytes == 0 {
            return Err(AirError::InvalidConfig(
                "delivered byte count must be non-zero",
            ));
        }
        let bytes = u64::try_from(delivered_bytes)
            .map_err(|_| AirError::InvalidConfig("delivered byte count overflow"))?;
        let rx_energy = self.energy.rx_energy_uj(rx_airtime_ms)?;
        self.metrics.delivered_bytes = self.metrics.delivered_bytes.saturating_add(bytes);
        self.metrics.rx_energy_uj = self.metrics.rx_energy_uj.saturating_add(rx_energy);
        Ok(())
    }

    /// Exports an audit snapshot of the ledger.
    #[must_use]
    pub fn snapshot(&self) -> LedgerSnapshot {
        let mut records = Vec::new();
        for (key, channel) in &self.channels {
            for record in &channel.records {
                let mut entry = record.clone();
                entry.key = *key;
                records.push(entry);
            }
        }
        LedgerSnapshot {
            sequence: self.sequence,
            metrics: self.metrics,
            records,
        }
    }

    /// Restores ledger state from an audit snapshot.
    ///
    /// # Errors
    ///
    /// Returns [`AirError::InvalidEncoding`] for a snapshot with too many records.
    pub fn restore_snapshot(&mut self, snapshot: LedgerSnapshot) -> Result<(), AirError> {
        if snapshot.records.len() > MAX_SNAPSHOT_RECORDS {
            return Err(AirError::InvalidEncoding(
                "snapshot record count exceeds limit",
            ));
        }
        self.channels.clear();
        for record in snapshot.records {
            self.channels
                .entry(record.key)
                .or_default()
                .records
                .push_back(record);
        }
        for channel in self.channels.values_mut() {
            channel.recompute_totals();
        }
        self.sequence = snapshot.sequence;
        self.metrics = snapshot.metrics;
        Ok(())
    }

    /// Persists the current ledger snapshot through a persistence hook.
    ///
    /// # Errors
    ///
    /// Returns persistence or encoding errors.
    pub fn persist(&self, hook: &mut impl LedgerPersistence) -> Result<(), AirError> {
        let snapshot = self.snapshot();
        hook.save(&snapshot)
    }

    /// Restores the ledger from a persistence hook if a snapshot exists.
    ///
    /// # Errors
    ///
    /// Returns persistence or encoding errors.
    pub fn restore(&mut self, hook: &mut impl LedgerPersistence) -> Result<bool, AirError> {
        let Some(snapshot) = hook.load()? else {
            return Ok(false);
        };
        self.restore_snapshot(snapshot)?;
        Ok(true)
    }
}
