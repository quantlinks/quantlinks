// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for constrained-plane decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted constrained decoders"
)]

use net_constrained::{
    CeremonyBundle, DioMessage, FountainSymbol, Parcel, ParcelFrame, PathRequest, PathResponse,
    SchcParcelFrame, SequenceVector, SequenceWindow,
};

#[test]
fn constrained_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0xfeed_face_cafe_beef_u64;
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
        if let Ok(frame) = ParcelFrame::decode(&bytes) {
            drop(frame.encode());
        }
        if let Ok(frame) = SchcParcelFrame::decode(&bytes) {
            drop(frame.encode());
        }
        drop(CeremonyBundle::decode(&bytes));
        drop(FountainSymbol::decode(&bytes));
        drop(Parcel::decode(&bytes));
        drop(SequenceWindow::decode(&bytes));
        drop(SequenceVector::decode(&bytes));
        drop(PathRequest::decode(&bytes));
        if let Ok(response) = PathResponse::decode(&bytes) {
            drop(response.encode());
        }
        if let Ok(dio) = DioMessage::decode(&bytes) {
            drop(dio.encode());
        }
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        drop(ParcelFrame::decode(&mutated));
        drop(CeremonyBundle::decode(&mutated));
        drop(FountainSymbol::decode(&mutated));
    }
}
