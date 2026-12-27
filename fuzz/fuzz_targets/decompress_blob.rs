// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for compression payload decoding under strict limits.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_blobs::compression::decompress_payload;
use net_blobs::SignedCompressionManifest;

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }
    let split = usize::from(data[0]) % data.len();
    let (manifest_bytes, compressed) = data.split_at(split);
    if let Ok(signed) = SignedCompressionManifest::decode(manifest_bytes) {
        let _ = decompress_payload(&signed.manifest, compressed, None, 1_048_576);
        let _ = decompress_payload(
            &signed.manifest,
            compressed,
            Some(b"fuzz dictionary"),
            65_536,
        );
    }
});
