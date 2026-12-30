// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for VPN datagrams, TUN headers, group events, and the group
//! state machine.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_vpn::{MacOsUtunCodec, VpnDatagram, VpnPrefix};

fuzz_target!(|data: &[u8]| {
    drop(VpnDatagram::new(data.to_vec()));
    if let Ok(datagram) = VpnDatagram::decode(data) {
        drop(datagram.encode());
    }
    drop(MacOsUtunCodec::strip_header(data));
    if let Ok(packet) = MacOsUtunCodec::add_header(data) {
        drop(MacOsUtunCodec::strip_header(&packet));
    }
    if let Ok(text) = core::str::from_utf8(data) {
        drop(VpnPrefix::parse(text));
    }
    net_vpn::group::exercise(data);
});
