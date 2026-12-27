// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for Phase 26 live wire parsers: DNS wire, overlay RPC/mesh
//! beacons, and air-interface BLE/KISS/HDLC/AX.25 framing.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_air_iface::{Ax25Frame, BleFramer, BleGattFramer, HdlcFramer, KissFramer};
use net_overlay::{OverlayPacket, SignedMeshBeacon};
use net_resolver::{RecordType, decode_response};

fuzz_target!(|data: &[u8]| {
    let _ = decode_response(0x1234, "host.example", RecordType::A, data);
    let _ = decode_response(0x1234, "host.example", RecordType::Txt, data);
    let _ = OverlayPacket::decode(data);
    let _ = SignedMeshBeacon::decode(data);
    if let Ok(framer) = BleFramer::new(512) {
        let _ = framer.decode(data);
    }
    if let Ok(framer) = HdlcFramer::new(4_096) {
        let _ = framer.decode(data);
    }
    if let Ok(framer) = KissFramer::new(4_096) {
        let _ = framer.decode(data);
    }
    let _ = Ax25Frame::decode(data);
    if let Ok(gatt) = BleGattFramer::new(23) {
        let _ = gatt.reassemble(&[data]);
        let _ = gatt.fragment(data);
    }
});
