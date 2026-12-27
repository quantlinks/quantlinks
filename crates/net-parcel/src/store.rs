// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable custody queue storage with redb, TTL/priority scheduling, sequence
//! vector persistence, sneakernet bundle storage, GC/quota accounting, and
//! crash-safe single-transaction writes.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::too_many_lines,
    reason = "storage accounting and record encoding are bounded by validated quotas and field lengths"
)]

use alloc::vec::Vec;
use std::path::Path;

use net_constrained::{
    MESSAGE_ID_LEN, MessageId, Parcel, SequenceVector, WireReader, put_bytes, put_u64,
};
use redb::{
    Database, ReadableDatabase, ReadableTable, ReadableTableMetadata, Table, TableDefinition,
    WriteTransaction,
};

use crate::error::ParcelError;

/// Table of custody records keyed by 16-byte message id.
const PARCELS_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("custody_parcels");
/// Table of persisted sequence vectors.
const SEQUENCE_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("sequence_vectors");
/// Table of persisted sneakernet bundles keyed by 16-byte bundle id.
const SNEAKERNET_TABLE: TableDefinition<'_, &[u8], &[u8]> =
    TableDefinition::new("sneakernet_bundles");
/// Table of schedule index entries keyed by the deterministic due-order key.
const SCHEDULE_TABLE: TableDefinition<'_, &[u8], &[u8]> =
    TableDefinition::new("custody_schedule_index");
/// Table of persisted accounting and migration metadata rows.
const METADATA_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("custody_metadata");
/// Key for the canonical sequence vector blob.
const SEQUENCE_VECTOR_KEY: &[u8] = b"main-sequence-vector";
/// Key for the canonical accounting metadata row.
const METADATA_KEY: &[u8] = b"accounting";
/// Schema version of the accounting metadata row.
const ACCOUNTING_ROW_VERSION: u64 = 1;
/// Encoded length of the accounting metadata row in bytes.
const ACCOUNTING_ROW_LEN: usize = 40;
/// Encoded length of a schedule index key in bytes.
const SCHEDULE_KEY_LEN: usize = 33;
/// Empty value stored alongside each schedule index key.
const EMPTY_SCHEDULE_VALUE: &[u8] = &[];
/// Maximum safe stored record size.
const MAX_RECORD_BYTES: usize = 64 * 1024;

/// Storage quota and quota-accounting configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParcelStoreConfig {
    /// Maximum custody records.
    pub max_entries: usize,
    /// Maximum custody record bytes.
    pub max_bytes: usize,
    /// Maximum sneakernet bundles.
    pub max_sneakernet_bundles: usize,
    /// Maximum sneakernet bundle bytes.
    pub max_sneakernet_bytes: usize,
}

impl ParcelStoreConfig {
    /// Creates a validated store configuration.
    ///
    /// # Errors
    ///
    /// Returns [`ParcelError::InvalidConfig`] for zero limits.
    pub const fn new(
        max_entries: usize,
        max_bytes: usize,
        max_sneakernet_bundles: usize,
        max_sneakernet_bytes: usize,
    ) -> Result<Self, ParcelError> {
        if max_entries == 0
            || max_bytes == 0
            || max_sneakernet_bundles == 0
            || max_sneakernet_bytes == 0
        {
            return Err(ParcelError::InvalidConfig("store quotas must be non-zero"));
        }
        Ok(Self {
            max_entries,
            max_bytes,
            max_sneakernet_bundles,
            max_sneakernet_bytes,
        })
    }
}

impl Default for ParcelStoreConfig {
    fn default() -> Self {
        Self {
            max_entries: 512,
            max_bytes: 512 * 1024,
            max_sneakernet_bundles: 64,
            max_sneakernet_bytes: 4 * 1024 * 1024,
        }
    }
}

/// Stored custody record: parcel plus virtual receive time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustodyRecord {
    /// Stored parcel.
    pub parcel: Parcel,
    /// Virtual receive time in milliseconds.
    pub received_at_ms: u64,
}

/// Encodes a custody record for redb storage.
///
/// # Errors
///
/// Returns encoding errors if the parcel cannot be encoded.
pub fn encode_custody_record(record: &CustodyRecord) -> Result<Vec<u8>, ParcelError> {
    let parcel_bytes = record
        .parcel
        .encode()
        .map_err(|_| ParcelError::InvalidEncoding("parcel encoding failed"))?;
    let mut out = Vec::new();
    put_u64(&mut out, record.received_at_ms);
    put_bytes(&mut out, &parcel_bytes)
        .map_err(|_| ParcelError::InvalidEncoding("custody record too large"))?;
    Ok(out)
}

