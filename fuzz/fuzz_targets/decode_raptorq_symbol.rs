// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for RaptorQ-compatible fountain symbol decoding.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_constrained::FountainSymbol;

fuzz_target!(|data: &[u8]| {
    if let Ok(symbol) = FountainSymbol::decode(data) {
        if let Ok(encoded) = symbol.encode() {
            let _ = FountainSymbol::decode(&encoded);
        }
    }
});
