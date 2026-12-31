// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Opens a real TUN through the helper and passes packets in both
//! directions. Any failure to open the device fails the test.
//!
//! Unix: `cargo test --locked -p quantlinks-net-vpn --test real_tun --no-run`
//! and then run the printed binary as root with `--ignored --nocapture`, or
//! `sudo -E cargo test --locked -p quantlinks-net-vpn --test real_tun -- --ignored --nocapture`.
//! Windows, from an elevated shell with `wintun.dll` beside the test binary
//! or on `PATH`:
//! `cargo test --locked -p quantlinks-net-vpn --features wintun-embed --test real_tun -- --ignored --nocapture`.
#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::wildcard_imports,
    reason = "tests assert deterministic group and tunnel behavior"
)]
use std::net::{Ipv6Addr, UdpSocket};
use std::sync::Arc;
use std::time::Duration;

use net_vpn::group::{parse_packet, udp_packet};
use net_vpn::helper::{Allowed, Device, Helper, HostBackend, RemoteDevice};

/// Windows Firewall drops unsolicited inbound UDP unless a rule allows it.
struct Allow;

impl Allow {
    fn new() -> Self {
        if cfg!(windows) {
            let exe = std::env::current_exe().unwrap();
            let status = std::process::Command::new("netsh")
                .args([
                    "advfirewall",
                    "firewall",
                    "add",
                    "rule",
                    "name=ql-real-tun-test",
                ])
                .args(["dir=in", "action=allow", "protocol=UDP"])
                .arg(format!("program={}", exe.display()))
                .status()
                .unwrap();
            assert!(status.success(), "cannot add firewall rule");
        }
        Self
    }
}

impl Drop for Allow {
    fn drop(&mut self) {
        if cfg!(windows) {
            drop(
                std::process::Command::new("netsh")
                    .args([
                        "advfirewall",
                        "firewall",
                        "delete",
                        "rule",
                        "name=ql-real-tun-test",
                    ])
                    .status(),
            );
        }
    }
}

#[test]
#[ignore = "needs root, CAP_NET_ADMIN, or an elevated Windows shell"]
fn real_tun_passes_packets_both_ways() {
    let name = format!("ql-real-tun-{}", std::process::id());
    let at = if cfg!(windows) {
        name
    } else {
        format!("/tmp/{name}")
    };
    let _helper = Helper::start(&at, Allowed::default(), Arc::new(HostBackend)).unwrap();
    let me: Ipv6Addr = "fd71:6c74:6573:7400::1001".parse().unwrap();
    let peer: Ipv6Addr = "fd71:6c74:6573:7400::1002".parse().unwrap();
    let mut device = RemoteDevice::open(&at, me, vec![], false).expect("TUN must open");

    // The host may need a moment before the address is usable.
    let _allow = Allow::new();
    let mut socket = None;
    for _ in 0..100 {
        if let Ok(bound) = UdpSocket::bind((me, 0)) {
            socket = Some(bound);
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let socket = socket.expect("overlay address must be assigned");
    let port = socket.local_addr().unwrap().port();

    let mut buffer = [0; 2048];
    let mut seen = false;
    'wait: for _ in 0..50 {
        drop(socket.send_to(b"from-host", (peer, 40_000)));
        for _ in 0..20 {
            let len = device.read(&mut buffer).unwrap();
            if len == 0 {
                std::thread::sleep(Duration::from_millis(10));
                continue;
            }
            if let Ok(packet) = parse_packet(&buffer[..len])
                && packet.destination == peer
                && buffer[..len].ends_with(b"from-host")
            {
                assert_eq!(packet.source, me);
                seen = true;
                break 'wait;
            }
        }
    }
    assert!(seen, "no packet arrived from the host");

    socket
        .set_read_timeout(Some(Duration::from_millis(200)))
        .unwrap();
    let reply = udp_packet(peer, me, 40_000, port, b"to-host").unwrap();
    let mut delivered = false;
    for _ in 0..50 {
        device.write(&reply).unwrap();
        if let Ok((len, from)) = socket.recv_from(&mut buffer) {
            assert_eq!(&buffer[..len], b"to-host");
            assert_eq!(from.ip(), std::net::IpAddr::V6(peer));
            delivered = true;
            break;
        }
    }
    assert!(delivered, "no packet reached the host");
}
