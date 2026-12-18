//! Budgeted qlog sampling, prioritized rotation, anomaly snapshots, and insta
//! snapshot integration hooks.

use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use serde::{Deserialize, Serialize};

use crate::error::ObsError;
use crate::redaction::Redactor;

/// Anomaly classes that are always retained even when ordinary qlog is sampled.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QlogAnomaly {
    /// Path migration occurred.
    PathMigration,
    /// Handshake failed.
    HandshakeFailure,
    /// Congestion collapse detected.
    CongestionCollapse,
}

impl QlogAnomaly {
    /// Returns the anomaly name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::PathMigration => "path_migration",
            Self::HandshakeFailure => "handshake_failure",
            Self::CongestionCollapse => "congestion_collapse",
        }
    }
}

/// One qlog event record.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QlogRecord {
    /// Monotonic event sequence.
    pub sequence: u64,
    /// Injected timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Event name.
    pub event: String,
    /// Anomaly marker when this record is an anomaly snapshot.
    pub anomaly: Option<QlogAnomaly>,
    /// Structured redacted fields.
    pub fields: BTreeMap<String, String>,
}

impl QlogRecord {
    /// Creates a qlog record; fields are redacted by the store when pushed.
    #[must_use]
    pub fn new(
        sequence: u64,
        timestamp_ms: u64,
        event: &str,
        anomaly: Option<QlogAnomaly>,
        fields: BTreeMap<String, String>,
    ) -> Self {
        Self {
            sequence,
            timestamp_ms,
            event: String::from(event),
            anomaly,
            fields,
        }
    }
}

/// qlog retention policy.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QlogStoreConfig {
    /// Maximum serialized bytes retained, including record framing.
    pub byte_budget: usize,
    /// Retain every Nth normal event (>= 1); anomalies bypass sampling.
    pub sample_every_n: u64,
}

impl QlogStoreConfig {
    /// Creates a validated retention configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ObsError::InvalidConfig`] for zero budget or sampling stride.
    pub fn new(byte_budget: usize, sample_every_n: u64) -> Result<Self, ObsError> {
        if byte_budget == 0 || sample_every_n == 0 {
            return Err(ObsError::InvalidConfig(String::from(
                "qlog budget/sampling must be non-zero",
            )));
        }
        Ok(Self {
            byte_budget,
            sample_every_n,
        })
    }
}

/// Outcome of pushing a qlog record into the budgeted store.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QlogPushOutcome {
    /// Record was retained.
    Retained {
        /// Records evicted to remain within budget.
        evicted: usize,
    },
    /// Normal record was sampled out.
    SampledOut,
    /// Record was larger than the entire byte budget.
    DroppedTooLarge,
}

/// Retention statistics for qlog store diagnostics.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct QlogRetention {
    /// Current retained serialized bytes.
    pub retained_bytes: usize,
    /// Configured byte budget.
    pub byte_budget: usize,
    /// Number of retained records.
    pub retained_records: usize,
    /// Total records sampled out.
    pub sampled_out: u64,
    /// Total records evicted by rotation or dropped for size.
    pub dropped: u64,
    /// Total anomaly records retained or processed.
    pub anomaly_records: u64,
}

/// One retained record with serialized size.
struct StoredRecord {
    /// Redacted record.
    record: QlogRecord,
    /// Serialized JSON bytes.
    bytes: Vec<u8>,
}

/// Deterministic byte-budgeted qlog store.
pub struct QlogStore {
    /// Retention config.
    config: QlogStoreConfig,
    /// Retained records in sequence order.
    records: VecDeque<StoredRecord>,
    /// Current retained byte count.
    retained_bytes: usize,
    /// Sampled-out count.
    sampled_out: u64,
    /// Dropped/evicted count.
    dropped: u64,
    /// Anomaly records observed.
    anomaly_records: u64,
    /// Redactor applied to fields.
    redactor: Redactor,
}

impl core::fmt::Debug for QlogStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("QlogStore")
            .field("config", &self.config)
            .field("retention", &self.retention())
            .finish_non_exhaustive()
    }
}

