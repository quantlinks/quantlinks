// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regression tests for net-parcel metadata accounting and schedule indexing:
//! legacy redb schema migration, tie-break ordering, and atomic accounting.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise legacy redb fixtures, tie ordering, and accounting"
)]

use net_constrained::{Handle, MessageId, Parcel, ParcelEnvelope, ParcelPriority};
use net_parcel::{CustodyRecord, DurableCustodyStore, ParcelStoreConfig, encode_custody_record};
use redb::{Database, TableDefinition};

const PARCELS_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("custody_parcels");
const SEQUENCE_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("sequence_vectors");
const SNEAKERNET_TABLE: TableDefinition<'_, &[u8], &[u8]> =
    TableDefinition::new("sneakernet_bundles");

const fn handle(seed: u8) -> Handle {
    Handle::from_bytes([seed; 8])
}

fn parcel_with(
    seed: u8,
    source_seed: u8,
    sequence: u64,
    priority: ParcelPriority,
    expiry_ms: u64,
) -> Parcel {
    Parcel {
        envelope: ParcelEnvelope {
            message_id: MessageId::derive("store-index-test", &[seed]).unwrap(),
            source: handle(source_seed),
            destination: handle(99),
            expiry_ms,
            priority,
            custody: true,
            sequence,
        },
        payload: vec![seed; 24],
    }
}

fn parcel(seed: u8, sequence: u64, priority: ParcelPriority, expiry_ms: u64) -> Parcel {
    parcel_with(seed, 1, sequence, priority, expiry_ms)
}

#[test]
fn legacy_schema_migrates_metadata_and_schedule_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("legacy.redb");
    let normal = parcel(1, 1, ParcelPriority::Normal, 100_000);
    let emergency = parcel(2, 2, ParcelPriority::Emergency, 50_000);
    let expired = parcel(3, 3, ParcelPriority::High, 500);
    let records = [
        CustodyRecord {
            parcel: normal.clone(),
            received_at_ms: 10,
        },
        CustodyRecord {
            parcel: emergency.clone(),
            received_at_ms: 20,
        },
        CustodyRecord {
            parcel: expired.clone(),
            received_at_ms: 30,
        },
    ];
    let mut expected_bytes = 0_usize;
    {
        let database = Database::create(&path).unwrap();
        let write_txn = database.begin_write().unwrap();
        {
            let mut parcels = write_txn.open_table(PARCELS_TABLE).unwrap();
            for record in &records {
                let encoded = encode_custody_record(record).unwrap();
                expected_bytes = expected_bytes.saturating_add(encoded.len());
                parcels
                    .insert(
                        record.parcel.envelope.message_id.as_bytes().as_slice(),
                        encoded.as_slice(),
                    )
                    .unwrap();
            }
            let _sequences = write_txn.open_table(SEQUENCE_TABLE).unwrap();
            let mut sneakernet = write_txn.open_table(SNEAKERNET_TABLE).unwrap();
            sneakernet
                .insert([9_u8; 16].as_slice(), b"bundle".as_slice())
                .unwrap();
        }
        write_txn.commit().unwrap();
    }

    let config = ParcelStoreConfig::new(8, 16_384, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 3);
    assert_eq!(accounting.total_bytes, expected_bytes);
    assert_eq!(accounting.sneakernet_bundles, 1);
    assert_eq!(accounting.sneakernet_bytes, 6);

    assert_eq!(store.peek_due(1_000).unwrap().unwrap().parcel, emergency);
    assert_eq!(
        store.dequeue_next(1_000).unwrap().unwrap().parcel,
        emergency
    );
    let removed = store.expire(1_000).unwrap();
    assert_eq!(removed, vec![expired.envelope.message_id]);
    let remaining_bytes = encode_custody_record(&CustodyRecord {
        parcel: normal.clone(),
        received_at_ms: 10,
    })
    .unwrap()
    .len();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 1);
    assert_eq!(accounting.total_bytes, remaining_bytes);

    drop(store);
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    assert_eq!(store.accounting().unwrap().entries, 1);
    assert_eq!(store.dequeue_next(1_000).unwrap().unwrap().parcel, normal);
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 0);
    assert_eq!(accounting.total_bytes, 0);
    assert_eq!(accounting.sneakernet_bundles, 1);
    assert_eq!(accounting.sneakernet_bytes, 6);
}

