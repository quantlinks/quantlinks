// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz scaffolding: mutate arbitrary UDP-like datagrams through transport decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_transport_proto::{ControlFrame, Plane};

fuzz_target!(|data: &[u8]| {
    let _ = Plane::from_alpn(data);
    let _ = ControlFrame::decode(data);
    let mut mutated = data.to_vec();
    for (index, byte) in mutated.iter_mut().enumerate() {
        *byte ^= u8::try_from(index & 0xff).unwrap_or(0xff);
    }
    let _ = ControlFrame::decode(&mutated);
});
