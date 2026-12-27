// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for ALPN and control-stream frame decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_transport_proto::{ControlFrame, Plane};

fuzz_target!(|data: &[u8]| {
    let _ = Plane::from_alpn(data);
    if let Ok(frame) = ControlFrame::decode(data) {
        if let Ok(encoded) = frame.encode() {
            assert_eq!(ControlFrame::decode(&encoded), Ok(frame));
        }
    }
});
