// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for CRDT sync decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted sync decoders"
)]

use net_sync::{
    Checkpoint, DeliveryReceipt, DeltaMessage, DocumentSnapshot, E0LogBatch, SignedCheckpoint,
    SignedEvent, SyncDocumentOp, SyncEvent,
};

#[test]
fn sync_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x5359_4e43_2d73_6d6f_u64;
    for _ in 0..1_500_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let len = usize::try_from(state & 0x1ff).unwrap();
        let mut bytes = Vec::with_capacity(len);
        let mut next = state;
        for _ in 0..len {
            next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push(u8::try_from((next >> 32) & 0xff).unwrap());
        }
        let _ = SyncDocumentOp::decode(&bytes);
        let _ = SyncEvent::decode(&bytes);
        let _ = SignedEvent::decode(&bytes);
        let _ = DeltaMessage::decode(&bytes);
        let _ = DocumentSnapshot::decode(&bytes);
        let _ = Checkpoint::decode(&bytes);
        let _ = SignedCheckpoint::decode(&bytes);
        let _ = E0LogBatch::decode(&bytes);
        let _ = DeliveryReceipt::decode(&bytes);
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        let _ = SignedEvent::decode(&mutated);
        let _ = DeltaMessage::decode(&mutated);
        let _ = E0LogBatch::decode(&mutated);
    }
}
