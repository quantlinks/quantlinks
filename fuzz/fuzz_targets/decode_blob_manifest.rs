// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for signed compression manifest JSON decoding/validation.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_blobs::compression::decompress_payload;
use net_blobs::{MAX_DECOMPRESSED_BYTES, SignedCompressionManifest};

fuzz_target!(|data: &[u8]| {
    if let Ok(signed) = SignedCompressionManifest::decode(data) {
        let _ = signed.manifest.validate(MAX_DECOMPRESSED_BYTES);
        let split = data.len() / 2;
        let (left, right) = data.split_at(split);
        if let Ok(parsed) = SignedCompressionManifest::decode(left) {
            let _ = decompress_payload(&parsed.manifest, right, None, 1_048_576);
        }
    }
});