/// Decodes a custody record strictly.
///
/// # Errors
///
/// Returns encoding errors for malformed or oversized records.
pub fn decode_custody_record(bytes: &[u8]) -> Result<CustodyRecord, ParcelError> {
    if bytes.len() > MAX_RECORD_BYTES {
        return Err(ParcelError::InvalidEncoding("stored record too large"));
    }
    let mut reader = WireReader::new(bytes);
    let received_at_ms = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated receive time"))?;
    let parcel_bytes = reader
        .bytes()
        .map_err(|_| ParcelError::InvalidEncoding("truncated parcel field"))?;
    reader
        .finish()
        .map_err(|_| ParcelError::InvalidEncoding("trailing custody record bytes"))?;
    let parcel = Parcel::decode(&parcel_bytes)
        .map_err(|_| ParcelError::InvalidEncoding("invalid stored parcel"))?;
    Ok(CustodyRecord {
        parcel,
        received_at_ms,
    })
}

/// Current storage accounting snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Accounting {
    /// Number of custody records.
    pub entries: usize,
    /// Sum of custody record bytes.
    pub total_bytes: usize,
    /// Number of sneakernet bundles.
    pub sneakernet_bundles: usize,
    /// Sum of sneakernet bundle bytes.
    pub sneakernet_bytes: usize,
    /// Active quota configuration.
    pub config: ParcelStoreConfig,
}

/// Result of garbage collection / quota eviction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GcReport {
    /// Expired entries removed.
    pub removed_expired: usize,
    /// Non-expired entries evicted to satisfy quotas.
    pub removed_evicted: usize,
    /// Bytes reclaimed by GC.
    pub reclaimed_bytes: usize,
    /// Remaining entries after GC.
    pub remaining_entries: usize,
}

/// Internal persisted accounting counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct AccountingRow {
    /// Number of custody records.
    entries: u64,
    /// Sum of custody record bytes.
    total_bytes: u64,
    /// Number of sneakernet bundles.
    sneakernet_bundles: u64,
    /// Sum of sneakernet bundle bytes.
    sneakernet_bytes: u64,
}

/// Decoded schedule index entry with its raw key bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ScheduleIndexEntry {
    /// Raw schedule index key bytes.
    key: [u8; SCHEDULE_KEY_LEN],
    /// Message identifier embedded in the key.
    message_id: MessageId,
    /// Expiry timestamp embedded in the key.
    expiry_ms: u64,
}

/// Expired custody record candidate examined during GC.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ExpiredCandidate {
    /// Message identifier of the expired record.
    message_id: MessageId,
    /// Raw schedule index key for removing this record from the index.
    schedule_key: [u8; SCHEDULE_KEY_LEN],
    /// Stored record byte length.
    size: usize,
}

/// Live custody record candidate examined during GC eviction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LiveCandidate {
    /// Eviction ordering key (lowest priority and oldest receive time first).
    eviction_key: (u8, u64, u64),
    /// Raw schedule index key for removing this record from the index.
    schedule_key: [u8; SCHEDULE_KEY_LEN],
    /// Message identifier of the live record.
    message_id: MessageId,
    /// Stored record byte length.
    size: usize,
}

/// Durable custody store backed by a single redb database file.
#[derive(Debug)]
pub struct DurableCustodyStore {
    /// Underlying redb database.
    database: Database,
    /// Quota configuration.
    config: ParcelStoreConfig,
}

