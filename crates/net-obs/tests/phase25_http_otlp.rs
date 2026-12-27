// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 transport test: HTTP OTLP export reaches a local collector with a
//! redacted JSON payload and rejects non-2xx/invalid endpoints.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_alloc,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration test runs a deterministic localhost HTTP collector"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::string::String;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use net_obs::{
    ExportOutcome, HttpOtlpTransport, LogLevel, ObservabilityConfig, ObservabilityPipeline,
    OtlpTransport, QlogStore, QlogStoreConfig,
};

#[test]
fn http_otlp_transport_posts_redacted_json_to_local_collector() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let captured: Arc<Mutex<Vec<u8>>> = Arc::new(Mutex::new(Vec::new()));
    let captured_server = Arc::clone(&captured);
    let server = std::thread::spawn(move || {
        let (mut stream, _peer) = listener.accept().unwrap();
        let mut request = Vec::new();
        let mut buffer = [0_u8; 1024];
        loop {
            let read = stream.read(&mut buffer).unwrap();
            if read == 0 {
                break;
            }
            request.extend_from_slice(&buffer[..read]);
            if let Some(position) = request.windows(4).position(|window| window == b"\r\n\r\n")
                && request.len() >= position + 4 + 2
            {
                let header = String::from_utf8_lossy(&request[..position]).into_owned();
                let content_length = header
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(':')?;
                        if name.eq_ignore_ascii_case("content-length") {
                            value.trim().parse::<usize>().ok()
                        } else {
                            None
                        }
                    })
                    .unwrap_or(0);
                if request.len() >= position + 4 + content_length {
                    break;
                }
            }
        }
        *captured_server.lock().unwrap() = request;
        stream
            .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}")
            .unwrap();
    });

    let endpoint = format!("http://{addr}/v1/otlp");
    let config = ObservabilityConfig::otlp(&endpoint).unwrap();
    let mut pipeline = ObservabilityPipeline::new(
        config,
        QlogStore::new(QlogStoreConfig::new(4096, 1).unwrap()),
    );
    pipeline.log(
        1,
        LogLevel::Info,
        "test",
        "peer 192.0.2.9 token=secret-value",
        BTreeMap::new(),
    );
    let mut transport = HttpOtlpTransport::new(2_000).unwrap();
    let outcome = pipeline.export_otlp(&mut transport).unwrap();
    assert!(matches!(outcome, ExportOutcome::Exported { .. }));
    server.join().unwrap();
    let request = String::from_utf8_lossy(&captured.lock().unwrap()[..]).into_owned();
    assert!(request.starts_with("POST /v1/otlp HTTP/1.1\r\n"));
    assert!(request.contains("Content-Type: application/json"));
    assert!(request.contains("quantlinks.node"));
    assert!(request.contains("\"logs\":"));
    assert!(!request.contains("secret-value"));
    assert!(!request.contains("192.0.2.9"));
    assert!(HttpOtlpTransport::new(0).is_err());
    assert!(
        HttpOtlpTransport::default()
            .send("https://example.invalid", b"{}")
            .is_err()
    );
    assert!(
        ObservabilityPipeline::new(
            ObservabilityConfig::disabled(),
            QlogStore::new(QlogStoreConfig::new(64, 1).unwrap()),
        )
        .diagnostics_line()
        .contains("telemetry=disabled")
    );
}
