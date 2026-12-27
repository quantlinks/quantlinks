// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for off-air E0 ceremony bundle import parsing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_constrained::CeremonyBundle;

fuzz_target!(|data: &[u8]| {
    if let Ok(bundle) = CeremonyBundle::decode(data) {
        drop(bundle.verify());
        if let Ok(encoded) = bundle.encode() {
            drop(CeremonyBundle::decode(&encoded));
        }
    }
});