impl DurableCustodyStore {
    /// Opens or creates a custody store at `path` and initializes tables.
    ///
    /// # Errors
    ///
    /// Returns backend errors if the database cannot be opened or initialized.
    pub fn open(path: &Path, config: ParcelStoreConfig) -> Result<Self, ParcelError> {
        let database = Database::create(path)
            .map_err(|_| ParcelError::Backend("cannot open custody database"))?;
        let write_txn = database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin init transaction"))?;
        let needs_rebuild = {
            let parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let _sequences = write_txn
                .open_table(SEQUENCE_TABLE)
                .map_err(backend_error)?;
            let sneakernet = write_txn
                .open_table(SNEAKERNET_TABLE)
                .map_err(backend_error)?;
            let schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let parcels_len = parcels.len().map_err(backend_error)?;
            let sneakernet_len = sneakernet.len().map_err(backend_error)?;
            let schedule_len = schedule.len().map_err(backend_error)?;
            let accounting_row = metadata
                .get(METADATA_KEY)
                .map_err(backend_error)?
                .and_then(|guard| decode_accounting_row(guard.value()).ok());
            accounting_row.is_none_or(|row| {
                row.entries != parcels_len
                    || row.sneakernet_bundles != sneakernet_len
                    || schedule_len != parcels_len
            })
        };
        if needs_rebuild {
            rebuild_derived_tables(&write_txn)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit init transaction"))?;
        Ok(Self { database, config })
    }

    /// Returns the quota configuration.
    #[must_use]
    pub const fn config(&self) -> ParcelStoreConfig {
        self.config
    }

    /// Updates the active quota configuration; callers run GC to enforce tighter limits.
    ///
    /// # Errors
    ///
    /// Returns [`ParcelError::InvalidConfig`] for zero limits.
    pub const fn set_config(&mut self, config: ParcelStoreConfig) -> Result<(), ParcelError> {
        if config.max_entries == 0
            || config.max_bytes == 0
            || config.max_sneakernet_bundles == 0
            || config.max_sneakernet_bytes == 0
        {
            return Err(ParcelError::InvalidConfig("store quotas must be non-zero"));
        }
        self.config = config;
        Ok(())
    }

    /// Lists all custody records in deterministic key order.
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn list_records(&self) -> Result<Vec<CustodyRecord>, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin custody list"))?;
        let parcels = read_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
        let mut records = Vec::new();
        for entry in parcels.iter().map_err(backend_error)? {
            let (_key, value) = entry.map_err(backend_error)?;
            records.push(decode_custody_record(value.value())?);
        }
        Ok(records)
    }

