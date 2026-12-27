// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for VPN datagram and TUN packet decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted VPN headers"
)]

use net_vpn::{MacOsUtunCodec, VpnDatagram, VpnPrefix};

#[test]
fn vpn_headers_never_panic_on_smoke_corpus() {
    let mut state = 0x5650_4e2d_736d_6f6b_u64;
    for _ in 0..1_500_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let len = usize::try_from(state & 0x1ff).unwrap();
        let mut bytes = Vec::with_capacity(len);
        let mut next = state;
        for _ in 0..len {
            next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push(u8::try_from((next >> 32) & 0xff).unwrap());
        }
        let _ = VpnDatagram::new(bytes.clone());
        if let Ok(datagram) = VpnDatagram::decode(&bytes) {
            let _ = datagram.encode();
        }
        let _ = MacOsUtunCodec::strip_header(&bytes);
        if let Ok(packet) = MacOsUtunCodec::add_header(&bytes) {
            let _ = MacOsUtunCodec::strip_header(&packet);
        }
        if let Ok(text) = core::str::from_utf8(&bytes) {
            let _ = VpnPrefix::parse(text);
        }
    }
}
