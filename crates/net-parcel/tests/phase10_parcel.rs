// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 10 durable custody storage tests: crash recovery, TTL/priority
//! scheduling, sequence vector persistence, sneakernet storage, GC/quota
//! accounting, and atomic failure semantics.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise durable custody fixtures and crash-recovery reopens"
)]

use net_constrained::{Handle, MessageId, Parcel, ParcelEnvelope, ParcelPriority, SequenceVector};
use net_parcel::{
    Accounting, CustodyRecord, DurableCustodyStore, ParcelError, ParcelStoreConfig,
    decode_custody_record, encode_custody_record,
};

const fn handle(seed: u8) -> Handle {
    Handle::from_bytes([seed; 8])
}

fn parcel(seed: u8, sequence: u64, priority: ParcelPriority, expiry_ms: u64) -> Parcel {
    Parcel {
        envelope: ParcelEnvelope {
            message_id: MessageId::derive("phase10-parcel", &[seed]).unwrap(),
            source: handle(1),
            destination: handle(2),
            expiry_ms,
            priority,
            custody: true,
            sequence,
        },
        payload: vec![seed; 24],
    }
}

#[test]
fn record_codec_roundtrip_and_malformed_rejection() {
    let record = CustodyRecord {
        parcel: parcel(1, 1, ParcelPriority::Normal, 10_000),
        received_at_ms: 500,
    };
    let encoded = encode_custody_record(&record).unwrap();
    assert_eq!(decode_custody_record(&encoded).unwrap(), record);
    assert!(decode_custody_record(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded;
    trailing.push(0);
    assert!(decode_custody_record(&trailing).is_err());
    assert!(decode_custody_record(&vec![0_u8; 70_000]).is_err());
}

#[test]
fn durable_queue_persists_across_reopen_with_ttl_priority_and_sequence_vector() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("custody.redb");
    let config = ParcelStoreConfig::new(8, 8_192, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    assert_eq!(store.config(), config);
    assert_eq!(
        store.accounting().unwrap(),
        Accounting {
            entries: 0,
            total_bytes: 0,
            sneakernet_bundles: 0,
            sneakernet_bytes: 0,
            config,
        }
    );

    let normal = parcel(1, 1, ParcelPriority::Normal, 100_000);
    let emergency = parcel(2, 2, ParcelPriority::Emergency, 50_000);
    let bulk = parcel(3, 3, ParcelPriority::Bulk, 200_000);
    store.enqueue(normal.clone(), 100).unwrap();
    store.enqueue(emergency.clone(), 101).unwrap();
    store.enqueue(bulk.clone(), 102).unwrap();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 3);
    assert!(accounting.total_bytes > 0);
    assert_eq!(
        store
            .load_sequence_vector()
            .unwrap()
            .window(&handle(1))
            .unwrap()
            .highest(),
        Some(3)
    );
    // Expired parcel is rejected.
    assert_eq!(
        store.enqueue(parcel(4, 4, ParcelPriority::Normal, 150), 200),
        Err(ParcelError::PolicyRejected("parcel already expired"))
    );

    // Simulate process restart: drop and reopen the same redb file.
    drop(store);
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    assert_eq!(store.accounting().unwrap().entries, 3);
    assert_eq!(
        store
            .load_sequence_vector()
            .unwrap()
            .window(&handle(1))
            .unwrap()
            .highest(),
        Some(3)
    );
    assert_eq!(store.peek_due(200).unwrap().unwrap().parcel, emergency);
    let first = store.dequeue_next(200).unwrap().unwrap();
    assert_eq!(first.parcel, emergency);
    assert_eq!(store.accounting().unwrap().entries, 2);
    // Next due: Normal before Bulk by priority (despite Bulk earlier expiry).
    let second = store.dequeue_next(201).unwrap().unwrap();
    assert_eq!(second.parcel, normal);
    // Ack removes bulk.
    assert!(store.ack(&bulk.envelope.message_id).unwrap());
    assert!(!store.ack(&bulk.envelope.message_id).unwrap());
    assert_eq!(store.accounting().unwrap().entries, 0);

    // Atomic failure: duplicate sequence rejection does not persist parcel or
    // advance the stored sequence vector.
    let before = store.load_sequence_vector().unwrap();
    let duplicate_seq = parcel(9, 3, ParcelPriority::High, 300_000);
    // New message id derived from seed 9 differs from bulk id, but sequence 3 is old.
    assert_eq!(duplicate_seq.envelope.sequence, 3);
    let outcome = store.enqueue(duplicate_seq, 300);
    assert_eq!(
        outcome,
        Err(ParcelError::SequenceRejected("sequence rejected by window"))
    );
    assert_eq!(store.accounting().unwrap().entries, 0);
    assert_eq!(
        store.load_sequence_vector().unwrap().source_count(),
        before.source_count()
    );
    assert_eq!(
        store
            .load_sequence_vector()
            .unwrap()
            .window(&handle(1))
            .unwrap()
            .highest(),
        Some(3)
    );

    // Explicit sequence vector persistence.
    let mut vector = SequenceVector::new();
    vector.observe(handle(7), 1).unwrap();
    vector.observe(handle(7), 4).unwrap();
    store.store_sequence_vector(&vector).unwrap();
    drop(store);
    let store = DurableCustodyStore::open(&path, config).unwrap();
    let loaded = store.load_sequence_vector().unwrap();
    assert_eq!(loaded.window(&handle(7)).unwrap().highest(), Some(4));
}

#[test]
fn atomic_duplicate_and_quota_failures_leave_sequence_and_entries_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("quota.redb");
    let config = ParcelStoreConfig::new(1, 4_096, 2, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    let first = parcel(20, 1, ParcelPriority::Normal, 100_000);
    store.enqueue(first.clone(), 1).unwrap();
    // Quota failure with a new sequence must roll back the sequence update.
    let second = parcel(21, 2, ParcelPriority::Normal, 100_000);
    assert_eq!(
        store.enqueue(second.clone(), 2),
        Err(ParcelError::QuotaExceeded)
    );
    assert_eq!(
        store
            .load_sequence_vector()
            .unwrap()
            .window(&handle(1))
            .unwrap()
            .highest(),
        Some(1)
    );
    // Duplicate message id failure also rolls back.
    let mut duplicate = second;
    duplicate.envelope.message_id = first.envelope.message_id;
    duplicate.envelope.sequence = 3;
    assert_eq!(
        store.enqueue(duplicate, 3),
        Err(ParcelError::SequenceRejected("duplicate message id"))
    );
    assert_eq!(
        store
            .load_sequence_vector()
            .unwrap()
            .window(&handle(1))
            .unwrap()
            .highest(),
        Some(1)
    );
    assert_eq!(store.accounting().unwrap().entries, 1);
}

#[test]
fn gc_expires_and_evicts_low_priority_while_accounting_quotas() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gc.redb");
    let config = ParcelStoreConfig::new(8, 16_384, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    let expired = parcel(30, 1, ParcelPriority::Emergency, 500);
    let bulk_old = parcel(31, 2, ParcelPriority::Bulk, 100_000);
    let low = parcel(32, 3, ParcelPriority::Low, 100_000);
    let high = parcel(33, 4, ParcelPriority::High, 100_000);
    store.enqueue(expired, 1).unwrap();
    store.enqueue(bulk_old, 10).unwrap();
    store.enqueue(low, 20).unwrap();
    store.enqueue(high.clone(), 30).unwrap();
    assert_eq!(store.accounting().unwrap().entries, 4);
    let removed_expired = store.expire(1_000).unwrap();
    assert_eq!(
        removed_expired,
        vec![
            parcel(30, 1, ParcelPriority::Emergency, 500)
                .envelope
                .message_id
        ]
    );
    assert_eq!(store.accounting().unwrap().entries, 3);

    // Reopen with tighter quotas to exercise GC eviction (lowest priority and
    // oldest receive time evicted first).
    drop(store);
    let tight = ParcelStoreConfig::new(1, 1_000, 4, 4_096).unwrap();
    let mut store = DurableCustodyStore::open(&path, tight).unwrap();
    let report = store.gc(2_000).unwrap();
    assert_eq!(report.removed_expired, 0);
    assert_eq!(report.removed_evicted, 2);
    assert!(report.reclaimed_bytes > 0);
    assert_eq!(report.remaining_entries, 1);
    assert_eq!(store.accounting().unwrap().entries, 1);
    let remaining = store.dequeue_next(2_000).unwrap().unwrap();
    assert_eq!(remaining.parcel, high);
    assert_eq!(store.accounting().unwrap().entries, 0);

    // Quota exceeded enqueue does not alter accounting.
    store
        .enqueue(parcel(34, 5, ParcelPriority::High, 100_000), 2_001)
        .unwrap();
    assert_eq!(
        store.enqueue(parcel(35, 6, ParcelPriority::High, 100_000), 2_002),
        Err(ParcelError::QuotaExceeded)
    );
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.entries, 1);
    assert!(accounting.total_bytes <= tight.max_bytes);
}

