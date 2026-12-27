// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for air-interface framing decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted air framing decoders"
)]

extern crate alloc;

use alloc::vec::Vec;

use net_air_iface::{
    Ax25Frame, BleFramer, BleGattFramer, HdlcFramer, KissFramer, PipeFramer, RNodeFramer,
    SerialFramer,
};

#[test]
fn air_framers_never_panic_on_smoke_corpus() {
    let mut state = 0xd1b5_4a32_d192_ed03_u64;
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
        if let Ok(framer) = BleFramer::new(512) {
            drop(framer.decode(&bytes));
        }
        if let Ok(framer) = HdlcFramer::new(4_096) {
            drop(framer.decode(&bytes));
        }
        if let Ok(framer) = KissFramer::new(4_096) {
            drop(framer.decode(&bytes));
        }
        if let Ok(framer) = PipeFramer::new(1_024) {
            drop(framer.decode(&bytes));
        }
        if let Ok(framer) = RNodeFramer::new(4_096) {
            drop(framer.decode(&bytes));
        }
        if let Ok(framer) = SerialFramer::new(4_096) {
            drop(framer.decode(&bytes));
        }
        if let Ok(gatt) = BleGattFramer::new(23) {
            drop(gatt.reassemble(&[&bytes]));
        }
        drop(Ax25Frame::decode(&bytes));
    }
}
