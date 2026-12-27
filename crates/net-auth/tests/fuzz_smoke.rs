// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for capability, grant, and DID decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted auth decoders"
)]

use net_auth::codec::Reader;
use net_auth::{
    Delegation, DidKey, E0Grant, InvocationBinding, RevocationBundle, decode_e1_session_chain,
};

#[test]
fn auth_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x4155_5448_2d73_6d6f_u64;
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
        let _ = Delegation::decode(&bytes);
        let _ = InvocationBinding::decode(&bytes);
        let _ = RevocationBundle::decode(&bytes);
        let _ = E0Grant::decode(&bytes);
        let _ = decode_e1_session_chain(&bytes);
        let _ = DidKey::parse(&String::from_utf8_lossy(&bytes));
        let mut reader = Reader::new(&bytes);
        let _ = reader.u8();
        let _ = reader.u32();
        let _ = reader.bytes();
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        let _ = Delegation::decode(&mutated);
        let _ = RevocationBundle::decode(&mutated);
    }
}
