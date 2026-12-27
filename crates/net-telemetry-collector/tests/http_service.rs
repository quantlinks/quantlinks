// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! HTTP integration tests for the authenticated public telemetry service.

#![allow(
    clippy::unwrap_used,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::disallowed_methods,
    clippy::shadow_reuse,
    clippy::string_slice,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::let_underscore_must_use,
    clippy::format_push_string,
    clippy::shadow_unrelated,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    reason = "HTTP service tests use fixed loopback listeners, local identities, and deterministic fixtures"
)]

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use net_crypto::identity_from_seed;
use net_telemetry::PublicObservation;
use net_telemetry_collector::{
    ADMIN_TOKEN_BYTES, ADMIN_TOKEN_HEADER, CollectorServer, CollectorServiceConfig,
    DEFAULT_PUBLIC_WINDOW_MS, TelemetryCollector, TelemetrySubmission,
};

fn now_ms() -> u64 {
    u64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn hex(bytes: &[u8]) -> String {
    let mut out = String::new();
    for byte in bytes {
        use core::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn http_request(
    address: SocketAddr,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &str,
) -> (u16, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    let mut request = format!(
        "{method} {path} HTTP/1.1\r\nHost: {address}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
        body.len()
    );
    for (name, value) in headers {
        request.push_str(&format!("{name}: {value}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let text = String::from_utf8(response).unwrap();
    let (head, body) = text.split_once("\r\n\r\n").unwrap();
    let status = head
        .lines()
        .next()
        .unwrap()
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse::<u16>()
        .unwrap();
    (status, body.to_string())
}

fn observation(platform: &str) -> PublicObservation {
    let mut paths = BTreeSet::new();
    paths.insert(String::from("direct"));
    PublicObservation {
        protocol_version: String::from("1.1.2"),
        platform_family: platform.to_string(),
        interface_class: String::from("rnode"),
        radio_band: Some(String::from("915mhz")),
        uptime_secs: 12_000,
        peer_count: 4,
        path_types: paths,
        delivered: 100,
        dropped: 2,
        coarse_cell: None,
    }
}

#[test]
fn serves_authenticated_submissions_and_public_dataset() {
    let collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
    let token = [9_u8; ADMIN_TOKEN_BYTES];
    let token_hex = hex(&token);
    let server = Arc::new(
        CollectorServer::bind(
            "127.0.0.1:0".parse().unwrap(),
            collector,
            CollectorServiceConfig {
                admin_token: Some(token),
                ..CollectorServiceConfig::default()
            },
        )
        .unwrap(),
    );
    let address = server.local_addr().unwrap();
    let serving = Arc::clone(&server);
    let _handle = std::thread::spawn(move || {
        let _result = serving.serve_forever();
    });

    let now = now_ms();
    let window = now / DEFAULT_PUBLIC_WINDOW_MS * DEFAULT_PUBLIC_WINDOW_MS;
    let node_a = identity_from_seed(&[11_u8; 32]).unwrap();
    let node_b = identity_from_seed(&[12_u8; 32]).unwrap();
    let node_c = identity_from_seed(&[13_u8; 32]).unwrap();

    // Enrollment requires the admin token.
    let enroll_body = serde_json::json!({
        "public_key_hex": hex(node_a.public_key().as_bytes()),
        "expires_at_ms": now + 60_000,
    })
    .to_string();
    let (status, _) = http_request(address, "POST", "/v1/admin/enroll", &[], &enroll_body);
    assert_eq!(status, 401);
    let (status, _) = http_request(
        address,
        "POST",
        "/v1/admin/enroll",
        &[(ADMIN_TOKEN_HEADER, "00")],
        &enroll_body,
    );
    assert_eq!(status, 401);
    let (status, body) = http_request(
        address,
        "POST",
        "/v1/admin/enroll",
        &[(ADMIN_TOKEN_HEADER, &token_hex)],
        &enroll_body,
    );
    assert_eq!(status, 201);
    let credential_id_a =
        serde_json::from_str::<serde_json::Value>(&body).unwrap()["credential_id"]
            .as_str()
            .unwrap()
            .to_string();
    for node in [&node_b, &node_c] {
        let body = serde_json::json!({
            "public_key_hex": hex(node.public_key().as_bytes()),
            "expires_at_ms": now + 60_000,
        })
        .to_string();
        let (status, _) = http_request(
            address,
            "POST",
            "/v1/admin/enroll",
            &[(ADMIN_TOKEN_HEADER, &token_hex)],
            &body,
        );
        assert_eq!(status, 201);
    }

    // Two distinct nodes meet the public threshold.
    let submitted_at = window + 1_000;
    for (node, platform, sequence) in [
        (&node_a, "linux-x86_64", 1_u64),
        (&node_b, "linux-x86_64", 1_u64),
    ] {
        let submission =
            TelemetrySubmission::sign(node, sequence, submitted_at, vec![observation(platform)])
                .unwrap();
        let body = serde_json::to_string(&submission).unwrap();
        let (status, response) =
            http_request(address, "POST", "/v1/telemetry/submissions", &[], &body);
        assert_eq!(status, 202, "{response}");
        // Replaying the same sequence is rejected.
        let (status, _) = http_request(address, "POST", "/v1/telemetry/submissions", &[], &body);
        assert_eq!(status, 409);
    }

    // Invalid signature is rejected for an enrolled credential.
    let mut tampered =
        TelemetrySubmission::sign(&node_c, 1, submitted_at, vec![observation("linux-x86_64")])
            .unwrap();
    tampered.observations[0].platform_family = String::from("tampered");
    let body = serde_json::to_string(&tampered).unwrap();
    let (status, _) = http_request(address, "POST", "/v1/telemetry/submissions", &[], &body);
    assert_eq!(status, 401);

    // Malformed JSON is a bad request.
    let (status, _) = http_request(
        address,
        "POST",
        "/v1/telemetry/submissions",
        &[],
        "{not json",
    );
    assert_eq!(status, 400);

    // Public dataset returns only aggregate cells.
    let (status, body) = http_request(
        address,
        "GET",
        &format!("/v1/telemetry/public/{window}"),
        &[],
        "",
    );
    assert_eq!(status, 200);
    let dataset: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(dataset["platform_family"][0]["value"], "linux-x86_64");
    assert_eq!(dataset["platform_family"][0]["nodes"], 2);
    assert_eq!(dataset["delivered_total"], 200);
    assert!(!body.contains(&credential_id_a));
    assert!(!body.to_ascii_lowercase().contains("credential"));

    let (status, _) = http_request(address, "GET", "/v1/telemetry/public/not-a-number", &[], "");
    assert_eq!(status, 400);

    // Revocation takes effect immediately.
    let revoke_body = serde_json::json!({"credential_id": credential_id_a}).to_string();
    let (status, _) = http_request(
        address,
        "POST",
        "/v1/admin/revoke",
        &[(ADMIN_TOKEN_HEADER, &token_hex)],
        &revoke_body,
    );
    assert_eq!(status, 200);
    let revoked_submission = TelemetrySubmission::sign(
        &node_a,
        2,
        submitted_at + 2_000,
        vec![observation("linux-x86_64")],
    )
    .unwrap();
    let (status, _) = http_request(
        address,
        "POST",
        "/v1/telemetry/submissions",
        &[],
        &serde_json::to_string(&revoked_submission).unwrap(),
    );
    assert_eq!(status, 401);

    let (status, body) = http_request(address, "GET", "/healthz", &[], "");
    assert_eq!(status, 200);
    let health: serde_json::Value = serde_json::from_str(&body).unwrap();
    assert_eq!(health["status"], "ok");
    assert_eq!(health["admin_enabled"], true);
    assert_eq!(health["accepted"], 2);
    assert!(server.request_count() >= 14);
}

#[test]
fn rejects_methods_oversized_bodies_and_disabled_admin() {
    let collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
    let server = Arc::new(
        CollectorServer::bind(
            "127.0.0.1:0".parse().unwrap(),
            collector,
            CollectorServiceConfig {
                max_body_bytes: 32,
                admin_token: None,
            },
        )
        .unwrap(),
    );
    let address = server.local_addr().unwrap();
    let serving = Arc::clone(&server);
    let _handle = std::thread::spawn(move || {
        let _result = serving.serve_forever();
    });

    let (status, _) = http_request(address, "GET", "/v1/telemetry/submissions", &[], "");
    assert_eq!(status, 405);
    let (status, _) = http_request(address, "DELETE", "/healthz", &[], "");
    assert_eq!(status, 404);
    let (status, _) = http_request(
        address,
        "POST",
        "/v1/telemetry/submissions",
        &[],
        &"x".repeat(64),
    );
    assert_eq!(status, 413);
    let (status, _) = http_request(address, "POST", "/v1/admin/enroll", &[], "{}");
    assert_eq!(status, 403);
    let (status, _) = http_request(address, "GET", "/healthz", &[], "");
    assert_eq!(status, 200);
    assert!(server.rejected_count() >= 4);
}

#[test]
fn slow_connection_does_not_starve_health_checks() {
    let collector = TelemetryCollector::new(DEFAULT_PUBLIC_WINDOW_MS, 2).unwrap();
    let server = Arc::new(
        CollectorServer::bind(
            "127.0.0.1:0".parse().unwrap(),
            collector,
            CollectorServiceConfig::default(),
        )
        .unwrap(),
    );
    let address = server.local_addr().unwrap();
    let serving = Arc::clone(&server);
    let _handle = std::thread::spawn(move || {
        let _result = serving.serve_forever();
    });

    // Open an incomplete request that dribbles slowly without finishing headers.
    let mut slow = TcpStream::connect(address).unwrap();
    slow.write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n")
        .unwrap();

    let mut health = TcpStream::connect(address).unwrap();
    health
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    health
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut response = Vec::new();
    health.read_to_end(&mut response).unwrap();
    let text = String::from_utf8(response).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
    drop(slow);
}