    /// Returns the current accounting snapshot.
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn accounting(&self) -> Result<Accounting, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin read transaction"))?;
        let metadata = read_txn.open_table(METADATA_TABLE).map_err(backend_error)?;
        let row = load_accounting_row(&metadata)?;
        Ok(Accounting {
            entries: to_usize(row.entries),
            total_bytes: to_usize(row.total_bytes),
            sneakernet_bundles: to_usize(row.sneakernet_bundles),
            sneakernet_bytes: to_usize(row.sneakernet_bytes),
            config: self.config,
        })
    }

    /// Enqueues a parcel atomically, enforcing dedupe, sequence window, and
    /// quotas and persisting the updated sequence vector.
    ///
    /// # Errors
    ///
    /// Returns policy, sequence, quota, encoding, or backend errors.
    pub fn enqueue(&mut self, parcel: Parcel, now_ms: u64) -> Result<(), ParcelError> {
        if parcel.envelope.expiry_ms <= now_ms {
            return Err(ParcelError::PolicyRejected("parcel already expired"));
        }
        let record = CustodyRecord {
            parcel,
            received_at_ms: now_ms,
        };
        let encoded_record = encode_custody_record(&record)?;
        let message_id = record.parcel.envelope.message_id;
        let source = record.parcel.envelope.source;
        let sequence = record.parcel.envelope.sequence;
        let schedule_key = schedule_key_bytes(&record);
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin enqueue transaction"))?;
        {
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            if parcels
                .get(message_id.as_bytes().as_slice())
                .map_err(backend_error)?
                .is_some()
            {
                return Err(ParcelError::SequenceRejected("duplicate message id"));
            }
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let mut accounting = load_accounting_row(&metadata)?;
            let entries = to_usize(accounting.entries);
            let total_bytes = to_usize(accounting.total_bytes);
            if entries >= self.config.max_entries
                || total_bytes.saturating_add(encoded_record.len()) > self.config.max_bytes
            {
                return Err(ParcelError::QuotaExceeded);
            }
            let mut sequences = write_txn
                .open_table(SEQUENCE_TABLE)
                .map_err(backend_error)?;
            let mut vector = match sequences.get(SEQUENCE_VECTOR_KEY).map_err(backend_error)? {
                Some(guard) => SequenceVector::decode(guard.value())
                    .map_err(|_| ParcelError::InvalidEncoding("invalid stored sequence vector"))?,
                None => SequenceVector::new(),
            };
            vector
                .observe(source, sequence)
                .map_err(|_| ParcelError::SequenceRejected("sequence rejected by window"))?;
            let vector_bytes = vector
                .encode()
                .map_err(|_| ParcelError::InvalidEncoding("sequence vector encode failed"))?;
            let _replaced_vector = sequences
                .insert(SEQUENCE_VECTOR_KEY, vector_bytes.as_slice())
                .map_err(backend_error)?;
            let _replaced = parcels
                .insert(message_id.as_bytes().as_slice(), encoded_record.as_slice())
                .map_err(backend_error)?;
            let mut schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let _inserted_index = schedule
                .insert(schedule_key.as_slice(), EMPTY_SCHEDULE_VALUE)
                .map_err(backend_error)?;
            accounting.entries = accounting.entries.saturating_add(1);
            accounting.total_bytes = accounting
                .total_bytes
                .saturating_add(to_u64(encoded_record.len()));
            write_accounting_row(&mut metadata, &accounting)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit enqueue transaction"))
    }

    /// Returns the next due record (TTL/priority ordering) without removing it.
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn peek_due(&self, now_ms: u64) -> Result<Option<CustodyRecord>, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin read transaction"))?;
        let schedule = read_txn.open_table(SCHEDULE_TABLE).map_err(backend_error)?;
        let parcels = read_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
        let Some(entry) = first_due_index_entry(&schedule, now_ms)? else {
            return Ok(None);
        };
        let stored = parcels
            .get(entry.message_id.as_bytes().as_slice())
            .map_err(backend_error)?
            .ok_or(ParcelError::Backend(
                "schedule index points to missing custody record",
            ))?;
        Ok(Some(decode_custody_record(stored.value())?))
    }

    /// Removes and returns the next due record (TTL/priority ordering).
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn dequeue_next(&mut self, now_ms: u64) -> Result<Option<CustodyRecord>, ParcelError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin dequeue transaction"))?;
        let selected = {
            let mut schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            if let Some(entry) = first_due_index_entry(&schedule, now_ms)? {
                let (record, record_size) = match parcels
                    .remove(entry.message_id.as_bytes().as_slice())
                    .map_err(backend_error)?
                {
                    Some(guard) => {
                        let record_size = guard.value().len();
                        let record = decode_custody_record(guard.value())?;
                        (record, record_size)
                    }
                    None => {
                        return Err(ParcelError::Backend(
                            "schedule index points to missing custody record",
                        ));
                    }
                };
                let _removed_index = schedule
                    .remove(entry.key.as_slice())
                    .map_err(backend_error)?;
                let mut accounting = load_accounting_row(&metadata)?;
                accounting.entries = accounting.entries.saturating_sub(1);
                accounting.total_bytes = accounting.total_bytes.saturating_sub(to_u64(record_size));
                write_accounting_row(&mut metadata, &accounting)?;
                Some(record)
            } else {
                None
            }
        };
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit dequeue transaction"))?;
        Ok(selected)
    }

    /// Removes a custody record by message id.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn ack(&mut self, message_id: &MessageId) -> Result<bool, ParcelError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin ack transaction"))?;
        let removed = {
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let mut schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let removed_record = parcels
                .remove(message_id.as_bytes().as_slice())
                .map_err(backend_error)?;
            if let Some(guard) = removed_record {
                let record_size = guard.value().len();
                let record = decode_custody_record(guard.value())?;
                let schedule_key = schedule_key_bytes(&record);
                let _removed_index = schedule
                    .remove(schedule_key.as_slice())
                    .map_err(backend_error)?;
                let mut accounting = load_accounting_row(&metadata)?;
                accounting.entries = accounting.entries.saturating_sub(1);
                accounting.total_bytes = accounting.total_bytes.saturating_sub(to_u64(record_size));
                write_accounting_row(&mut metadata, &accounting)?;
                true
            } else {
                false
            }
        };
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit ack transaction"))?;
        Ok(removed)
    }

    /// Removes expired custody records atomically.
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn expire(&mut self, now_ms: u64) -> Result<Vec<MessageId>, ParcelError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin expire transaction"))?;
        let mut removed_ids = Vec::new();
        {
            let mut schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let mut expired = Vec::new();
            for entry in schedule.iter().map_err(backend_error)? {
                let (key, _value) = entry.map_err(backend_error)?;
                let parsed = decode_schedule_key(key.value())?;
                if parsed.expiry_ms <= now_ms {
                    expired.push(parsed);
                }
            }
            expired.sort_by_key(|entry| entry.message_id);
            let mut removed_entries = 0_usize;
            let mut removed_bytes = 0_usize;
            for entry in expired {
                let _removed_index = schedule
                    .remove(entry.key.as_slice())
                    .map_err(backend_error)?;
                let removed = parcels
                    .remove(entry.message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                if let Some(guard) = removed {
                    removed_entries = removed_entries.saturating_add(1);
                    removed_bytes = removed_bytes.saturating_add(guard.value().len());
                    removed_ids.push(entry.message_id);
                }
            }
            if removed_entries > 0 {
                let mut accounting = load_accounting_row(&metadata)?;
                accounting.entries = accounting.entries.saturating_sub(to_u64(removed_entries));
                accounting.total_bytes =
                    accounting.total_bytes.saturating_sub(to_u64(removed_bytes));
                write_accounting_row(&mut metadata, &accounting)?;
            }
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit expire transaction"))?;
        Ok(removed_ids)
    }

    /// Runs expiration and quota eviction (lowest priority/oldest first) atomically.
    ///
    /// # Errors
    ///
    /// Returns backend or encoding errors.
    pub fn gc(&mut self, now_ms: u64) -> Result<GcReport, ParcelError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin GC transaction"))?;
        let mut report = GcReport::default();
        {
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let mut schedule = write_txn
                .open_table(SCHEDULE_TABLE)
                .map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let mut live = Vec::new();
            let mut expired = Vec::new();
            for entry in parcels.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                let size = value.value().len();
                let record = decode_custody_record(value.value())?;
                let schedule_key = schedule_key_bytes(&record);
                if record.parcel.envelope.expiry_ms <= now_ms {
                    expired.push(ExpiredCandidate {
                        message_id: record.parcel.envelope.message_id,
                        schedule_key,
                        size,
                    });
                } else {
                    live.push(LiveCandidate {
                        eviction_key: eviction_key(&record),
                        schedule_key,
                        message_id: record.parcel.envelope.message_id,
                        size,
                    });
                }
            }
            for candidate in expired {
                let _removed = parcels
                    .remove(candidate.message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                let _removed_index = schedule
                    .remove(candidate.schedule_key.as_slice())
                    .map_err(backend_error)?;
                report.removed_expired = report.removed_expired.saturating_add(1);
                report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(candidate.size);
            }
            live.sort_by_key(|entry| entry.eviction_key);
            let mut count = live.len();
            let mut bytes = live
                .iter()
                .fold(0_usize, |sum, entry| sum.saturating_add(entry.size));
            for candidate in live {
                if count <= self.config.max_entries && bytes <= self.config.max_bytes {
                    break;
                }
                let _removed = parcels
                    .remove(candidate.message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                let _removed_index = schedule
                    .remove(candidate.schedule_key.as_slice())
                    .map_err(backend_error)?;
                report.removed_evicted = report.removed_evicted.saturating_add(1);
                report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(candidate.size);
                count = count.saturating_sub(1);
                bytes = bytes.saturating_sub(candidate.size);
            }
            report.remaining_entries = count;
            let mut accounting = load_accounting_row(&metadata)?;
            accounting.entries = to_u64(count);
            accounting.total_bytes = to_u64(bytes);
            write_accounting_row(&mut metadata, &accounting)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit GC transaction"))?;
        Ok(report)
    }

    /// Persists a full per-source sequence vector atomically.
    ///
    /// # Errors
    ///
    /// Returns encoding or backend errors.
    pub fn store_sequence_vector(&mut self, vector: &SequenceVector) -> Result<(), ParcelError> {
        let encoded = vector
            .encode()
            .map_err(|_| ParcelError::InvalidEncoding("sequence vector encode failed"))?;
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin sequence transaction"))?;
        {
            let mut sequences = write_txn
                .open_table(SEQUENCE_TABLE)
                .map_err(backend_error)?;
            let _replaced = sequences
                .insert(SEQUENCE_VECTOR_KEY, encoded.as_slice())
                .map_err(backend_error)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit sequence transaction"))
    }

    /// Loads the persisted sequence vector, or returns an empty vector.
    ///
    /// # Errors
    ///
    /// Returns encoding or backend errors.
    pub fn load_sequence_vector(&self) -> Result<SequenceVector, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin sequence read"))?;
        let sequences = read_txn.open_table(SEQUENCE_TABLE).map_err(backend_error)?;
        sequences
            .get(SEQUENCE_VECTOR_KEY)
            .map_err(backend_error)?
            .map_or_else(
                || Ok(SequenceVector::new()),
                |guard| {
                    SequenceVector::decode(guard.value())
                        .map_err(|_| ParcelError::InvalidEncoding("invalid sequence vector"))
                },
            )
    }

    /// Stores a sneakernet bundle atomically, enforcing bundle quotas.
    ///
    /// # Errors
    ///
    /// Returns quota or backend errors.
    pub fn store_sneakernet_bundle(
        &mut self,
        bundle_id: [u8; 16],
        bundle: &[u8],
    ) -> Result<(), ParcelError> {
        if bundle.is_empty() {
            return Err(ParcelError::InvalidConfig(
                "sneakernet bundle must be non-empty",
            ));
        }
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin bundle transaction"))?;
        {
            let mut bundles = write_txn
                .open_table(SNEAKERNET_TABLE)
                .map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let existing_len = bundles
                .get(bundle_id.as_slice())
                .map_err(backend_error)?
                .map(|guard| guard.value().len());
            let mut accounting = load_accounting_row(&metadata)?;
            let mut count = to_usize(accounting.sneakernet_bundles);
            let mut bytes = to_usize(accounting.sneakernet_bytes);
            if let Some(old_len) = existing_len {
                count = count.saturating_sub(1);
                bytes = bytes.saturating_sub(old_len);
            }
            let new_count = count.saturating_add(1);
            let new_bytes = bytes.saturating_add(bundle.len());
            if new_count > self.config.max_sneakernet_bundles
                || new_bytes > self.config.max_sneakernet_bytes
            {
                return Err(ParcelError::QuotaExceeded);
            }
            let _replaced = bundles
                .insert(bundle_id.as_slice(), bundle)
                .map_err(backend_error)?;
            accounting.sneakernet_bundles = to_u64(new_count);
            accounting.sneakernet_bytes = to_u64(new_bytes);
            write_accounting_row(&mut metadata, &accounting)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit bundle transaction"))
    }

    /// Loads a sneakernet bundle by id.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn load_sneakernet_bundle(
        &self,
        bundle_id: &[u8; 16],
    ) -> Result<Option<Vec<u8>>, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin bundle read"))?;
        let bundles = read_txn
            .open_table(SNEAKERNET_TABLE)
            .map_err(backend_error)?;
        let value = bundles
            .get(bundle_id.as_slice())
            .map_err(backend_error)?
            .map(|guard| guard.value().to_vec());
        Ok(value)
    }

    /// Lists sneakernet bundle ids and byte sizes deterministically.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn list_sneakernet_bundles(&self) -> Result<Vec<([u8; 16], usize)>, ParcelError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| ParcelError::Backend("cannot begin bundle list"))?;
        let bundles = read_txn
            .open_table(SNEAKERNET_TABLE)
            .map_err(backend_error)?;
        let mut list = Vec::new();
        for entry in bundles.iter().map_err(backend_error)? {
            let (key, value) = entry.map_err(backend_error)?;
            let id: [u8; 16] = key
                .value()
                .try_into()
                .map_err(|_| ParcelError::InvalidEncoding("invalid bundle key length"))?;
            list.push((id, value.value().len()));
        }
        Ok(list)
    }

    /// Replaces the complete set of stored sneakernet bundles atomically.
    ///
    /// # Errors
    ///
    /// Returns quota, encoding, or backend errors.
    pub fn replace_sneakernet_bundles(
        &mut self,
        bundles: &[([u8; 16], Vec<u8>)],
    ) -> Result<(), ParcelError> {
        if bundles.len() > self.config.max_sneakernet_bundles {
            return Err(ParcelError::QuotaExceeded);
        }
        let total_bytes = bundles
            .iter()
            .fold(0_usize, |sum, (_, bytes)| sum.saturating_add(bytes.len()));
        if total_bytes > self.config.max_sneakernet_bytes
            || bundles.iter().any(|(_, bytes)| bytes.is_empty())
        {
            return Err(ParcelError::QuotaExceeded);
        }
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin bundle replace"))?;
        {
            let mut table = write_txn
                .open_table(SNEAKERNET_TABLE)
                .map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let mut stale = Vec::new();
            for entry in table.iter().map_err(backend_error)? {
                let (key, _value) = entry.map_err(backend_error)?;
                stale.push(key.value().to_vec());
            }
            for key in stale {
                let _removed = table.remove(key.as_slice()).map_err(backend_error)?;
            }
            for (id, bytes) in bundles {
                let _inserted = table
                    .insert(id.as_slice(), bytes.as_slice())
                    .map_err(backend_error)?;
            }
            let mut count = 0_usize;
            let mut stored_bytes = 0_usize;
            for entry in table.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                count = count.saturating_add(1);
                stored_bytes = stored_bytes.saturating_add(value.value().len());
            }
            let mut accounting = load_accounting_row(&metadata)?;
            accounting.sneakernet_bundles = to_u64(count);
            accounting.sneakernet_bytes = to_u64(stored_bytes);
            write_accounting_row(&mut metadata, &accounting)?;
        }
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit bundle replace"))
    }

    /// Removes a sneakernet bundle by id.
    ///
    /// # Errors
    ///
    /// Returns backend errors.
    pub fn remove_sneakernet_bundle(&mut self, bundle_id: &[u8; 16]) -> Result<bool, ParcelError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| ParcelError::Backend("cannot begin bundle remove"))?;
        let removed = {
            let mut bundles = write_txn
                .open_table(SNEAKERNET_TABLE)
                .map_err(backend_error)?;
            let mut metadata = write_txn
                .open_table(METADATA_TABLE)
                .map_err(backend_error)?;
            let removed_size = bundles
                .remove(bundle_id.as_slice())
                .map_err(backend_error)?
                .map(|guard| guard.value().len());
            if let Some(size) = removed_size {
                let mut accounting = load_accounting_row(&metadata)?;
                accounting.sneakernet_bundles = accounting.sneakernet_bundles.saturating_sub(1);
                accounting.sneakernet_bytes =
                    accounting.sneakernet_bytes.saturating_sub(to_u64(size));
                write_accounting_row(&mut metadata, &accounting)?;
                true
            } else {
                false
            }
        };
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit bundle remove"))?;
        Ok(removed)
    }
}

