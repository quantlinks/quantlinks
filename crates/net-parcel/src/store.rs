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

use net_constrained::{MessageId, Parcel, SequenceVector, WireReader, put_bytes, put_u64};
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

use crate::error::ParcelError;

/// Table of custody records keyed by 16-byte message id.
const PARCELS_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("custody_parcels");
/// Table of persisted sequence vectors.
const SEQUENCE_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("sequence_vectors");
/// Table of persisted sneakernet bundles keyed by 16-byte bundle id.
const SNEAKERNET_TABLE: TableDefinition<'_, &[u8], &[u8]> =
    TableDefinition::new("sneakernet_bundles");
/// Key for the canonical sequence vector blob.
const SEQUENCE_VECTOR_KEY: &[u8] = b"main-sequence-vector";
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
        {
            let _parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let _sequences = write_txn
                .open_table(SEQUENCE_TABLE)
                .map_err(backend_error)?;
            let _sneakernet = write_txn
                .open_table(SNEAKERNET_TABLE)
                .map_err(backend_error)?;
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
        let parcels = read_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
        let mut entries = 0_usize;
        let mut total_bytes = 0_usize;
        for entry in parcels.iter().map_err(backend_error)? {
            let (_key, value) = entry.map_err(backend_error)?;
            entries = entries.saturating_add(1);
            total_bytes = total_bytes.saturating_add(value.value().len());
        }
        drop(parcels);
        let sneakernet = read_txn
            .open_table(SNEAKERNET_TABLE)
            .map_err(backend_error)?;
        let mut sneakernet_bundles = 0_usize;
        let mut sneakernet_bytes = 0_usize;
        for entry in sneakernet.iter().map_err(backend_error)? {
            let (_key, value) = entry.map_err(backend_error)?;
            sneakernet_bundles = sneakernet_bundles.saturating_add(1);
            sneakernet_bytes = sneakernet_bytes.saturating_add(value.value().len());
        }
        Ok(Accounting {
            entries,
            total_bytes,
            sneakernet_bundles,
            sneakernet_bytes,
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
            let mut entries = 0_usize;
            let mut total_bytes = 0_usize;
            for entry in parcels.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                entries = entries.saturating_add(1);
                total_bytes = total_bytes.saturating_add(value.value().len());
            }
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
        let parcels = read_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
        select_due_record(&parcels, now_ms)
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
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            if let Some(record) = select_due_record(&parcels, now_ms)? {
                let _removed = parcels
                    .remove(record.parcel.envelope.message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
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
            parcels
                .remove(message_id.as_bytes().as_slice())
                .map_err(backend_error)?
                .is_some()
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
            let mut parcels = write_txn.open_table(PARCELS_TABLE).map_err(backend_error)?;
            let mut expired = Vec::new();
            for entry in parcels.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                let record = decode_custody_record(value.value())?;
                if record.parcel.envelope.expiry_ms <= now_ms {
                    expired.push(record.parcel.envelope.message_id);
                }
            }
            for message_id in expired {
                let _removed = parcels
                    .remove(message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                removed_ids.push(message_id);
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
            let mut live = Vec::new();
            let mut expired = Vec::new();
            for entry in parcels.iter().map_err(backend_error)? {
                let (_key, value) = entry.map_err(backend_error)?;
                let size = value.value().len();
                let record = decode_custody_record(value.value())?;
                if record.parcel.envelope.expiry_ms <= now_ms {
                    expired.push((record.parcel.envelope.message_id, size));
                } else {
                    live.push((
                        eviction_key(&record),
                        record.parcel.envelope.message_id,
                        size,
                    ));
                }
            }
            for (message_id, size) in expired {
                let _removed = parcels
                    .remove(message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                report.removed_expired = report.removed_expired.saturating_add(1);
                report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(size);
            }
            live.sort_by_key(|entry| entry.0);
            let mut count = live.len();
            let mut bytes: usize = live.iter().map(|entry| entry.2).sum();
            for (_key, message_id, size) in live {
                if count <= self.config.max_entries && bytes <= self.config.max_bytes {
                    break;
                }
                let _removed = parcels
                    .remove(message_id.as_bytes().as_slice())
                    .map_err(backend_error)?;
                report.removed_evicted = report.removed_evicted.saturating_add(1);
                report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(size);
                count = count.saturating_sub(1);
                bytes = bytes.saturating_sub(size);
            }
            report.remaining_entries = count;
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
            let existing = bundles.get(bundle_id.as_slice()).map_err(backend_error)?;
            let mut count = 0_usize;
            let mut bytes = 0_usize;
            for entry in bundles.iter().map_err(backend_error)? {
                let (key, value) = entry.map_err(backend_error)?;
                if key.value() == bundle_id.as_slice() {
                    continue;
                }
                count = count.saturating_add(1);
                bytes = bytes.saturating_add(value.value().len());
            }
            drop(existing);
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
            bundles
                .remove(bundle_id.as_slice())
                .map_err(backend_error)?
                .is_some()
        };
        write_txn
            .commit()
            .map_err(|_| ParcelError::Backend("cannot commit bundle remove"))?;
        Ok(removed)
    }
}

/// Selects the next unexpired custody record under TTL/priority ordering.
fn select_due_record<T>(parcels: &T, now_ms: u64) -> Result<Option<CustodyRecord>, ParcelError>
where
    T: ReadableTable<&'static [u8], &'static [u8]>,
{
    let mut best: Option<(ScheduleKey, CustodyRecord)> = None;
    for entry in parcels.iter().map_err(backend_error)? {
        let (_key, value) = entry.map_err(backend_error)?;
        let record = decode_custody_record(value.value())?;
        if record.parcel.envelope.expiry_ms <= now_ms {
            continue;
        }
        let key = schedule_key(&record);
        if best.as_ref().is_none_or(|(current, _)| key < *current) {
            best = Some((key, record));
        }
    }
    Ok(best.map(|(_, record)| record))
}

/// Priority/expiry/sequence ordering key for TTL-priority scheduling.
type ScheduleKey = (core::cmp::Reverse<u8>, u64, u64);

/// Builds the TTL/priority ordering key (highest priority, earliest expiry).
const fn schedule_key(record: &CustodyRecord) -> ScheduleKey {
    let priority = record.parcel.envelope.priority.to_u8();
    (
        core::cmp::Reverse(priority),
        record.parcel.envelope.expiry_ms,
        record.parcel.envelope.sequence,
    )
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
