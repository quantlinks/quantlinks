// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for tagged objects, keys, and release signatures.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted crypto decoders"
)]

use net_crypto::{
    AeadKey, KemCiphertext, KemPublicKey, Nonce, Signature, VerifyingKey, decode_tagged,
    verify_lms_sha256, verify_xmss_sha256_h10,
};

#[test]
fn crypto_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x4352_5950_2d73_6d6f_u64;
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
        let _ = decode_tagged(&bytes);
        let _ = VerifyingKey::from_bytes(&bytes);
        let _ = Signature::from_bytes(&bytes);
        let _ = KemPublicKey::from_bytes(&bytes);
        let _ = KemCiphertext::from_bytes(&bytes);
        let _ = AeadKey::from_bytes(&bytes);
        let _ = Nonce::from_bytes(&bytes);
        let split = bytes.len() / 2;
        let (left, right) = bytes.split_at(split);
        let _ = verify_lms_sha256(left, b"quantlinks-fuzz-smoke", right);
        let _ = verify_xmss_sha256_h10(left, b"quantlinks-fuzz-smoke", right);
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        let _ = decode_tagged(&mutated);
    }
}
