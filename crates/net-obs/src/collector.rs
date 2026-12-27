// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal opt-in OTLP/HTTP JSON collector reference implementation.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    reason = "reference collector parses bounded HTTP/1.1 requests and stores redacted opt-in payloads"
)]

use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::net::SocketAddr;
use core::time::Duration;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::Mutex;

use serde::de::IgnoredAny;

use crate::redaction::Redactor;

/// Maximum accepted HTTP header bytes for the reference collector.
pub const MAX_COLLECTOR_HEADER_BYTES: usize = 16_384;
/// Default maximum accepted OTLP payload bytes.
pub const DEFAULT_MAX_COLLECTOR_BODY_BYTES: usize = 1_048_576;

/// Collector configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CollectorConfig {
    /// Maximum accepted payload body bytes.
    pub max_body_bytes: usize,
}

impl Default for CollectorConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: DEFAULT_MAX_COLLECTOR_BODY_BYTES,
        }
    }
}

/// Maximum number of retained redacted OTLP payloads.
const MAX_RETAINED_PAYLOADS: usize = 256;
/// Maximum total retained payload bytes.
const MAX_RETAINED_BYTES: usize = 16 * 1024 * 1024;

/// One redacted OTLP payload received by the reference collector.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceivedOtlp {
    /// Request path such as `/v1/otlp`.
    pub path: String,
    /// JSON payload bytes after collector-side defensive redaction.
    pub payload: Vec<u8>,
}

/// Minimal loopback/local HTTP OTLP collector used by tests and reference deployments.
#[derive(Clone)]
pub struct TelemetryCollector {
    /// Bound listener.
    listener: Arc<TcpListener>,
    /// Collector bounds.
    config: CollectorConfig,
    /// Redacted received payloads retained in a bounded ring buffer.
    received: Arc<Mutex<VecDeque<ReceivedOtlp>>>,
    /// HTTP request count.
    requests: Arc<Mutex<u64>>,
}

impl fmt::Debug for TelemetryCollector {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TelemetryCollector")
            .field("config", &self.config)
            .field("local_addr", &self.local_addr().ok())
            .field(
                "received",
                &self.received.lock().map_or(0, |items| items.len()),
            )
            .field("requests", &self.request_count())
            .finish_non_exhaustive()
    }
}

impl TelemetryCollector {
    /// Binds a collector to `addr` with the supplied bounds.
    ///
    /// # Errors
    ///
    /// Returns I/O errors for invalid bounds or bind failures.
    pub fn bind(addr: SocketAddr, config: CollectorConfig) -> Result<Self, std::io::Error> {
        if config.max_body_bytes == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "collector max body bytes must be non-zero",
            ));
        }
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener: Arc::new(listener),
            config,
            received: Arc::new(Mutex::new(VecDeque::new())),
            requests: Arc::new(Mutex::new(0)),
        })
    }

    /// Returns the bound local address.
    ///
    /// # Errors
    ///
    /// Returns OS errors if listener metadata cannot be read.
    pub fn local_addr(&self) -> Result<SocketAddr, std::io::Error> {
        self.listener.local_addr()
    }

    /// Returns a snapshot of received redacted OTLP payloads.
    #[must_use]
    pub fn received(&self) -> Vec<ReceivedOtlp> {
        self.received
            .lock()
            .map_or_else(|_| Vec::new(), |items| items.iter().cloned().collect())
    }

    /// Returns the number of handled HTTP requests.
    #[must_use]
    pub fn request_count(&self) -> u64 {
        self.requests.lock().map_or(0, |count| *count)
    }

    /// Serves exactly one request.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_once(&self) -> Result<(), std::io::Error> {
        let (stream, _remote) = self.listener.accept()?;
        self.handle_stream(stream);
        Ok(())
    }

    /// Serves `count` requests and returns.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_n(&self, count: u64) -> Result<(), std::io::Error> {
        for _ in 0..count {
            self.serve_once()?;
        }
        Ok(())
    }

    /// Serves requests until the listener fails.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_forever(&self) -> Result<(), std::io::Error> {
        loop {
            if let Err(error) = self.serve_once() {
                if error.kind() == std::io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
        }
    }

    fn handle_stream(&self, mut stream: TcpStream) {
        let _timeout_read = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _timeout_write = stream.set_write_timeout(Some(Duration::from_secs(5)));
        if let Ok(mut count) = self.requests.lock() {
            *count = count.saturating_add(1);
        }
        let request = match read_request(&mut stream, self.config.max_body_bytes) {
            Ok(request) => request,
            Err((status, message)) => {
                let _error_response = write_json_response(&mut stream, status, message.as_bytes());
                return;
            }
        };
        if request.method == "GET" && request.path == "/healthz" {
            let received = self.received.lock().map_or(0, |items| items.len());
            let body = serde_json::json!({
                "status": "ok",
                "role": "telemetry-collector",
                "version": env!("CARGO_PKG_VERSION"),
                "received": received,
                "requests": self.request_count(),
            })
            .to_string();
            let _ignored = write_json_response(&mut stream, 200, body.as_bytes());
            return;
        }
        if request.method == "GET" && request.path == "/metrics" {
            let received = self.received.lock().map_or(0, |items| items.len());
            let body = serde_json::json!({
                "role": "telemetry-collector",
                "version": env!("CARGO_PKG_VERSION"),
                "received": received,
                "requests": self.request_count(),
                "max_body_bytes": self.config.max_body_bytes,
                "metrics": crate::host::collect_host_metrics("quantlinks-telemetry-collector"),
            });
            let encoded = serde_json::to_string(&body).unwrap_or_else(|_| String::from("{}"));
            let _ignored = write_json_response(&mut stream, 200, encoded.as_bytes());
            return;
        }
        if request.method != "POST" {
            let _ignored =
                write_json_response(&mut stream, 405, b"{\"error\":\"method not allowed\"}");
            return;
        }
        if !request.path.starts_with("/v1/") {
            let _ignored =
                write_json_response(&mut stream, 404, b"{\"error\":\"unknown OTLP path\"}");
            return;
        }
        let Ok(text) = core::str::from_utf8(&request.body) else {
            let _utf8_response =
                write_json_response(&mut stream, 400, b"{\"error\":\"invalid UTF-8\"}");
            return;
        };
        if serde_json::from_str::<IgnoredAny>(text).is_err() {
            let _ignored =
                write_json_response(&mut stream, 400, b"{\"error\":\"invalid OTLP JSON\"}");
            return;
        }
        let redacted = Redactor::new().redact_text(text);
        let payload = redacted.into_bytes();
        if payload.len() > MAX_RETAINED_BYTES {
            let _ignored = write_json_response(
                &mut stream,
                413,
                b"{\"error\":\"payload exceeds collector retention bound\"}",
            );
            return;
        }
        if let Ok(mut items) = self.received.lock() {
            let mut retained_bytes: usize = items.iter().map(|item| item.payload.len()).sum();
            while items.len() >= MAX_RETAINED_PAYLOADS
                || retained_bytes.saturating_add(payload.len()) > MAX_RETAINED_BYTES
            {
                let Some(dropped) = items.pop_front() else {
                    break;
                };
                retained_bytes = retained_bytes.saturating_sub(dropped.payload.len());
            }
            items.push_back(ReceivedOtlp {
                path: request.path,
                payload,
            });
        }
        // The request is fully handled and recorded before the response is sent.
        // A client may close early (for example after reading only part of the
        // response); treat that as a connection-level event rather than letting
        // one disconnect terminate a serving loop.
        let _ignored = write_json_response(&mut stream, 200, b"{\"partialSuccess\":{}}");
    }
}

