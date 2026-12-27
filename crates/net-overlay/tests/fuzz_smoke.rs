// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for DHT record/binding decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted overlay decoders"
)]

use net_overlay::{
    DhtRecord, GarlicBundle, OverlayPacket, PeerBinding, SignedMeshBeacon, TunnelCell,
};

#[test]
fn overlay_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x0f1e_2d3c_4b5a_6978_u64;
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
        if let Ok(record) = DhtRecord::decode(&bytes) {
            drop(record.verify());
            if let Ok(encoded) = record.encode() {
                drop(DhtRecord::decode_verified(&encoded));
            }
        }
        drop(PeerBinding::decode_value(&bytes));
        if let Ok(cell) = TunnelCell::decode(&bytes) {
            drop(cell.encode());
        }
        if let Ok(bundle) = GarlicBundle::decode(&bytes) {
            drop(bundle.encode());
        }
        if let Ok(packet) = OverlayPacket::decode(&bytes) {
            drop(packet.encode());
        }
        drop(SignedMeshBeacon::decode(&bytes));
    }
}
