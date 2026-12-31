// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Privileged helper protocol, exercised with in-memory devices.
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
use std::net::Ipv6Addr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use net_vpn::group::{Route, udp_packet};
use net_vpn::helper::*;

#[derive(Default)]
struct Memory(Mutex<Vec<MemoryDevice>>);

impl Backend for Memory {
    fn open(&self, _address: Ipv6Addr) -> Result<Box<dyn Device>, String> {
        let device = MemoryDevice::new("mem0");
        self.0.lock().unwrap().push(device.clone());
        Ok(Box::new(device))
    }
}

fn endpoint(tag: &str) -> String {
    let name = format!("qlh-{}-{tag}", std::process::id());
    if cfg!(windows) {
        name
    } else {
        format!("/tmp/{name}")
    }
}

fn eventually<T>(mut probe: impl FnMut() -> Option<T>) -> T {
    for _ in 0..500 {
        if let Some(value) = probe() {
            return value;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("timed out");
}

fn ip(text: &str) -> Ipv6Addr {
    text.parse().unwrap()
}

#[test]
fn helper_relays_and_enforces_limits() {
    let backend = Arc::new(Memory::default());
    let at = endpoint("a");
    #[allow(
        clippy::clone_on_ref_ptr,
        reason = "test keeps the concrete Memory handle for assertions"
    )]
    let _helper = Helper::start(&at, Allowed::default(), backend.clone()).unwrap();
    probe(&at).unwrap();

    let me = ip("fd00:1::1");
    let peer = ip("fd00:1::2");
    assert!(RemoteDevice::open(&at, ip("2001:db8::1"), vec![], false).is_err());
    let mut device = RemoteDevice::open(&at, me, vec![], false).unwrap();
    assert_eq!(device.name(), "mem0");
    assert!(
        RemoteDevice::open(&at, peer, vec![], false).is_err(),
        "duplicate"
    );

    let host = backend.0.lock().unwrap()[0].clone();
    let mut buffer = [0; 2048];
    assert_eq!(device.read(&mut buffer).unwrap(), 0);
    let out = udp_packet(me, peer, 1, 2, b"out").unwrap();
    host.inject(out.clone()).unwrap();
    let len = eventually(|| Some(device.read(&mut buffer).unwrap()).filter(|n| *n > 0));
    assert_eq!(&buffer[..len], out.as_slice());

    let bad = udp_packet(peer, ip("2001:db8::9"), 1, 2, b"no").unwrap();
    let good = udp_packet(peer, me, 1, 2, b"in").unwrap();
    device.write(&bad).unwrap();
    device.write(&good).unwrap();
    let got = eventually(|| Some(host.take()).filter(|p| !p.is_empty()));
    assert_eq!(got, vec![good]);

    let route: Route = "2001:db8::/32".parse().unwrap();
    device.set_routes(&[route]).unwrap();
    eventually(|| (host.routes() == vec![route]).then_some(()));

    drop(device);
    let _again = eventually(|| RemoteDevice::open(&at, me, vec![], false).ok());
}

#[test]
fn forwarding_is_limited_to_overlay_sources() {
    let request = OpenRequest {
        version: 1,
        address: ip("fd00:1::1"),
        routes: vec![],
        forward: true,
    };
    let make = |a, b| udp_packet(ip(a), ip(b), 1, 2, b"x").unwrap();
    assert!(deliverable(&request, &make("fd00:1::2", "2001:db8::1")));
    assert!(!deliverable(&request, &make("fd00:2::2", "2001:db8::1")));
    assert!(!deliverable(&request, &make("fd00:1::2", "::1")));
    assert!(!deliverable(&request, &make("fd00:1::2", "fe80::1")));
}

#[test]
fn host_commands_and_user_lists() {
    let route: Route = "2001:db8::/32".parse().unwrap();
    for dialect in [Dialect::Linux, Dialect::MacOs, Dialect::Windows] {
        let setup = dialect.setup("tun9", ip("fd00:1::1"));
        assert!(setup.iter().all(|c| c.iter().any(|a| a == "tun9")));
        assert!(
            dialect
                .route("tun9", route, true)
                .contains(&route.to_string())
        );
    }
    assert_eq!(
        Allowed::parse("# users\n1000\n\n 1001 \n").users,
        ["1000", "1001"]
    );
}