/// Converts a `usize` to `u64`, saturating if the platform exceeds `u64`.
fn to_u64(value: usize) -> u64 {
    u64::try_from(value).unwrap_or(u64::MAX)
}

/// Converts a `u64` to `usize`, saturating if the platform is narrower.
fn to_usize(value: u64) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// Encodes the accounting metadata row canonically.
fn encode_accounting_row(row: &AccountingRow) -> Vec<u8> {
    let mut out = Vec::with_capacity(ACCOUNTING_ROW_LEN);
    put_u64(&mut out, ACCOUNTING_ROW_VERSION);
    put_u64(&mut out, row.entries);
    put_u64(&mut out, row.total_bytes);
    put_u64(&mut out, row.sneakernet_bundles);
    put_u64(&mut out, row.sneakernet_bytes);
    out
}

/// Decodes the accounting metadata row strictly.
fn decode_accounting_row(bytes: &[u8]) -> Result<AccountingRow, ParcelError> {
    let mut reader = WireReader::new(bytes);
    let version = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated accounting metadata"))?;
    if version != ACCOUNTING_ROW_VERSION {
        return Err(ParcelError::InvalidEncoding(
            "unsupported accounting metadata version",
        ));
    }
    let entries = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated accounting metadata"))?;
    let total_bytes = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated accounting metadata"))?;
    let sneakernet_bundles = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated accounting metadata"))?;
    let sneakernet_bytes = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated accounting metadata"))?;
    reader
        .finish()
        .map_err(|_| ParcelError::InvalidEncoding("trailing accounting metadata bytes"))?;
    Ok(AccountingRow {
        entries,
        total_bytes,
        sneakernet_bundles,
        sneakernet_bytes,
    })
}

