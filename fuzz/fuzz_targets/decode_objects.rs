// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for suite-tagged object decoding and round-tripping.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_crypto::encoding::{decode_tagged, encode_tagged};

fuzz_target!(|data: &[u8]| {
    if let Ok(object) = decode_tagged(data) {
        let reencoded = encode_tagged(object.suite(), object.kind(), object.payload())
            .expect("decoded payload length is within limits");
        let decoded_again = decode_tagged(&reencoded).expect("re-encoded object must decode");
        assert_eq!(decoded_again.suite(), object.suite());
        assert_eq!(decoded_again.kind(), object.kind());
        assert_eq!(decoded_again.payload(), object.payload());
    }
});
