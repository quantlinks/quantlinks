// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for bounded Merkle range proof decoder and verifier.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_blobs::{decode_range_proof, encode_range_proof, verify_range_proof};

fuzz_target!(|data: &[u8]| {
    if let Ok(proof) = decode_range_proof(data) {
        let root = proof.root;
        let _ = verify_range_proof(&proof, root, data);
        let encoded = encode_range_proof(&proof);
        let _ = decode_range_proof(&encoded);
        let mut mutated = encoded;
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        let _ = decode_range_proof(&mutated);
    }
});
