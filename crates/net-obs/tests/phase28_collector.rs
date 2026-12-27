// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 28 telemetry collector tests: opt-in OTLP JSON receipt, bounded body,
//! defensive redaction, and health endpoint.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise loopback OTLP collector fixtures"
)]

use core::net::SocketAddr;
use core::time::Duration;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::Command;
use std::thread;

use net_obs::{CollectorConfig, TelemetryCollector};

fn request(addr: SocketAddr, body: &str) -> String {
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let req = format!(
        "POST /v1/otlp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(req.as_bytes()).unwrap();
    let mut response = String::new();
    stream.read_to_string(&mut response).unwrap();
    response
}

#[test]
fn collector_receives_redacted_otlp_and_enforces_limits() {
    let collector = TelemetryCollector::bind(
        "127.0.0.1:0".parse().unwrap(),
        CollectorConfig {
            max_body_bytes: 256,
        },
    )
    .unwrap();
    let addr = collector.local_addr().unwrap();
    let serving = collector.clone();
    let thread = thread::spawn(move || serving.serve_n(3).unwrap());

    let secret = "Bearer topsecretvalue123456";
    let payload =
        format!("{{\"resource\":\"quantlinks.node\",\"logs\":[{{\"message\":\"{secret}\"}}]}}");
    let ok = request(addr, &payload);
    assert!(ok.starts_with("HTTP/1.1 200"));
    let invalid = request(addr, "not json");
    assert!(invalid.starts_with("HTTP/1.1 400"));
    let huge = request(addr, &format!("{{\"data\":\"{}\"}}", "x".repeat(300)));
    assert!(huge.starts_with("HTTP/1.1 413"));
    thread.join().unwrap();

    let received = collector.received();
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].path, "/v1/otlp");
    let stored = String::from_utf8(received[0].payload.clone()).unwrap();
    assert!(!stored.contains("topsecretvalue123456"));
    assert!(stored.contains("REDACTED"));
    assert_eq!(collector.request_count(), 3);
}

#[test]
fn collector_binary_help_and_smoke() {
    let bin = env!("CARGO_BIN_EXE_quantlinks-telemetry-collector");
    let help = Command::new(bin).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("quantlinks-telemetry-collector"));
    let smoke = Command::new(bin).arg("--smoke").output().unwrap();
    assert!(smoke.status.success());
    let text = String::from_utf8_lossy(&smoke.stdout);
    assert!(text.contains("\"role\":\"telemetry-collector\""));
    assert!(text.contains("\"status\":\"ready\""));
}

#[test]
fn collector_keeps_serving_after_client_disconnects_before_reading_response() {
    let collector =
        TelemetryCollector::bind("127.0.0.1:0".parse().unwrap(), CollectorConfig::default())
            .unwrap();
    let addr = collector.local_addr().unwrap();
    let serving = collector.clone();
    let thread = thread::spawn(move || serving.serve_n(2).unwrap());

    let payload = "{\"resource\":\"quantlinks.node\",\"logs\":[]}";
    let req = format!(
        "POST /v1/otlp HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    let mut stream = TcpStream::connect(addr).unwrap();
    stream.write_all(req.as_bytes()).unwrap();
    let mut partial = [0_u8; 64];
    let _read = stream.read(&mut partial);
    drop(stream);

    let ok = request(addr, payload);
    assert!(ok.starts_with("HTTP/1.1 200"));
    thread.join().unwrap();
    let received = collector.received();
    assert_eq!(received.len(), 2);
    assert_eq!(received[0].path, "/v1/otlp");
}