#[test]
fn sneakernet_bundle_storage_quotas_and_removal() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sneakernet.redb");
    let config = ParcelStoreConfig::new(4, 4_096, 2, 128).unwrap();
    let mut store = DurableCustodyStore::open(&path, config).unwrap();
    let id1 = [1_u8; 16];
    let id2 = [2_u8; 16];
    let id3 = [3_u8; 16];
    assert_eq!(
        store.store_sneakernet_bundle(id1, &[]),
        Err(ParcelError::InvalidConfig(
            "sneakernet bundle must be non-empty"
        ))
    );
    store.store_sneakernet_bundle(id1, &[1_u8; 30]).unwrap();
    assert_eq!(
        store.load_sneakernet_bundle(&id1).unwrap(),
        Some(vec![1_u8; 30])
    );
    assert_eq!(store.list_sneakernet_bundles().unwrap(), vec![(id1, 30)]);
    // Replacing same id accounts only the new bytes.
    store.store_sneakernet_bundle(id1, &[2_u8; 40]).unwrap();
    let accounting = store.accounting().unwrap();
    assert_eq!(accounting.sneakernet_bundles, 1);
    assert_eq!(accounting.sneakernet_bytes, 40);
    store.store_sneakernet_bundle(id2, &[3_u8; 80]).unwrap();
    assert_eq!(store.accounting().unwrap().sneakernet_bytes, 120);
    assert_eq!(
        store.store_sneakernet_bundle(id3, &[4_u8; 20]),
        Err(ParcelError::QuotaExceeded)
    );
    assert_eq!(store.load_sneakernet_bundle(&id3).unwrap(), None);
    assert!(store.remove_sneakernet_bundle(&id2).unwrap());
    assert!(!store.remove_sneakernet_bundle(&id2).unwrap());
    assert_eq!(store.list_sneakernet_bundles().unwrap(), vec![(id1, 40)]);
    drop(store);
    let store = DurableCustodyStore::open(&path, config).unwrap();
    assert_eq!(
        store.load_sneakernet_bundle(&id1).unwrap(),
        Some(vec![2_u8; 40])
    );
}
