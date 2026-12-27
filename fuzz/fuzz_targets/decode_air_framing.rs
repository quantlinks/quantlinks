// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for RNode, KISS, HDLC, AX.25, serial, BLE, and Pipe framing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_air_iface::{
    Ax25Address, Ax25Frame, BleFramer, BleGattFramer, HdlcFramer, KissFramer, PipeFramer,
    RNodeFramer, SerialFramer,
};

fuzz_target!(|data: &[u8]| {
    if let Ok(framer) = BleFramer::new(512) {
        drop(framer.decode(data));
    }
    if let Ok(framer) = HdlcFramer::new(4_096) {
        drop(framer.decode(data));
    }
    if let Ok(framer) = KissFramer::new(4_096) {
        drop(framer.decode(data));
    }
    if let Ok(framer) = PipeFramer::new(1_024) {
        drop(framer.decode(data));
    }
    if let Ok(framer) = RNodeFramer::new(4_096) {
        drop(framer.decode(data));
    }
    if let Ok(framer) = SerialFramer::new(4_096) {
        drop(framer.decode(data));
    }
    if let Ok(gatt) = BleGattFramer::new(23) {
        drop(gatt.reassemble(&[data]));
        drop(gatt.fragment(data));
    }
    drop(Ax25Address::decode(data));
    drop(Ax25Frame::decode(data));
    if let Ok(text) = core::str::from_utf8(data) {
        drop(Ax25Address::new(text, 0));
    }
});
