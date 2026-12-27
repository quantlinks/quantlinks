// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for DTN contact-plan and bundle metadata parsers.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_dtn::{Bundle, ContactPlan};

fuzz_target!(|data: &[u8]| {
    if let Ok(plan) = ContactPlan::decode(data) {
        drop(plan.verify());
        if let Ok(encoded) = plan.encode() {
            drop(ContactPlan::decode(&encoded));
        }
    }
    if let Ok(bundle) = Bundle::decode(data) {
        if let Ok(encoded) = bundle.encode() {
            drop(Bundle::decode(&encoded));
        }
    }
});
