// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for binary sync decoders and delta envelopes.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks strict binary codecs and CRDT snapshot invariants"
)]

use bolero::check;
use net_sync::{
    Checkpoint, DeltaMessage, DocumentSnapshot, SignedCheckpoint, SignedEvent, SyncDocumentOp,
    SyncEvent,
};

#[test]
fn delta_message_roundtrips_for_bounded_fields() {
    check!().with_type::<(String, Vec<u8>)>().for_each(|(id, delta)| {
        let sample_id = id.get(..id.len().min(64)).unwrap_or(id);
        let delta = delta.get(..delta.len().min(512)).unwrap_or(delta);
        let message = DeltaMessage {
            document_id: String::from(sample_id),
            delta: delta.to_vec(),
        };
        let encoded = message.encode().expect("bounded delta encodes");
        let decoded = DeltaMessage::decode(&encoded).expect("encoded delta decodes");
        assert_eq!(decoded, message);
    });
}

#[test]
fn sync_decoders_never_panic_on_arbitrary_bytes() {
    check!().with_type::<Vec<u8>>().for_each(|bytes| {
        let sample = bytes.get(..bytes.len().min(512)).unwrap_or(bytes);
        let _ = SyncDocumentOp::decode(sample);
        if let Ok(event) = SyncEvent::decode(sample) {
            let encoded = event.encode().expect("decoded event encodes");
            assert_eq!(SyncEvent::decode(&encoded).unwrap(), event);
        }
        if let Ok(event) = SignedEvent::decode(sample) {
            let encoded = event.encode().expect("decoded signed event encodes");
            assert_eq!(SignedEvent::decode(&encoded).unwrap(), event);
        }
        if let Ok(snapshot) = DocumentSnapshot::decode(sample) {
            let encoded = snapshot.encode().expect("decoded snapshot encodes");
            assert_eq!(DocumentSnapshot::decode(&encoded).unwrap(), snapshot);
        }
        if let Ok(checkpoint) = Checkpoint::decode(sample) {
            let encoded = checkpoint.encode().expect("decoded checkpoint encodes");
            assert_eq!(Checkpoint::decode(&encoded).unwrap(), checkpoint);
        }
        if let Ok(signed) = SignedCheckpoint::decode(sample) {
            let encoded = signed.encode().expect("decoded signed checkpoint encodes");
            assert_eq!(SignedCheckpoint::decode(&encoded).unwrap(), signed);
        }
    });
}
