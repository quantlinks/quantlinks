// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for blob manifest/proof/bitfield decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted decoders"
)]

use net_blobs::compression::decompress_payload;
use net_blobs::{ChunkBitfield, SignedCompressionManifest, decode_range_proof, verify_range_proof};

#[test]
fn blob_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x1234_5678_9abc_def0_u64;
    for round in 0..1_500_u32 {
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
        drop(ChunkBitfield::decode(&bytes));
        if let Ok(signed) = SignedCompressionManifest::decode(&bytes) {
            drop(signed.manifest.validate(1_048_576));
            drop(decompress_payload(&signed.manifest, &bytes, None, 65_536));
        }
        if let Ok(proof) = decode_range_proof(&bytes) {
            let root = proof.root;
            drop(verify_range_proof(&proof, root, &bytes));
        }
        if round % 100 == 0 {
            let mut mutated = bytes.clone();
            if let Some(first) = mutated.first_mut() {
                *first ^= 0xff;
            }
            drop(decode_range_proof(&mutated));
        }
    }
}
