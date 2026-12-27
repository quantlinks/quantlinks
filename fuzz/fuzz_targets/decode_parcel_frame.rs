// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for E0 parcel and SCHC frame parsing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_constrained::{Parcel, ParcelFrame, SchcParcelFrame};

fuzz_target!(|data: &[u8]| {
    if let Ok(frame) = ParcelFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            let _ = ParcelFrame::decode(&encoded);
        }
    }
    if let Ok(frame) = SchcParcelFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            let _ = SchcParcelFrame::decode(&encoded);
        }
    }
    if let Ok(parcel) = Parcel::decode(data) {
        if let Ok(encoded) = parcel.encode() {
            let _ = Parcel::decode(&encoded);
        }
    }
});