impl QlogStore {
    /// Creates an empty qlog store.
    #[must_use]
    pub const fn new(config: QlogStoreConfig) -> Self {
        Self {
            config,
            records: VecDeque::new(),
            retained_bytes: 0,
            sampled_out: 0,
            dropped: 0,
            anomaly_records: 0,
            redactor: Redactor::new(),
        }
    }

    /// Returns retention statistics.
    #[must_use]
    pub fn retention(&self) -> QlogRetention {
        QlogRetention {
            retained_bytes: self.retained_bytes,
            byte_budget: self.config.byte_budget,
            retained_records: self.records.len(),
            sampled_out: self.sampled_out,
            dropped: self.dropped,
            anomaly_records: self.anomaly_records,
        }
    }

    /// Returns retained records in order.
    #[must_use]
    pub fn records(&self) -> Vec<QlogRecord> {
        self.records
            .iter()
            .map(|stored| stored.record.clone())
            .collect()
    }

    /// Returns the current serialized snapshot bytes.
    #[must_use]
    pub fn snapshot_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.retained_bytes);
        for stored in &self.records {
            out.extend_from_slice(&stored.bytes);
            out.push(b'\n');
        }
        out
    }

    /// Returns pretty snapshot JSON for deterministic/insta snapshots.
    #[must_use]
    pub fn snapshot_json(&self) -> String {
        let records = self.records();
        snapshot_for_insta(&records)
    }

    /// Pushes a record, applying sampling, redaction, and byte-budget rotation.
    ///
    /// # Errors
    ///
    /// Returns serialization errors.
    pub fn push(&mut self, record: QlogRecord) -> Result<QlogPushOutcome, ObsError> {
        let is_anomaly = record.anomaly.is_some();
        if is_anomaly {
            self.anomaly_records = self.anomaly_records.saturating_add(1);
        } else if !record.sequence.is_multiple_of(self.config.sample_every_n) {
            self.sampled_out = self.sampled_out.saturating_add(1);
            return Ok(QlogPushOutcome::SampledOut);
        }
        let mut fields = BTreeMap::new();
        for (name, value) in &record.fields {
            let (sanitized, _summary) = self.redactor.redact_field(name, value);
            let _previous = fields.insert(name.clone(), sanitized);
        }
        let sanitized_record = QlogRecord { fields, ..record };
        let encoded = serde_json::to_vec(&sanitized_record)
            .map_err(|error| ObsError::Serialization(error.to_string()))?;
        let size = encoded.len().saturating_add(1);
        if size > self.config.byte_budget {
            self.dropped = self.dropped.saturating_add(1);
            return Ok(QlogPushOutcome::DroppedTooLarge);
        }
        let mut evicted = 0_usize;
        while self.retained_bytes.saturating_add(size) > self.config.byte_budget {
            if !self.evict_one() {
                break;
            }
            evicted = evicted.saturating_add(1);
        }
        self.retained_bytes = self.retained_bytes.saturating_add(size);
        self.records.push_back(StoredRecord {
            record: sanitized_record,
            bytes: encoded,
        });
        Ok(QlogPushOutcome::Retained { evicted })
    }

    /// Evicts the oldest normal record first; if all are anomalies, oldest wins.
    fn evict_one(&mut self) -> bool {
        let mut victim = None;
        for (index, stored) in self.records.iter().enumerate() {
            if stored.record.anomaly.is_none() {
                victim = Some(index);
                break;
            }
        }
        if self.records.is_empty() {
            return false;
        }
        let selected_index = victim.unwrap_or(0);
        let Some(removed) = self.records.remove(selected_index) else {
            return false;
        };
        let size = removed.bytes.len().saturating_add(1);
        self.retained_bytes = self.retained_bytes.saturating_sub(size);
        self.dropped = self.dropped.saturating_add(1);
        true
    }
}

/// Canonical pretty JSON used as an insta snapshot payload.
#[must_use]
pub fn snapshot_for_insta(records: &[QlogRecord]) -> String {
    serde_json::to_string_pretty(records).unwrap_or_else(|_| String::from("[]"))
}