/// Loads the accounting metadata row from an open metadata table.
fn load_accounting_row<T>(metadata: &T) -> Result<AccountingRow, ParcelError>
where
    T: ReadableTable<&'static [u8], &'static [u8]>,
{
    let guard = metadata
        .get(METADATA_KEY)
        .map_err(backend_error)?
        .ok_or(ParcelError::Backend("missing custody accounting metadata"))?;
    decode_accounting_row(guard.value())
}

/// Writes the accounting metadata row into an open metadata table.
fn write_accounting_row(
    metadata: &mut Table<'_, &'static [u8], &'static [u8]>,
    row: &AccountingRow,
) -> Result<(), ParcelError> {
    let encoded = encode_accounting_row(row);
    let _replaced = metadata
        .insert(METADATA_KEY, encoded.as_slice())
        .map_err(backend_error)?;
    Ok(())
}

/// Rebuilds the schedule index and accounting metadata from canonical tables.
fn rebuild_derived_tables(write_txn: &WriteTransaction) -> Result<(), ParcelError> {
    let mut row = AccountingRow::default();
    {
        let mut schedule = write_txn
            .open_table(SCHEDULE_TABLE)
            .map_err(backend_error)?;
        let mut stale = Vec::new();
        for entry in schedule.iter().map_err(backend_error)? {
            let (key, _value) = entry.map_err(backend_error)?;
            stale.push(key.value().to_vec());
        }
        for key in stale {
            let _removed = schedule.remove(key.as_slice()).map_err(backend_error)?;
        }
        {
            let parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            for entry in parcels.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                let record = decode_custody_record(value.value())?;
                let schedule_key = schedule_key_bytes(&record);
                let _inserted = schedule
                    .insert(schedule_key.as_slice(), EMPTY_SCHEDULE_VALUE)
                    .map_err(backend_error)?;
                row.entries = row.entries.saturating_add(1);
                row.total_bytes = row.total_bytes.saturating_add(to_u64(value.value().len()));
            }
        }
    }
    {
        let sneakernet = write_txn
            .open_table(SNEAKERNET_TABLE)
            .map_err(backend_error)?;
        for entry in sneakernet.iter().map_err(backend_error)? {
            let (_key, value) = entry.map_err(backend_error)?;
            row.sneakernet_bundles = row.sneakernet_bundles.saturating_add(1);
            row.sneakernet_bytes = row
                .sneakernet_bytes
                .saturating_add(to_u64(value.value().len()));
        }
    }
    let mut metadata = write_txn
        .open_table(METADATA_TABLE)
        .map_err(backend_error)?;
    write_accounting_row(&mut metadata, &row)
}

