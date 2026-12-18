//! Phase 22 web-mode integration: loopback server serves the shared bundle
//! with strict CSP and authenticated API bridge, while static/API policies
//! reject cookies, bad Host/Origin, and missing tokens.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::format_push_string,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests drive deterministic loopback HTTP fixtures"
)]

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use node_daemon::{
    Daemon, DaemonConfig, DaemonError, MemoryJournal, MockHostNetwork, NodeRole, WebPolicy,
    WebRequest,
};
use serde_json::Value;

fn free_port() -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    port
}

fn http_exchange(port: u16, raw_request: &str) -> (u16, String, String) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .set_write_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(raw_request.as_bytes()).unwrap();
    stream.flush().unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let text = String::from_utf8_lossy(&response).into_owned();
    let (head, body) = text
        .split_once("\r\n\r\n")
        .map_or((text.as_str(), ""), |(head, body)| (head, body));
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0);
    (status, head.to_owned(), body.to_owned())
}

fn api_post(
    port: u16,
    path: &str,
    token: Option<&str>,
    origin: Option<&str>,
    body: &str,
) -> (u16, Value) {
    let mut request = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n",
        body.len()
    );
    if let Some(origin) = origin {
        request.push_str(&format!("Origin: {origin}\r\n"));
    }
    if let Some(token) = token {
        request.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    request.push_str("\r\n");
    request.push_str(body);
    let (status, _head, response_body) = http_exchange(port, &request);
    let value = serde_json::from_str(&response_body).unwrap_or(Value::Null);
    (status, value)
}

#[test]
fn web_policy_static_assets_skip_token_but_reject_host_origin_cookie_and_methods() {
    let token = node_daemon::SessionToken::generate().unwrap();
    let disabled = WebPolicy::disabled(token.clone());
    let request = WebRequest::new("GET", Some("127.0.0.1:9443"), None, None, None);
    assert!(matches!(
        disabled.authorize_static(&request),
        Err(DaemonError::WebDisabled)
    ));

    let policy = WebPolicy::for_loopback(9443, token.clone()).unwrap();
    let good = WebRequest::new("GET", Some("127.0.0.1:9443"), None, None, None);
    policy.authorize_static(&good).unwrap();

    let wrong_host = WebRequest::new("GET", Some("evil.example:9443"), None, None, None);
    assert!(matches!(
        policy.authorize_static(&wrong_host),
        Err(DaemonError::WebHardening(_))
    ));
    let cookie = WebRequest::new(
        "GET",
        Some("127.0.0.1:9443"),
        None,
        Some("session=forged"),
        None,
    );
    assert!(matches!(
        policy.authorize_static(&cookie),
        Err(DaemonError::WebHardening(_))
    ));
    let wrong_origin = WebRequest::new(
        "GET",
        Some("127.0.0.1:9443"),
        Some("http://evil.example"),
        None,
        None,
    );
    assert!(matches!(
        policy.authorize_static(&wrong_origin),
        Err(DaemonError::WebHardening(_))
    ));
    let post = WebRequest::new(
        "POST",
        Some("127.0.0.1:9443"),
        Some("http://127.0.0.1:9443"),
        None,
        None,
    );
    assert!(matches!(
        policy.authorize_static(&post),
        Err(DaemonError::WebHardening(_))
    ));
}

#[test]
fn web_mode_disabled_by_default() {
    let host = MockHostNetwork::new();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([11_u8; 32]),
    )
    .unwrap();
    assert!(!daemon.web_policy().is_enabled());
    assert!(matches!(daemon.web_server(), Err(DaemonError::WebDisabled)));
}

