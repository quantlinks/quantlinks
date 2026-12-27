// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for Profile C tunnel cell and garlic bundle frame parsing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_overlay::{GarlicBundle, TunnelCell};

fuzz_target!(|data: &[u8]| {
    if let Ok(cell) = TunnelCell::decode(data) {
        if let Ok(encoded) = cell.encode() {
            let _ = TunnelCell::decode(&encoded);
        }
    }
    if let Ok(bundle) = GarlicBundle::decode(data) {
        if let Ok(encoded) = bundle.encode() {
            let _ = GarlicBundle::decode(&encoded);
        }
    }
});
