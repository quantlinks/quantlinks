// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 27 persistent sync room tests: restart reload, peer delta exchange,
//! signed checkpoints, receipt replay, compaction, and tamper rejection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic sync persistence fixtures"
)]

use net_auth::DidKey;
use net_crypto::SignatureKeyPair;
use net_crypto::identity_from_seed;
use net_sync::{
    CrdtBackendKind, DeliveryReceipt, DocumentType, PersistentSyncRoom, SnapshotPolicy,
    SyncDocumentOp, SyncError,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn insert(index: u32, text: &str) -> SyncDocumentOp {
    SyncDocumentOp::InsertText {
        index,
        text: String::from(text),
    }
}

#[test]
fn persistent_room_reloads_documents_log_checkpoints_and_receipts() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("room.bin");
    let author = key(1);
    let recipient = key(2);
    let mut room = PersistentSyncRoom::open(&path, "phase27-room", 11).unwrap();
    room.add_document("doc-1", DocumentType::Structured)
        .unwrap();
    room.apply_local_op("doc-1", insert(0, "hello "), &author)
        .unwrap();
    room.apply_local_op("doc-1", insert(6, "durable"), &author)
        .unwrap();
    assert_eq!(room.document_text("doc-1").unwrap(), "hello durable");
    assert_eq!(room.events().len(), 2);

    let receipt = DeliveryReceipt::sign("phase27-room", "doc-1", &recipient, 1).unwrap();
    assert!(room.record_receipt(&receipt).unwrap());
    assert_eq!(
        room.room().delivered_seq("doc-1", &did(&recipient)),
        Some(1)
    );
    let (_snapshots, checkpoint) = room.checkpoint(&author).unwrap();
    assert_eq!(checkpoint.checkpoint.event_count, 2);
    drop(room);

    let mut reopened = PersistentSyncRoom::open(&path, "phase27-room", 12).unwrap();
    assert_eq!(reopened.document_text("doc-1").unwrap(), "hello durable");
    assert_eq!(reopened.events().len(), 2);
    assert_eq!(
        reopened.room().delivered_seq("doc-1", &did(&recipient)),
        Some(1)
    );
    assert_eq!(reopened.receipts().len(), 1);
    assert_eq!(
        reopened.stored_checkpoint().unwrap().checkpoint.event_count,
        2
    );
    // Applying another operation after reload extends the verified chain.
    reopened
        .apply_local_op("doc-1", insert(13, "!"), &author)
        .unwrap();
    assert_eq!(reopened.document_text("doc-1").unwrap(), "hello durable!");
    assert_eq!(reopened.events().len(), 3);
    assert_eq!(reopened.events()[2].event.seq, 2);
}

#[test]
fn persistent_rooms_exchange_binary_delta_and_compact_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let left_path = dir.path().join("left.bin");
    let right_path = dir.path().join("right.bin");
    let author = key(10);
    let mut left = PersistentSyncRoom::open(&left_path, "shared", 21).unwrap();
    let mut right = PersistentSyncRoom::open(&right_path, "shared", 22).unwrap();
    left.add_document("wiki", DocumentType::WikiPage).unwrap();
    right.add_document("wiki", DocumentType::WikiPage).unwrap();
    left.apply_local_op("wiki", insert(0, "alpha"), &author)
        .unwrap();
    right
        .apply_local_op("wiki", insert(0, "beta"), &author)
        .unwrap();
    let left_sv = left.document_state_vector("wiki").unwrap();
    let right_sv = right.document_state_vector("wiki").unwrap();
    let left_delta = left.delta_message("wiki", &right_sv).unwrap();
    let right_delta = right.delta_message("wiki", &left_sv).unwrap();
    left.apply_delta_message(&right_delta).unwrap();
    right.apply_delta_message(&left_delta).unwrap();
    assert_eq!(
        left.document_text("wiki").unwrap(),
        right.document_text("wiki").unwrap()
    );
    let expected = left.document_text("wiki").unwrap();
    assert_ne!(expected, "");

    let policy = SnapshotPolicy {
        min_events: 1,
        min_documents: 1,
    };
    let compacted = left.maybe_compact(&policy, &author).unwrap().unwrap();
    assert_eq!(compacted.checkpoint.checkpoint.room_id, "shared");
    assert_eq!(compacted.snapshots.len(), 1);
    assert_eq!(compacted.snapshots[0].backend_kind, CrdtBackendKind::Yrs);
    drop(left);
    let reopened = PersistentSyncRoom::open(&left_path, "shared", 23).unwrap();
    assert_eq!(reopened.document_text("wiki").unwrap(), expected);
    assert!(reopened.stored_checkpoint().is_some());
    assert_eq!(reopened.room().room_id(), "shared");
}

#[test]
fn tampered_room_file_and_wrong_room_rejected() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("tamper.bin");
    let author = key(30);
    let mut room = PersistentSyncRoom::open(&path, "tamper-room", 31).unwrap();
    room.add_document("doc", DocumentType::ChatLog).unwrap();
    room.apply_local_op("doc", insert(0, "data"), &author)
        .unwrap();
    drop(room);
    assert!(matches!(
        PersistentSyncRoom::open(&path, "other-room", 32),
        Err(SyncError::InvalidConfig(_))
    ));
    let mut bytes = std::fs::read(&path).unwrap();
    let last = bytes.len().saturating_sub(1);
    bytes[last] ^= 0x01;
    std::fs::write(&path, bytes).unwrap();
    assert!(PersistentSyncRoom::open(&path, "tamper-room", 32).is_err());
}

#[test]
fn e0_batch_from_persistent_room_verifies() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("batch.bin");
    let author = key(40);
    let mut room = PersistentSyncRoom::open(&path, "batch-room", 41).unwrap();
    room.add_document("notes", DocumentType::Structured)
        .unwrap();
    room.apply_local_op("notes", insert(0, "xxx"), &author)
        .unwrap();
    let batch = room.e0_batch(&author).unwrap();
    let encoded = batch.encode().unwrap();
    let decoded = net_sync::E0LogBatch::decode(&encoded).unwrap();
    assert_eq!(decoded.room_id, "batch-room");
    assert_eq!(decoded.events.len(), 1);
    assert!(decoded.checkpoint.is_some());
}
