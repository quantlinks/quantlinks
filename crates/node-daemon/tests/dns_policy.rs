// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! DNS stub, forwarding, blocklist API, allowlist precedence, and policy
//! persistence tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_arguments,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::shadow_unrelated,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    reason = "integration tests assert deterministic DNS stub packets and policy fixtures"
)]

extern crate alloc;

use alloc::sync::Arc;
use std::net::{SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use net_api::{EmergencyStopRequest, GetDnsPolicyRequest, UpdateDnsBlocklistRequest};
use net_config::ConfigDocument;
use node_daemon::{Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole};

fn free_port() -> u16 {
    UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

fn query(id: u16, name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&id.to_be_bytes());
    out.extend_from_slice(&0x0100_u16.to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    out.extend_from_slice(&0_u16.to_be_bytes());
    for label in name.split('.') {
        out.push(u8::try_from(label.len()).unwrap());
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    out.extend_from_slice(&1_u16.to_be_bytes());
    out.extend_from_slice(&1_u16.to_be_bytes());
    out
}

fn send_query(port: u16, id: u16, name: &str, expected_rcode: u8) -> Vec<u8> {
    let client = UdpSocket::bind("127.0.0.1:0").unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let payload = query(id, name);
    let mut buffer = vec![0_u8; 2048];
    for _ in 0..3 {
        client
            .send_to(&payload, SocketAddr::from(([127, 0, 0, 1], port)))
            .unwrap();
        match client.recv_from(&mut buffer) {
            Ok((length, _)) => {
                buffer.truncate(length);
                if buffer.len() >= 4
                    && buffer[0..2] == id.to_be_bytes()
                    && (buffer[3] & 0x0f) == expected_rcode
                {
                    return buffer;
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut => {}
            Err(error) => panic!("DNS query for {name} failed: {error}"),
        }
    }
    panic!("DNS query for {name} did not return rcode {expected_rcode}");
}

fn start(dir: &std::path::Path, stub_port: u16, upstream: Option<SocketAddr>) -> Daemon {
    let mut document = ConfigDocument::defaults();
    document.dns.stub_enabled = true;
    document.dns.stub_listen = format!("127.0.0.1:{stub_port}");
    document.dns.upstream = upstream.map(|addr| addr.to_string());
    Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(document)
        .with_state_dir(dir)
        .with_signing_seed([47_u8; 32]),
    )
    .unwrap()
}

#[test]
fn dns_stub_forwards_blocks_allowlists_and_persists_policy() {
    let dir = std::env::temp_dir().join(format!("quantlinks-dns-{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let upstream_socket = UdpSocket::bind("127.0.0.1:0").unwrap();
    upstream_socket
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let upstream_addr = upstream_socket.local_addr().unwrap();
    let upstream_stop = Arc::new(AtomicBool::new(false));
    let worker_stop = Arc::clone(&upstream_stop);
    let upstream_worker = std::thread::spawn(move || {
        let mut buffer = vec![0_u8; 2048];
        while !worker_stop.load(Ordering::Relaxed) {
            match upstream_socket.recv_from(&mut buffer) {
                Ok((length, from)) => {
                    let mut response = buffer[..length].to_vec();
                    response[2] = 0x81;
                    response[3] = 0x80;
                    let _sent = upstream_socket.send_to(&response, from);
                }
                Err(error)
                    if error.kind() == std::io::ErrorKind::WouldBlock
                        || error.kind() == std::io::ErrorKind::TimedOut => {}
                Err(_) => break,
            }
        }
    });

    let stub_port = free_port();
    let daemon = start(&dir, stub_port, Some(upstream_addr));
    let initial = daemon
        .api()
        .get_dns_policy(GetDnsPolicyRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(initial.status.as_ref().unwrap().stub_enabled);
    assert_eq!(
        initial.status.as_ref().unwrap().listen,
        format!("127.0.0.1:{stub_port}")
    );

    let forwarded = send_query(stub_port, 0x1111, "example.com", 0);
    assert_eq!(&forwarded[0..2], &0x1111_u16.to_be_bytes());
    assert_eq!(forwarded[3] & 0x0f, 0);

    let updated = daemon
        .api()
        .update_dns_blocklist(UpdateDnsBlocklistRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            blocklist_text: String::from("ads.example\n"),
            allowlist_text: String::from("good.ads.example\n"),
            idempotency_key: String::from("dns-update-1"),
        })
        .unwrap();
    assert!(updated.updated);
    let status = updated.status.unwrap();
    assert_eq!(status.blocked_entries, 1);
    assert_eq!(status.allowed_entries, 1);

    let blocked = send_query(stub_port, 0x2222, "ads.example", 3);
    assert_eq!(blocked[3] & 0x0f, 3);
    let allowed = send_query(stub_port, 0x3333, "good.ads.example", 0);
    assert_eq!(allowed[3] & 0x0f, 0);

    let persisted = daemon
        .api()
        .get_dns_policy(GetDnsPolicyRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(persisted.blocklist_text, "ads.example\n");
    assert_eq!(persisted.allowlist_text, "good.ads.example\n");
    assert!(persisted.status.unwrap().blocked >= 1);

    let rejected = daemon
        .api()
        .update_dns_blocklist(UpdateDnsBlocklistRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            blocklist_text: String::from("not a valid domain!!\n"),
            allowlist_text: String::new(),
            idempotency_key: String::from("dns-update-bad"),
        });
    assert!(rejected.is_err());

    drop(daemon);
    let restarted = start(&dir, stub_port, Some(upstream_addr));
    let persisted = restarted
        .api()
        .get_dns_policy(GetDnsPolicyRequest {
            session_chain: restarted.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(persisted.blocklist_text, "ads.example\n");
    assert_eq!(persisted.allowlist_text, "good.ads.example\n");
    let blocked_after_restart = send_query(stub_port, 0x4444, "ads.example", 3);
    assert_eq!(blocked_after_restart[3] & 0x0f, 3);

    drop(restarted);
    upstream_stop.store(true, Ordering::Relaxed);
    drop(upstream_worker.join());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn dns_policy_rejects_state_that_cannot_be_reloaded() {
    let dir = std::env::temp_dir().join(format!("quantlinks-dns-cap-{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let daemon = start(&dir, free_port(), None);
    let oversized = "ads.example\n".repeat(220_000);
    let rejected = daemon
        .api()
        .update_dns_blocklist(UpdateDnsBlocklistRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            blocklist_text: oversized,
            allowlist_text: String::new(),
            idempotency_key: String::from("dns-oversized"),
        });
    assert!(rejected.is_err());
    let persisted = daemon
        .api()
        .get_dns_policy(GetDnsPolicyRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(persisted.blocklist_text, "");
    drop(daemon);
    drop(std::fs::remove_dir_all(dir));
}

#[test]
fn emergency_stop_stops_the_dns_stub() {
    let dir = std::env::temp_dir().join(format!("quantlinks-dns-stop-{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let daemon = start(&dir, free_port(), None);
    let stopped = daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from("test"),
            idempotency_key: String::from("dns-emergency"),
        })
        .unwrap();
    assert!(stopped.completed);
    let status = daemon
        .api()
        .get_dns_policy(GetDnsPolicyRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap()
        .status
        .unwrap();
    assert!(!status.stub_enabled);
    drop(daemon);
    drop(std::fs::remove_dir_all(dir));
}
