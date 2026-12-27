// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pure VPN datagram/TUN header boundary checks exercised under Miri and
//! normal tests without performing any OS TUN/socket FFI.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Miri model check exercises bounded packet/header parsing without platform FFI"
)]

use net_vpn::{MacOsUtunCodec, VpnDatagram, VpnPrefix};

#[test]
fn vpn_packet_and_prefix_boundary_model_is_defined() {
    let datagram = VpnDatagram::new(vec![0x45, 0x00, 0x00, 0x14, 0xaa]).unwrap();
    let encoded = datagram.encode();
    let decoded = VpnDatagram::decode(&encoded).unwrap();
    assert_eq!(decoded, datagram);
    assert!(VpnDatagram::decode(&[0, 1]).is_err());

    let mut packet = vec![0, 0, 0, 2];
    packet.extend_from_slice(&[0x45, 0x00, 0x00, 0x14]);
    let stripped = MacOsUtunCodec::strip_header(&packet).unwrap();
    assert_eq!(stripped, &[0x45, 0x00, 0x00, 0x14]);
    let with_header = MacOsUtunCodec::add_header(stripped).unwrap();
    assert_eq!(with_header, packet);

    let prefix = VpnPrefix::parse("10.42.0.0/16").unwrap();
    assert!(prefix.contains_ip("10.42.1.2".parse().unwrap()));
    assert!(!prefix.contains_ip("10.43.0.1".parse().unwrap()));
}