struct HttpRequest {
    method: String,
    path: String,
    body: Vec<u8>,
}

fn read_request(
    stream: &mut TcpStream,
    max_body_bytes: usize,
) -> Result<HttpRequest, (u16, String)> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 2048];
    loop {
        let read = stream
            .read(&mut buffer)
            .map_err(|_| (400, String::from("bad request")))?;
        if read == 0 {
            return Err((400, String::from("truncated request")));
        }
        let chunk = buffer
            .get(..read)
            .ok_or_else(|| (400, String::from("bad request")))?;
        bytes.extend_from_slice(chunk);
        if bytes.len() > MAX_COLLECTOR_HEADER_BYTES.saturating_add(max_body_bytes) {
            return Err((413, String::from("payload too large")));
        }
        if let Some(end) = find_header_end(&bytes) {
            let header_bytes = bytes
                .get(..end)
                .ok_or_else(|| (400, String::from("bad request")))?;
            let headers = core::str::from_utf8(header_bytes)
                .map_err(|_| (400, String::from("non-utf8 headers")))?;
            let mut lines = headers.lines();
            let first = lines
                .next()
                .ok_or_else(|| (400, String::from("missing request line")))?;
            let mut parts = first.split_whitespace();
            let method = parts
                .next()
                .ok_or_else(|| (400, String::from("missing method")))?
                .to_string();
            let path = parts
                .next()
                .ok_or_else(|| (400, String::from("missing path")))?
                .to_string();
            let mut content_length = 0usize;
            for line in lines {
                if let Some((name, value)) = line.split_once(':')
                    && name.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = value
                        .trim()
                        .parse::<usize>()
                        .map_err(|_| (400, String::from("invalid content-length")))?;
                }
            }
            if content_length > max_body_bytes {
                return Err((413, String::from("payload exceeds collector bound")));
            }
            let body_start = end.saturating_add(4);
            while bytes.len().saturating_sub(body_start) < content_length {
                let body_read = stream
                    .read(&mut buffer)
                    .map_err(|_| (400, String::from("truncated body")))?;
                if body_read == 0 {
                    return Err((400, String::from("truncated body")));
                }
                let body_chunk = buffer
                    .get(..body_read)
                    .ok_or_else(|| (400, String::from("bad request")))?;
                bytes.extend_from_slice(body_chunk);
                if bytes.len() > MAX_COLLECTOR_HEADER_BYTES.saturating_add(max_body_bytes) {
                    return Err((413, String::from("payload too large")));
                }
            }
            let body = bytes
                .get(body_start..body_start.saturating_add(content_length))
                .ok_or_else(|| (400, String::from("bad body range")))?
                .to_vec();
            return Ok(HttpRequest { method, path, body });
        }
    }
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn write_json_response(
    stream: &mut TcpStream,
    status: u16,
    body: &[u8],
) -> Result<(), std::io::Error> {
    let reason = match status {
        200 => "OK",
        400 => "Bad Request",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        503 => "Service Unavailable",
        _ => "Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}
