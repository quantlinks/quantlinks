// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for DHT record parser and signature/key verifier.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_overlay::{DhtRecord, PeerBinding};

fuzz_target!(|data: &[u8]| {
    if let Ok(record) = DhtRecord::decode(data) {
        let _ = record.verify();
        if let Ok(encoded) = record.encode() {
            let _ = DhtRecord::decode(&encoded);
            let _ = DhtRecord::decode_verified(&encoded);
        }
    }
    let _ = PeerBinding::decode_value(data);
});
