// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 two-process live transport test: a child test process runs a real
//! `noq` QUIC server, and the parent process connects over loopback UDP,
//! validates ALPN, exchanges a bidirectional stream and RFC 9221 datagrams,
//! and verifies clean process shutdown.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::disallowed_methods,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test launches its own test binary as the remote peer and uses stdout for readiness handshake"
)]

use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

use net_transport_io::{
    LiveEndpoint, build_client_config, build_server_config, root_store_from_certificates,
};
use net_transport_proto::{Plane, TransportTuning};
use noq::rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};

const CHILD_ENV: &str = "QL_PHASE26_CHILD";
const CERT_ENV: &str = "QL_PHASE26_CERT";
const KEY_ENV: &str = "QL_PHASE26_KEY";

fn loopback(port: u16) -> SocketAddr {
    SocketAddr::from((Ipv4Addr::LOCALHOST, port))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_process_child_server_helper() {
    if std::env::var_os(CHILD_ENV).is_none() {
        return;
    }
    let cert_path = std::env::var(CERT_ENV).unwrap();
    let key_path = std::env::var(KEY_ENV).unwrap();
    let cert_bytes = std::fs::read(cert_path).unwrap();
    let key_bytes = std::fs::read(key_path).unwrap();
    let cert = CertificateDer::from(cert_bytes);
    let key = PrivatePkcs8KeyDer::from(key_bytes);
    let server_config = build_server_config(
        vec![cert],
        key.into(),
        &[Plane::Control],
        &TransportTuning::default(),
    )
    .unwrap();
    let endpoint = LiveEndpoint::server(loopback(0), server_config, &[Plane::Control]).unwrap();
    let address = endpoint.local_addr().unwrap();
    println!("READY {address}");
    std::io::stdout().flush().unwrap();

    let accepted = tokio::time::timeout(Duration::from_secs(10), endpoint.accept())
        .await
        .unwrap()
        .unwrap();
    let mut stream = tokio::time::timeout(Duration::from_secs(5), accepted.accept_bi())
        .await
        .unwrap()
        .unwrap();
    let request = stream.read_to_end(4_096).await.unwrap();
    assert_eq!(request, b"two-process-request");
    stream.write_all(b"two-process-response").await.unwrap();
    stream.finish().unwrap();
    let datagram = tokio::time::timeout(Duration::from_secs(5), accepted.read_datagram())
        .await
        .unwrap()
        .unwrap();
    accepted.send_datagram(&datagram).await.unwrap();
    tokio::time::sleep(Duration::from_millis(10)).await;
    endpoint.close(0, b"done").unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_process_handshake_stream_and_datagram_over_loopback() {
    let cert = rcgen::generate_simple_self_signed(vec![String::from("quantlinks.test")]).unwrap();
    let cert_der = cert.cert.der().clone();
    let key_bytes = cert.signing_key.serialize_der();
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p26-two-process-{}", std::process::id()));
    let _existing = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let cert_path = dir.join("server.der");
    let key_path = dir.join("server-key.der");
    std::fs::write(&cert_path, cert_der.as_ref()).unwrap();
    std::fs::write(&key_path, key_bytes).unwrap();

    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--exact")
        .arg("--nocapture")
        .arg("two_process_child_server_helper")
        .env(CHILD_ENV, "1")
        .env(CERT_ENV, &cert_path)
        .env(KEY_ENV, &key_path)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let mut reader = BufReader::new(stdout);
    let mut ready_address = None;
    let mut line = String::new();
    while reader.read_line(&mut line).unwrap() > 0 {
        if let Some(rest) = line.trim().strip_prefix("READY ") {
            ready_address = Some(rest.parse::<SocketAddr>().unwrap());
            break;
        }
        line.clear();
    }
    let address = ready_address.expect("child did not print READY address");

    let roots = root_store_from_certificates(core::slice::from_ref(&cert_der)).unwrap();
    let client_config =
        build_client_config(roots, &[Plane::Control], &TransportTuning::default()).unwrap();
    let client = LiveEndpoint::client(loopback(0), client_config, &[Plane::Control]).unwrap();
    let connected = tokio::time::timeout(
        Duration::from_secs(5),
        client.connect(address, "quantlinks.test"),
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(connected.plane(), Plane::Control);
    let mut stream = connected.open_bi().await.unwrap();
    stream.write_all(b"two-process-request").await.unwrap();
    stream.finish().unwrap();
    let response = tokio::time::timeout(Duration::from_secs(5), stream.read_to_end(4_096))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(response, b"two-process-response");
    connected.send_datagram(b"process-datagram").await.unwrap();
    let echo = tokio::time::timeout(Duration::from_secs(5), connected.read_datagram())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(echo, b"process-datagram");
    connected.close(0, b"done").unwrap();
    let status = child.wait().unwrap();
    assert!(status.success(), "child process failed: {status}");
    let _cleanup = std::fs::remove_dir_all(&dir);
}
