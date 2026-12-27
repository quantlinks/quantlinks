// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for CRDT sync logs, deltas, snapshots, checkpoints, and receipts.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_sync::{
    Checkpoint, DeliveryReceipt, DeltaMessage, DocumentSnapshot, E0LogBatch, SignedCheckpoint,
    SignedEvent, SyncDocumentOp, SyncEvent,
};

fuzz_target!(|data: &[u8]| {
    drop(SyncDocumentOp::decode(data));
    drop(SyncEvent::decode(data));
    drop(SignedEvent::decode(data));
    drop(DeltaMessage::decode(data));
    drop(DocumentSnapshot::decode(data));
    drop(Checkpoint::decode(data));
    drop(SignedCheckpoint::decode(data));
    drop(E0LogBatch::decode(data));
    drop(DeliveryReceipt::decode(data));
});