/// Builds the deterministic TTL/priority schedule index key for a record.
fn schedule_key_bytes(record: &CustodyRecord) -> [u8; SCHEDULE_KEY_LEN] {
    let envelope = &record.parcel.envelope;
    let mut key = [0_u8; SCHEDULE_KEY_LEN];
    key[0] = u8::MAX.saturating_sub(envelope.priority.to_u8());
    key[1..9].copy_from_slice(&envelope.expiry_ms.to_be_bytes());
    key[9..17].copy_from_slice(&envelope.sequence.to_be_bytes());
    key[17..33].copy_from_slice(envelope.message_id.as_bytes());
    key
}

/// Decodes a schedule index key strictly.
fn decode_schedule_key(bytes: &[u8]) -> Result<ScheduleIndexEntry, ParcelError> {
    let key: [u8; SCHEDULE_KEY_LEN] = bytes
        .try_into()
        .map_err(|_| ParcelError::InvalidEncoding("invalid schedule index key length"))?;
    let mut reader = WireReader::new(bytes);
    let _priority_order = reader
        .u8()
        .map_err(|_| ParcelError::InvalidEncoding("truncated schedule index key"))?;
    let expiry_ms = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated schedule index key"))?;
    let _sequence = reader
        .u64()
        .map_err(|_| ParcelError::InvalidEncoding("truncated schedule index key"))?;
    let id_bytes: [u8; MESSAGE_ID_LEN] = reader
        .take(MESSAGE_ID_LEN)
        .map_err(|_| ParcelError::InvalidEncoding("truncated schedule index key"))?
        .try_into()
        .map_err(|_| ParcelError::InvalidEncoding("invalid schedule message id"))?;
    reader
        .finish()
        .map_err(|_| ParcelError::InvalidEncoding("trailing schedule index key bytes"))?;
    Ok(ScheduleIndexEntry {
        key,
        message_id: MessageId::from_bytes(id_bytes),
        expiry_ms,
    })
}

/// Returns the first unexpired schedule index entry in due order.
fn first_due_index_entry<T>(
    schedule: &T,
    now_ms: u64,
) -> Result<Option<ScheduleIndexEntry>, ParcelError>
where
    T: ReadableTable<&'static [u8], &'static [u8]>,
{
    for entry in schedule.iter().map_err(backend_error)? {
        let (key, _value) = entry.map_err(backend_error)?;
        let parsed = decode_schedule_key(key.value())?;
        if parsed.expiry_ms > now_ms {
            return Ok(Some(parsed));
        }
    }
    Ok(None)
}

/// Eviction ordering key: lowest priority and oldest receive time first.
const fn eviction_key(record: &CustodyRecord) -> (u8, u64, u64) {
    (
        record.parcel.envelope.priority.to_u8(),
        record.received_at_ms,
        record.parcel.envelope.sequence,
    )
}

/// Maps any redb backend error to a static storage error.
fn backend_error<E>(_error: E) -> ParcelError {
    ParcelError::Backend("redb storage error")
}