#[test]
fn schedule_tie_breaks_by_message_id_and_accounting_tracks_exact_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ties.redb");
    let config = ParcelStoreConfig::new(8, 16_384, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();

    let mut tied = vec![
        parcel(4, 1, ParcelPriority::Normal, 50_000),
        parcel(5, 1, ParcelPriority::Normal, 50_000),
        parcel(6, 1, ParcelPriority::Normal, 50_000),
    ];
    // Distinct sources avoid sequence-window rejection while keeping identical
    // priority/expiry/sequence so message id is the sole tie-breaker.
    tied[0].envelope.source = handle(11);
    tied[1].envelope.source = handle(12);
    tied[2].envelope.source = handle(13);
    tied.sort_by_key(|item| item.envelope.message_id);
    let mut expected_bytes = 0_usize;
    for item in &tied {
        expected_bytes = expected_bytes.saturating_add(
            encode_custody_record(&CustodyRecord {
                parcel: item.clone(),
                received_at_ms: 77,
            })
            .unwrap()
            .len(),
        );
        store.enqueue(item.clone(), 77).unwrap();
    }
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 3);
    assert_eq!(accounting.total_bytes, expected_bytes);

    assert_eq!(store.peek_due(100).unwrap().unwrap().parcel, tied[0]);
    assert_eq!(store.dequeue_next(100).unwrap().unwrap().parcel, tied[0]);
    assert_eq!(store.peek_due(100).unwrap().unwrap().parcel, tied[1]);

    let first_len = encode_custody_record(&CustodyRecord {
        parcel: tied[0].clone(),
        received_at_ms: 77,
    })
    .unwrap()
    .len();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 2);
    assert_eq!(accounting.total_bytes, expected_bytes - first_len);

    assert!(store.ack(&tied[1].envelope.message_id).unwrap());
    let second_len = encode_custody_record(&CustodyRecord {
        parcel: tied[1].clone(),
        received_at_ms: 77,
    })
    .unwrap()
    .len();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 1);
    assert_eq!(
        accounting.total_bytes,
        expected_bytes - first_len - second_len
    );

    store
        .store_sneakernet_bundle([1_u8; 16], &[1_u8; 10])
        .unwrap();
    store
        .store_sneakernet_bundle([2_u8; 16], &[2_u8; 20])
        .unwrap();
    assert_eq!(
        store
            .replace_sneakernet_bundles(&[([3_u8; 16], vec![3_u8; 7])])
            .unwrap(),
        ()
    );
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.sneakernet_bundles, 1);
    assert_eq!(accounting.sneakernet_bytes, 7);
    assert!(store.remove_sneakernet_bundle(&[3_u8; 16]).unwrap());
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.sneakernet_bundles, 0);
    assert_eq!(accounting.sneakernet_bytes, 0);
}

#[test]
fn gc_eviction_ties_preserve_message_id_order_and_update_metadata() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gc-ties.redb");
    let config = ParcelStoreConfig::new(8, 16_384, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();

    let mut tied = vec![
        parcel_with(10, 21, 5, ParcelPriority::Bulk, 100_000),
        parcel_with(11, 22, 5, ParcelPriority::Bulk, 100_000),
        parcel_with(12, 23, 5, ParcelPriority::Bulk, 100_000),
    ];
    tied.sort_by_key(|item| item.envelope.message_id);
    for item in &tied {
        store.enqueue(item.clone(), 500).unwrap();
    }
    let tight = ParcelStoreConfig::new(1, 16_384, 4, 4_096).unwrap();
    store.set_config(tight).unwrap();
    let report = store.gc(1_000).unwrap();
    assert_eq!(report.removed_expired, 0);
    assert_eq!(report.removed_evicted, 2);
    assert_eq!(report.remaining_entries, 1);
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 1);
    let last = store.dequeue_next(1_000).unwrap().unwrap();
    assert_eq!(last.parcel, tied[2]);
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 0);
    assert_eq!(accounting.total_bytes, 0);
}
