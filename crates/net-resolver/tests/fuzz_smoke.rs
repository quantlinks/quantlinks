// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for split-DNS wire parsing.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted DNS wire decoders"
)]

extern crate alloc;

use alloc::vec::Vec;

use net_resolver::{RecordType, decode_response};

#[test]
fn dns_wire_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x9e37_79b9_7f4a_7c15_u64;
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
        drop(decode_response(
            0x1234,
            "host.example",
            RecordType::A,
            &bytes,
        ));
        drop(decode_response(
            0x1234,
            "host.example",
            RecordType::Txt,
            &bytes,
        ));
    }
}
