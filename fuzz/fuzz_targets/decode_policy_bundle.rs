// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for PolicyBundle and SignedPolicyBundle JSON parsers.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_policy::{PolicyBundle, SignedPolicyBundle};

fuzz_target!(|data: &[u8]| {
    if let Ok(bundle) = serde_json::from_slice::<PolicyBundle>(data) {
        let _ = bundle.validate();
    }
    if let Ok(signed) = serde_json::from_slice::<SignedPolicyBundle>(data) {
        let _ = signed.verify();
    }
});