#[test]
fn web_server_serves_bundle_and_hardened_api_bridge_end_to_end() {
    let port = free_port();
    let host = MockHostNetwork::new();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([12_u8; 32])
        .with_web_port(port),
    )
    .unwrap();
    let token = daemon.credentials().bearer_token.expose().to_owned();
    let server = daemon.web_server().unwrap();
    assert_eq!(server.local_addr().unwrap().port(), port);
    let _server_thread = std::thread::spawn(move || {
        let _outcome = server.serve_forever();
    });

    // Static bundle is served without a token but with strict CSP/headers.
    let (status, head, body) = http_exchange(
        port,
        &format!("GET / HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(status, 200);
    assert!(body.contains("<div id=\"app\"></div>"));
    assert!(body.contains("/app.js"));
    assert!(head.contains("Content-Security-Policy: default-src 'self'"));
    assert!(head.contains("script-src 'self'"));
    assert!(!head.contains("unsafe-inline"));
    assert!(!head.contains("unsafe-eval"));
    assert!(head.contains("X-Content-Type-Options: nosniff"));
    assert!(head.contains("Referrer-Policy: no-referrer"));
    assert!(!body.contains(&token));

    let (status, _head, js) = http_exchange(
        port,
        &format!("GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(status, 200);
    assert!(js.len() > 10_000);
    assert!(!js.contains(&token));
    assert!(!js.contains("http://") && !js.contains("https://") && !js.contains("ws://"));

    let (status, _head, css) = http_exchange(
        port,
        &format!("GET /app.css HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"),
    );
    assert_eq!(status, 200);
    assert!(css.contains("Noto Sans Arabic Variable"));
    assert!(css.contains("line-break: strict"));
    assert!(css.contains("rtl"));

    // API calls require the per-launch token, matching Origin, and no cookies.
    let origin = format!("http://127.0.0.1:{port}");
    let (status, body_json) = api_post(port, "/api/status", None, Some(&origin), "{}");
    assert_eq!(status, 403);
    assert_eq!(body_json["ok"], Value::Bool(false));

    let (status, _body_json) = api_post(port, "/api/status", Some("wrong"), Some(&origin), "{}");
    assert_eq!(status, 403);

    let (status, _body_json) = api_post(
        port,
        "/api/status",
        Some(&token),
        Some("http://evil.example"),
        "{}",
    );
    assert_eq!(status, 403);

    // Cookie rejection tested with a raw request because API helper has no cookie param.
    let raw_cookie = format!(
        "POST /api/status HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nOrigin: {origin}\r\nAuthorization: Bearer {token}\r\nCookie: session=forged\r\nContent-Length: 2\r\n\r\n{{}}"
    );
    let (status, _head, _body) = http_exchange(port, &raw_cookie);
    assert_eq!(status, 403);

    let (status, body_json) = api_post(port, "/api/status", Some(&token), Some(&origin), "{}");
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));
    assert_eq!(body_json["result"]["role"], "headless-relay");
    assert_eq!(body_json["result"]["active_peers"], 0);
    assert!(!body_json.to_string().contains(&token));

    let (status, body_json) = api_post(
        port,
        "/api/explain_config",
        Some(&token),
        Some(&origin),
        "{}",
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));
    assert!(body_json["result"]["entries"].is_array());

    let (status, body_json) = api_post(
        port,
        "/api/list_workloads",
        Some(&token),
        Some(&origin),
        "{}",
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));

    let (status, body_json) = api_post(
        port,
        "/api/log_tail",
        Some(&token),
        Some(&origin),
        r#"{"max_lines":5}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));

    let (status, body_json) = api_post(
        port,
        "/api/subscribe",
        Some(&token),
        Some(&origin),
        r#"{"after_sequence":0}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));
    assert!(body_json["result"].is_array());

    // Mutations use the server-held admin chain and are not token-free.
    let (status, body_json) = api_post(
        port,
        "/api/doctor",
        Some(&token),
        Some(&origin),
        r#"{"repair":false}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));
    assert_eq!(body_json["result"]["healthy"], Value::Bool(true));

    let (status, body_json) = api_post(
        port,
        "/api/emergency_stop",
        Some(&token),
        Some(&origin),
        r#"{"reason":"web-test","idempotency_key":"web-1"}"#,
    );
    assert_eq!(status, 200);
    assert_eq!(body_json["ok"], Value::Bool(true));
    assert_eq!(body_json["result"]["completed"], Value::Bool(true));
}
