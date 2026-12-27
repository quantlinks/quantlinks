// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 7 net-sync tests: CRDT convergence, signed logs, projections,
//! delta sync, snapshots/compaction, E0 batches, attachments, and receipts.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::default_trait_access,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic CRDT convergence and sync fixtures"
)]

use core::fmt::Write as _;

use net_auth::DidKey;
use net_blobs::{BlobStore, QuotaConfig};
use net_crypto::SignatureKeyPair;
use net_crypto::identity::identity_from_seed;
use net_envelope::Envelope;
use net_sync::{
    Backend, Checkpoint, CrdtBackend, CrdtBackendKind, DeliveryReceipt, DeltaMessage, DocumentType,
    E0LogBatch, EventLog, RelationalProjection, SignedCheckpoint, SnapshotPolicy, SyncDocumentOp,
    SyncError, SyncEvent, SyncRoom, verify_event_chain,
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

fn ops_for(seed: u64, label: &str) -> Vec<SyncDocumentOp> {
    let mut ops = Vec::new();
    for step in 0..3_u64 {
        let mut text = String::new();
        write!(
            text,
            "{label}{seed}-{}",
            char::from(b'a' + u8::try_from(step).unwrap())
        )
        .unwrap();
        ops.push(insert(0, &text));
    }
    if !seed.is_multiple_of(2) {
        ops.reverse();
    } else if seed.is_multiple_of(3) {
        ops.rotate_left(1);
    }
    ops
}

#[test]
fn crdt_convergence_property_across_backends_and_operation_shuffles() {
    for kind in [
        CrdtBackendKind::Loro,
        CrdtBackendKind::Automerge,
        CrdtBackendKind::Yrs,
    ] {
        let mut base = Backend::new(kind, 7).unwrap();
        let base_snapshot = base.snapshot().unwrap();
        for seed in 0..12_u64 {
            let peer_a = 1_000 + seed.saturating_mul(2);
            let peer_b = peer_a.saturating_add(1);
            let mut left = Backend::from_snapshot_with_peer(kind, &base_snapshot, peer_a).unwrap();
            let mut right = Backend::from_snapshot_with_peer(kind, &base_snapshot, peer_b).unwrap();
            for op in ops_for(seed, "L") {
                left.apply(&op).unwrap();
            }
            for op in ops_for(seed.saturating_add(100), "R") {
                right.apply(&op).unwrap();
            }
            let left_sv = left.state_vector().unwrap();
            let right_sv = right.state_vector().unwrap();
            let left_delta = left.delta_since(&right_sv).unwrap();
            let right_delta = right.delta_since(&left_sv).unwrap();
            left.apply_delta(&right_delta).unwrap();
            right.apply_delta(&left_delta).unwrap();
            let left_text = left.text().unwrap();
            let right_text = right.text().unwrap();
            assert_eq!(
                left_text, right_text,
                "backend {kind:?} seed {seed} diverged"
            );
            assert_ne!(left_text.as_str(), "");

            // Snapshot restore matches converged state.
            let snapshot = left.snapshot().unwrap();
            let restored = Backend::from_snapshot(kind, &snapshot).unwrap();
            assert_eq!(restored.text().unwrap(), left_text);
        }

        // Delete operations converge after a common insert sequence.
        let mut base = Backend::new(kind, 9).unwrap();
        base.apply(&insert(0, "abcdef")).unwrap();
        let base_snapshot = base.snapshot().unwrap();
        let mut a = Backend::from_snapshot_with_peer(kind, &base_snapshot, 51).unwrap();
        let mut b = Backend::from_snapshot_with_peer(kind, &base_snapshot, 52).unwrap();
        a.apply(&SyncDocumentOp::DeleteText { index: 0, len: 2 })
            .unwrap();
        a.apply(&insert(1, "X")).unwrap();
        b.apply(&SyncDocumentOp::DeleteText { index: 3, len: 2 })
            .unwrap();
        b.apply(&insert(0, "Y")).unwrap();
        let a_sv = a.state_vector().unwrap();
        let b_sv = b.state_vector().unwrap();
        let a_delta = a.delta_since(&b_sv).unwrap();
        let b_delta = b.delta_since(&a_sv).unwrap();
        a.apply_delta(&b_delta).unwrap();
        b.apply_delta(&a_delta).unwrap();
        assert_eq!(a.text().unwrap(), b.text().unwrap());
    }

    assert_eq!(
        DocumentType::Structured.default_backend(),
        CrdtBackendKind::Loro
    );
    assert_eq!(
        DocumentType::ChatLog.default_backend(),
        CrdtBackendKind::Automerge
    );
    assert_eq!(
        DocumentType::WikiPage.default_backend(),
        CrdtBackendKind::Yrs
    );
    assert_eq!(CrdtBackendKind::Loro.name(), "loro");
}

#[test]
fn signed_log_chain_projection_and_attachment_offload() {
    let author = key(31);
    let mut room_a = SyncRoom::new("room-1").unwrap();
    room_a
        .add_document("doc", DocumentType::Structured, 1)
        .unwrap();
    let mut room_b = SyncRoom::new("room-1").unwrap();
    room_b
        .add_document("doc", DocumentType::Structured, 2)
        .unwrap();

    assert!(
        room_a
            .apply_local_op("doc", insert(4, "nope"), &author)
            .is_err()
    );
    assert_eq!(room_a.log().events(), []);
    assert_eq!(room_a.document_text("doc").unwrap(), "");

    let event1 = room_a
        .apply_local_op("doc", insert(0, "hello"), &author)
        .unwrap();
    let event2 = room_a
        .apply_local_op("doc", insert(5, " world"), &author)
        .unwrap();
    room_b.apply_remote_event(event1.clone()).unwrap();
    room_b.apply_remote_event(event2.clone()).unwrap();
    assert_eq!(
        room_a.document_text("doc").unwrap(),
        "hello world".to_owned()
    );
    assert_eq!(
        room_b.document_text("doc").unwrap(),
        room_a.document_text("doc").unwrap()
    );

    // Duplicate/out-of-order remote event fails closed without mutating CRDT text.
    let text_before_replay = room_b.document_text("doc").unwrap();
    assert!(matches!(
        room_b.apply_remote_event(event2.clone()),
        Err(SyncError::InvalidChain(_))
    ));
    assert_eq!(room_b.document_text("doc").unwrap(), text_before_replay);
    let mut bad_signature = event1.clone();
    bad_signature.signature[0] ^= 0x01;
    assert_eq!(
        bad_signature.verify_signature(),
        Err(SyncError::SignatureInvalid)
    );
    let mut bad_event = event1.clone();
    bad_event.event.prev_hash[0] ^= 0x01;
    assert!(bad_event.verify_signature().is_err());
    let mut forged_event = event2.event;
    forged_event.prev_hash[0] ^= 0x01;
    let forged = net_sync::SignedEvent::sign(forged_event, &author).unwrap();
    let bad_chain = vec![event1.clone(), forged];
    assert!(matches!(
        verify_event_chain(&bad_chain, "room-1"),
        Err(SyncError::InvalidChain(_))
    ));
    assert!(matches!(
        verify_event_chain(&room_a.log().events()[..1], "other-room"),
        Err(SyncError::InvalidChain(_))
    ));

    // Signed event and log codecs round-trip and reject malformed input.
    let encoded_event = event1.encode().unwrap();
    let decoded_event = net_sync::SignedEvent::decode(&encoded_event).unwrap();
    assert_eq!(decoded_event, event1);
    assert!(matches!(
        net_sync::SignedEvent::decode(&encoded_event[..encoded_event.len() - 1]),
        Err(SyncError::InvalidEncoding(_))
    ));
    let encoded_log = room_a.log().encode().unwrap();
    let decoded_log = EventLog::decode(&encoded_log).unwrap();
    assert_eq!(decoded_log.events(), room_a.log().events());
    assert_eq!(decoded_log.head_hash(), room_a.log().head_hash());

    // Attachment offload uses the same root hash as a net-blobs store.
    let attachment = b"attachment payload for net-blobs".to_vec();
    let handle = room_a.attach_blob("doc", &attachment, &author).unwrap();
    handle.verify_plaintext(&attachment).unwrap();
    assert_eq!(
        handle.verify_plaintext(b"different"),
        Err(SyncError::AttachmentMismatch)
    );
    let temp_root =
        std::env::temp_dir().join(format!("quantlinks-sync-attach-{}", std::process::id()));
    drop(std::fs::remove_dir_all(&temp_root));
    let mut store =
        BlobStore::open(&temp_root, QuotaConfig::new(64 * 1024, Default::default())).unwrap();
    let stored = store.put(&attachment, "sync").unwrap();
    assert_eq!(stored.root_hash, handle.root_hash);
    assert_eq!(handle.size, u64::try_from(attachment.len()).unwrap());
    drop(std::fs::remove_dir_all(&temp_root));

    // Projection is deterministic and includes events, documents, and attachments.
    let projection = RelationalProjection::from_log(room_a.log()).unwrap();
    assert_eq!(projection, *room_a.projection());
    let replayed = RelationalProjection::from_log(room_a.log()).unwrap();
    assert_eq!(
        projection.state_root().unwrap(),
        replayed.state_root().unwrap()
    );
    assert_eq!(projection.events().len(), 3);
    let doc_row = projection.documents().get("doc").unwrap();
    assert_eq!(doc_row.event_count, 3);
    assert_eq!(doc_row.last_seq, Some(2));
    assert!(projection.attachments().contains_key(&handle.root_hash));
    let attachment_row = projection.attachments().get(&handle.root_hash).unwrap();
    assert_eq!(attachment_row.seq, 2);
    assert_eq!(attachment_row.handle, handle);

    // Event encode/decode direct round-trip.
    let event = SyncEvent {
        room_id: "room-1".into(),
        document_id: "doc".into(),
        seq: 9,
        prev_hash: [3_u8; 48],
        op: insert(0, "x"),
    };
    let event_bytes = event.encode().unwrap();
    assert_eq!(SyncEvent::decode(&event_bytes).unwrap(), event);
    assert!(SyncEvent::decode(&event_bytes[..event_bytes.len() - 1]).is_err());
    assert!(SyncDocumentOp::decode(&[99]).is_err());
}

#[test]
fn delta_sync_snapshots_compaction_e0_batch_and_receipts() {
    let author = key(41);
    let recipient = key(42);
    let recipient_did = did(&recipient);
    let mut room_a = SyncRoom::new("sync-room").unwrap();
    room_a
        .add_document("doc", DocumentType::Structured, 11)
        .unwrap();
    let mut room_b = SyncRoom::new("sync-room").unwrap();
    room_b
        .add_document("doc", DocumentType::Structured, 12)
        .unwrap();

    room_a
        .apply_local_op("doc", insert(0, "alpha"), &author)
        .unwrap();
    room_a
        .apply_local_op("doc", insert(5, "-beta"), &author)
        .unwrap();
    room_b
        .apply_local_op("doc", insert(0, "gamma"), &author)
        .unwrap();

    // Binary delta sync converges both replicas.
    let sv_b = room_b.document_state_vector("doc").unwrap();
    let a_to_b = room_a.delta_message("doc", &sv_b).unwrap();
    let decoded = DeltaMessage::decode(&a_to_b).unwrap();
    assert_eq!(decoded.document_id, "doc");
    assert!(matches!(
        DeltaMessage::decode(&a_to_b[..3]),
        Err(SyncError::InvalidEncoding(_))
    ));
    room_b.apply_delta_message(&a_to_b).unwrap();
    let sv_a = room_a.document_state_vector("doc").unwrap();
    let b_to_a = room_b.delta_message("doc", &sv_a).unwrap();
    room_a.apply_delta_message(&b_to_a).unwrap();
    assert_eq!(
        room_a.document_text("doc").unwrap(),
        room_b.document_text("doc").unwrap()
    );

    // Compaction policy hook returns None below threshold, then Some above.
    let high_policy = SnapshotPolicy {
        min_events: 99,
        min_documents: 1,
    };
    assert!(
        room_a
            .maybe_compact(&high_policy, &author)
            .unwrap()
            .is_none()
    );
    let low_policy = SnapshotPolicy {
        min_events: 1,
        min_documents: 1,
    };
    let compacted = room_a.maybe_compact(&low_policy, &author).unwrap().unwrap();
    compacted.checkpoint.verify_signature().unwrap();
    assert_eq!(compacted.snapshots.len(), 1);
    assert_eq!(compacted.checkpoint.checkpoint.room_id, "sync-room");
    assert_eq!(
        compacted.checkpoint.checkpoint.event_count,
        u64::try_from(room_a.log().events().len()).unwrap()
    );
    assert_eq!(
        compacted.checkpoint.checkpoint.head_hash,
        room_a.log().head_hash()
    );
    let mut restored_room = SyncRoom::new("sync-room").unwrap();
    restored_room
        .restore_document(&compacted.snapshots[0])
        .unwrap();
    assert_eq!(
        restored_room.document_text("doc").unwrap(),
        room_a.document_text("doc").unwrap()
    );

    // Signed checkpoint encode/decode and tamper rejection.
    let encoded_checkpoint = compacted.checkpoint.encode().unwrap();
    let decoded_checkpoint = SignedCheckpoint::decode(&encoded_checkpoint).unwrap();
    assert_eq!(decoded_checkpoint, compacted.checkpoint);
    let mut tampered_checkpoint = compacted.checkpoint.clone();
    tampered_checkpoint.signature[0] ^= 0x01;
    assert_eq!(
        tampered_checkpoint.verify_signature(),
        Err(SyncError::SignatureInvalid)
    );
    let checkpoint = Checkpoint {
        room_id: "sync-room".into(),
        event_count: 1,
        head_hash: None,
        snapshot_root: [0_u8; 48],
    };
    let checkpoint_bytes = checkpoint.encode().unwrap();
    assert_eq!(Checkpoint::decode(&checkpoint_bytes).unwrap(), checkpoint);
    assert!(Checkpoint::decode(&[0_u8; 3]).is_err());

    // E0 batched log envelope with ML-DSA-87 checkpoint.
    let batch = room_a.e0_batch(&author).unwrap();
    assert_eq!(batch.envelope, Envelope::E0);
    assert_eq!(batch.events.len(), room_a.log().events().len());
    let batch_bytes = batch.encode().unwrap();
    let decoded_batch = E0LogBatch::decode(&batch_bytes).unwrap();
    assert_eq!(decoded_batch, batch);
    let mut tampered_batch_bytes = batch_bytes;
    let mid = tampered_batch_bytes.len() / 2;
    tampered_batch_bytes[mid] ^= 0xff;
    assert!(E0LogBatch::decode(&tampered_batch_bytes).is_err());
    let wrong_checkpoint = SignedCheckpoint::sign(
        Checkpoint {
            room_id: "sync-room".into(),
            event_count: 99,
            head_hash: room_a.log().head_hash(),
            snapshot_root: [1_u8; 48],
        },
        &author,
    )
    .unwrap();
    let plain_batch = E0LogBatch::new("sync-room", room_a.log().events().to_vec()).unwrap();
    assert!(matches!(
        plain_batch.with_checkpoint(wrong_checkpoint),
        Err(SyncError::SnapshotInvalid(_))
    ));

    // Delivery receipt state is monotonic without presence requirements.
    let receipt = DeliveryReceipt::sign("sync-room", "doc", &recipient, 5).unwrap();
    let encoded_receipt = receipt.encode().unwrap();
    assert_eq!(DeliveryReceipt::decode(&encoded_receipt).unwrap(), receipt);
    assert!(room_a.record_receipt(&receipt).unwrap());
    assert_eq!(room_a.delivered_seq("doc", &recipient_did), Some(5));
    assert!(matches!(
        room_a.record_receipt(&receipt),
        Err(SyncError::ReceiptInvalid(_))
    ));
    let older = DeliveryReceipt::sign("sync-room", "doc", &recipient, 4).unwrap();
    assert!(matches!(
        room_a.record_receipt(&older),
        Err(SyncError::ReceiptInvalid(_))
    ));
    let newer = DeliveryReceipt::sign("sync-room", "doc", &recipient, 6).unwrap();
    assert!(room_a.record_receipt(&newer).unwrap());
    assert_eq!(room_a.delivered_seq("doc", &recipient_did), Some(6));
    let wrong_room = DeliveryReceipt::sign("other-room", "doc", &recipient, 7).unwrap();
    assert!(matches!(
        room_a.record_receipt(&wrong_room),
        Err(SyncError::ReceiptInvalid(_))
    ));
    let mut bad_receipt = newer.clone();
    bad_receipt.signature[0] ^= 1;
    assert_eq!(
        bad_receipt.verify_signature(),
        Err(SyncError::SignatureInvalid)
    );
    assert!(DeliveryReceipt::decode(&encoded_receipt[..encoded_receipt.len() - 1]).is_err());
}

#[test]
fn e0_batch_snapshot_root_tracks_document_state() {
    let author = key(51);
    let mut room_a = SyncRoom::new("batch-root-room").unwrap();
    room_a
        .add_document("doc", DocumentType::Structured, 21)
        .unwrap();
    room_a
        .apply_local_op("doc", insert(0, "alpha"), &author)
        .unwrap();
    let mut room_b = SyncRoom::new("batch-root-room").unwrap();
    room_b
        .add_document("doc", DocumentType::Structured, 22)
        .unwrap();
    room_b
        .apply_local_op("doc", insert(0, "omega"), &author)
        .unwrap();

    let batch_a = room_a.e0_batch(&author).unwrap();
    let batch_b = room_b.e0_batch(&author).unwrap();
    let root_a = batch_a
        .checkpoint
        .as_ref()
        .unwrap()
        .checkpoint
        .snapshot_root;
    let root_b = batch_b
        .checkpoint
        .as_ref()
        .unwrap()
        .checkpoint
        .snapshot_root;
    assert_ne!(root_a, root_b);
    assert_ne!(root_a, [0_u8; 48]);
}
