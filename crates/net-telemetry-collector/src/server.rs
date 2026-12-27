// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal bounded HTTP/1.1 front end for authenticated public telemetry.
//!
//! The service exposes only:
//! - `GET /healthz`
//! - `GET /v1/telemetry/public/{window_start_ms}` (threshold-suppressed public dataset)
//! - `POST /v1/telemetry/submissions` (signed public-safe submission)
//! - `POST /v1/admin/enroll` and `POST /v1/admin/revoke` (owner admin token required)
//!
//! Admin endpoints are disabled unless an admin token is configured. Request
//! headers and bodies are bounded, connections are short-lived, and all
//! collector state mutations are serialized under a mutex.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::disallowed_methods,
    reason = "bounded HTTP/1.1 parsing uses fixed-size header/body reads and explicit status mapping; SystemTime provides submission wall-clock timestamps"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Mutex, mpsc};
use std::thread;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::{
    COLLECTOR_ADMIN_SCOPE, CollectorAdminAuthorization, CollectorError, CredentialId,
    TelemetryCollector, TelemetrySubmission,
};

/// Maximum accepted HTTP header bytes.
pub const MAX_SERVICE_HEADER_BYTES: usize = 16_384;
/// Default maximum accepted request body bytes.
pub const DEFAULT_MAX_SERVICE_BODY_BYTES: usize = 512 * 1024;
/// Header carrying the hex-encoded admin token for admin endpoints.
pub const ADMIN_TOKEN_HEADER: &str = "x-quantlinks-admin-token";
/// Admin token bytes required by admin endpoints.
pub const ADMIN_TOKEN_BYTES: usize = 32;
/// Maximum wall-clock duration allowed to receive a complete request.
pub const MAX_REQUEST_DURATION: Duration = Duration::from_secs(5);
/// Maximum concurrent connections served at once.
pub const MAX_SERVICE_CONNECTIONS: usize = 32;
const READ_CHUNK_BYTES: usize = 2048;
/// Number of bounded HTTP connection worker threads.
const SERVICE_WORKER_THREADS: usize = 8;
/// Maximum accepted connections queued for workers.
const SERVICE_CONNECTION_QUEUE: usize = MAX_SERVICE_CONNECTIONS;

/// Service configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectorServiceConfig {
    /// Maximum accepted request body bytes.
    pub max_body_bytes: usize,
    /// Optional owner admin token enabling enrollment/revocation endpoints.
    pub admin_token: Option<[u8; ADMIN_TOKEN_BYTES]>,
}

impl Default for CollectorServiceConfig {
    fn default() -> Self {
        Self {
            max_body_bytes: DEFAULT_MAX_SERVICE_BODY_BYTES,
            admin_token: None,
        }
    }
}

/// Decodes a hex admin token into fixed 32-byte form.
///
/// # Errors
///
/// Returns an invalid-observation error when the text is not 64 hex chars.
pub fn decode_admin_token_hex(text: &str) -> Result<[u8; ADMIN_TOKEN_BYTES], CollectorError> {
    let trimmed = text.trim();
    let bytes = decode_hex(trimmed)?;
    bytes
        .try_into()
        .map_err(|_| CollectorError::InvalidObservation)
}

/// HTTP service wrapping one authenticated telemetry collector.
pub struct CollectorServer {
    listener: TcpListener,
    state: Arc<ServiceState>,
    config: CollectorServiceConfig,
}

struct ServiceState {
    collector: Mutex<TelemetryCollector>,
    requests: AtomicU64,
    accepted: AtomicU64,
    rejected: AtomicU64,
    active_connections: AtomicUsize,
}

impl core::fmt::Debug for CollectorServer {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("CollectorServer")
            .field("local_addr", &self.local_addr().ok())
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

impl CollectorServer {
    /// Binds the HTTP service to `addr`.
    ///
    /// # Errors
    ///
    /// Returns I/O errors for invalid body bounds or bind failures.
    pub fn bind(
        addr: SocketAddr,
        collector: TelemetryCollector,
        config: CollectorServiceConfig,
    ) -> Result<Self, std::io::Error> {
        if config.max_body_bytes == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "collector service max body bytes must be non-zero",
            ));
        }
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener,
            state: Arc::new(ServiceState {
                collector: Mutex::new(collector),
                requests: AtomicU64::new(0),
                accepted: AtomicU64::new(0),
                rejected: AtomicU64::new(0),
                active_connections: AtomicUsize::new(0),
            }),
            config,
        })
    }

    /// Returns the bound local address.
    ///
    /// # Errors
    ///
    /// Returns OS errors when listener metadata cannot be read.
    pub fn local_addr(&self) -> Result<SocketAddr, std::io::Error> {
        self.listener.local_addr()
    }

    /// Returns how many HTTP requests were handled.
    #[must_use]
    pub fn request_count(&self) -> u64 {
        self.state.requests.load(Ordering::Relaxed)
    }

    /// Returns how many submissions were accepted.
    #[must_use]
    pub fn accepted_count(&self) -> u64 {
        self.state.accepted.load(Ordering::Relaxed)
    }

    /// Returns how many requests were rejected with an error status.
    #[must_use]
    pub fn rejected_count(&self) -> u64 {
        self.state.rejected.load(Ordering::Relaxed)
    }

    /// Serves exactly one request.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_once(&self) -> Result<(), std::io::Error> {
        let (stream, _remote) = self.listener.accept()?;
        handle_stream(&self.state, &self.config, stream);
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

    /// Serves requests until `stop` is set, using a bounded worker pool.
    /// Call [`Self::wake`] after setting `stop` to interrupt blocking accept.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_until(&self, stop: &AtomicBool) -> Result<(), std::io::Error> {
        self.serve_pool(Some(stop), None)
    }

    /// Serves requests until the listener fails using a bounded worker pool.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_forever(&self) -> Result<(), std::io::Error> {
        self.serve_pool(None, None)
    }

    /// Wakes a blocked `serve_until` accept loop so shutdown can join it.
    pub fn wake(&self) {
        if let Ok(addr) = self.listener.local_addr() {
            let target = match addr {
                SocketAddr::V4(v4) if v4.ip().is_unspecified() => {
                    SocketAddr::from(([127, 0, 0, 1], v4.port()))
                }
                SocketAddr::V6(v6) if v6.ip().is_unspecified() => {
                    SocketAddr::from(([0, 0, 0, 0, 0, 0, 0, 1], v6.port()))
                }
                other => other,
            };
            let _ignored = TcpStream::connect_timeout(&target, Duration::from_millis(100));
        }
    }

    /// Dispatches accepted connections to a fixed bounded worker pool.
    fn serve_pool(
        &self,
        stop: Option<&AtomicBool>,
        limit: Option<u64>,
    ) -> Result<(), std::io::Error> {
        thread::scope(|scope| {
            let (sender, receiver) = mpsc::sync_channel::<TcpStream>(SERVICE_CONNECTION_QUEUE);
            let receiver = Arc::new(Mutex::new(receiver));
            for index in 0..SERVICE_WORKER_THREADS {
                let worker_receiver = Arc::clone(&receiver);
                thread::Builder::new()
                    .name(format!("ql-telemetry-conn-{index}"))
                    .spawn_scoped(scope, move || {
                        loop {
                            let stream = {
                                let Ok(guard) = worker_receiver.lock() else {
                                    break;
                                };
                                match guard.recv() {
                                    Ok(stream) => stream,
                                    Err(_) => break,
                                }
                            };
                            self.process_connection(stream);
                        }
                    })?;
            }
            let mut served = 0_u64;
            loop {
                if stop.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                    break;
                }
                if limit.is_some_and(|max| served >= max) {
                    break;
                }
                match self.listener.accept() {
                    Ok((stream, _remote)) => {
                        if stop.is_some_and(|flag| flag.load(Ordering::Relaxed)) {
                            break;
                        }
                        if sender.send(stream).is_err() {
                            break;
                        }
                        served = served.saturating_add(1);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
                }
            }
            drop(sender);
            Ok(())
        })
    }

    /// Enforces the configured active-connection bound before handling.
    fn process_connection(&self, mut stream: TcpStream) {
        let previous = self
            .state
            .active_connections
            .fetch_add(1, Ordering::Relaxed);
        if previous >= MAX_SERVICE_CONNECTIONS {
            let _finished = self
                .state
                .active_connections
                .fetch_sub(1, Ordering::Relaxed);
            let _write_timeout = stream.set_write_timeout(Some(Duration::from_secs(5)));
            let _ignored = write_json(&mut stream, 503, &error_json("service busy"));
            return;
        }
        handle_stream(&self.state, &self.config, stream);
        let _finished = self
            .state
            .active_connections
            .fetch_sub(1, Ordering::Relaxed);
    }
}

impl ServiceState {
    fn route(
        &self,
        config: &CollectorServiceConfig,
        request: &HttpRequest,
        now_ms: u64,
    ) -> (u16, String) {
        match (request.method.as_str(), request.path.as_str()) {
            ("GET", "/healthz") => (200, self.health_json(config)),
            ("POST", "/v1/telemetry/submissions") => self.handle_submission(request, now_ms),
            ("GET", path) if path.starts_with("/v1/telemetry/public/") => {
                self.handle_public_dataset(path)
            }
            ("POST", "/v1/admin/enroll") => self.handle_enroll(config, request, now_ms),
            ("POST", "/v1/admin/enroll-unlinkable") => {
                self.handle_enroll_unlinkable(config, request, now_ms)
            }
            ("POST", "/v1/admin/revoke") => self.handle_revoke(config, request, now_ms),
            (
                "GET",
                "/v1/telemetry/submissions"
                | "/v1/admin/enroll"
                | "/v1/admin/enroll-unlinkable"
                | "/v1/admin/revoke",
            ) => (405, error_json("method not allowed")),
            _ => (404, error_json("unknown route")),
        }
    }

    fn health_json(&self, config: &CollectorServiceConfig) -> String {
        let accepted = self.accepted.load(Ordering::Relaxed);
        let rejected = self.rejected.load(Ordering::Relaxed);
        let requests = self.requests.load(Ordering::Relaxed);
        serde_json::json!({
            "status": "ok",
            "role": "telemetry-ingest",
            "version": env!("CARGO_PKG_VERSION"),
            "requests": requests,
            "accepted": accepted,
            "rejected": rejected,
            "admin_enabled": config.admin_token.is_some(),
        })
        .to_string()
    }

    fn handle_submission(&self, request: &HttpRequest, now_ms: u64) -> (u16, String) {
        let Ok(submission) = serde_json::from_slice::<TelemetrySubmission>(&request.body) else {
            return (400, error_json("invalid submission JSON"));
        };
        let credential_id = submission.credential_id;
        let key_result = {
            let Ok(collector) = self.collector.lock() else {
                return (500, error_json("collector lock poisoned"));
            };
            collector
                .credential_verifying_key(credential_id, now_ms)
                .map(|key| (key, collector.window_ms()))
        };
        let (verifying_key, window_ms) = match key_result {
            Ok(pair) => pair,
            Err(error) => {
                return (
                    collector_error_status(&error),
                    error_json(&error.to_string()),
                );
            }
        };
        let prepared =
            match crate::prepare_submission(submission, &verifying_key, window_ms, now_ms) {
                Ok(prepared) => prepared,
                Err(error) => {
                    return (
                        collector_error_status(&error),
                        error_json(&error.to_string()),
                    );
                }
            };
        let commit_result = {
            let Ok(mut collector) = self.collector.lock() else {
                return (500, error_json("collector lock poisoned"));
            };
            collector.commit_prepared(prepared, now_ms)
        };
        match commit_result {
            Ok(()) => {
                let accepted = self
                    .accepted
                    .fetch_add(1, Ordering::Relaxed)
                    .saturating_add(1);
                (
                    202,
                    serde_json::json!({"status": "accepted", "accepted": accepted}).to_string(),
                )
            }
            Err(error) => (
                collector_error_status(&error),
                error_json(&error.to_string()),
            ),
        }
    }

    fn handle_public_dataset(&self, path: &str) -> (u16, String) {
        let Some(raw) = path.strip_prefix("/v1/telemetry/public/") else {
            return (404, error_json("unknown route"));
        };
        let Ok(window_start_ms) = raw.parse::<u64>() else {
            return (
                400,
                error_json("window_start_ms must be an unsigned integer"),
            );
        };
        let dataset = {
            let Ok(collector) = self.collector.lock() else {
                return (500, error_json("collector lock poisoned"));
            };
            collector.public_dataset(window_start_ms)
        };
        serde_json::to_string(&dataset).map_or_else(
            |_| (500, error_json("cannot encode public dataset")),
            |body| (200, body),
        )
    }

    fn handle_enroll(
        &self,
        config: &CollectorServiceConfig,
        request: &HttpRequest,
        now_ms: u64,
    ) -> (u16, String) {
        if let Err(response) = authorize_admin(config, request) {
            return response;
        }
        let Ok(body) = serde_json::from_slice::<EnrollRequest>(&request.body) else {
            return (400, error_json("invalid enroll JSON"));
        };
        let Ok(public_key) = decode_hex(&body.public_key_hex) else {
            return (400, error_json("public_key_hex must be even-length hex"));
        };
        let authorization = admin_authorization(now_ms);
        let Ok(mut collector) = self.collector.lock() else {
            return (500, error_json("collector lock poisoned"));
        };
        match collector.enroll(&authorization, public_key, body.expires_at_ms, now_ms) {
            Ok(id) => (
                201,
                serde_json::json!({"credential_id": id.to_string()}).to_string(),
            ),
            Err(error) => (
                collector_error_status(&error),
                error_json(&error.to_string()),
            ),
        }
    }

    fn handle_enroll_unlinkable(
        &self,
        config: &CollectorServiceConfig,
        request: &HttpRequest,
        now_ms: u64,
    ) -> (u16, String) {
        if let Err(response) = authorize_admin(config, request) {
            return response;
        }
        let Ok(body) = serde_json::from_slice::<EnrollRequest>(&request.body) else {
            return (400, error_json("invalid enroll JSON"));
        };
        let Ok(public_key) = decode_hex(&body.public_key_hex) else {
            return (400, error_json("public_key_hex must be even-length hex"));
        };
        let authorization = admin_authorization(now_ms);
        let Ok(mut collector) = self.collector.lock() else {
            return (500, error_json("collector lock poisoned"));
        };
        match collector.enroll_unlinkable(&authorization, public_key, body.expires_at_ms, now_ms) {
            Ok(id) => (
                201,
                serde_json::json!({"credential_id": id.to_string()}).to_string(),
            ),
            Err(error) => (
                collector_error_status(&error),
                error_json(&error.to_string()),
            ),
        }
    }

    fn handle_revoke(
        &self,
        config: &CollectorServiceConfig,
        request: &HttpRequest,
        now_ms: u64,
    ) -> (u16, String) {
        if let Err(response) = authorize_admin(config, request) {
            return response;
        }
        let Ok(body) = serde_json::from_slice::<RevokeRequest>(&request.body) else {
            return (400, error_json("invalid revoke JSON"));
        };
        let Ok(id_bytes) = decode_hex(&body.credential_id) else {
            return (400, error_json("credential_id must be hex"));
        };
        let Ok(id_array): Result<[u8; 16], _> = id_bytes.try_into() else {
            return (400, error_json("credential_id must be 16 bytes"));
        };
        let authorization = admin_authorization(now_ms);
        let Ok(mut collector) = self.collector.lock() else {
            return (500, error_json("collector lock poisoned"));
        };
        match collector.revoke(&authorization, CredentialId::from_bytes(id_array), now_ms) {
            Ok(()) => (200, serde_json::json!({"status": "revoked"}).to_string()),
            Err(error) => (
                collector_error_status(&error),
                error_json(&error.to_string()),
            ),
        }
    }
}

fn handle_stream(state: &ServiceState, config: &CollectorServiceConfig, mut stream: TcpStream) {
    let _read_timeout = stream.set_read_timeout(Some(Duration::from_secs(5)));
    let _write_timeout = stream.set_write_timeout(Some(Duration::from_secs(5)));
    let _previous = state.requests.fetch_add(1, Ordering::Relaxed);
    let request = match read_request(&mut stream, config.max_body_bytes) {
        Ok(request) => request,
        Err((status, message)) => {
            mark_rejected(state, status);
            let _ignored = write_json(&mut stream, status, &error_json(&message));
            return;
        }
    };
    let now_ms = unix_ms();
    let (status, body) = state.route(config, &request, now_ms);
    if status >= 400 {
        mark_rejected(state, status);
    }
    let _ignored = write_json(&mut stream, status, &body);
}

fn mark_rejected(state: &ServiceState, status: u16) {
    if status >= 400 {
        let _previous = state.rejected.fetch_add(1, Ordering::Relaxed);
    }
}

fn authorize_admin(
    config: &CollectorServiceConfig,
    request: &HttpRequest,
) -> Result<(), (u16, String)> {
    let Some(expected) = config.admin_token else {
        return Err((403, error_json("admin endpoints are disabled")));
    };
    let Some(provided) = request.header(ADMIN_TOKEN_HEADER) else {
        return Err((401, error_json("missing admin token")));
    };
    let Ok(provided_bytes) = decode_hex(provided.trim()) else {
        return Err((401, error_json("invalid admin token")));
    };
    if provided_bytes.len() != ADMIN_TOKEN_BYTES || !constant_time_eq(&provided_bytes, &expected) {
        return Err((401, error_json("invalid admin token")));
    }
    Ok(())
}

#[derive(Deserialize)]
struct EnrollRequest {
    public_key_hex: String,
    expires_at_ms: u64,
}

#[derive(Deserialize)]
struct RevokeRequest {
    credential_id: String,
}

#[derive(Serialize)]
struct ErrorBody {
    error: String,
}

fn error_json(message: &str) -> String {
    serde_json::to_string(&ErrorBody {
        error: message.to_string(),
    })
    .unwrap_or_else(|_| String::from("{\"error\":\"internal error\"}"))
}

fn admin_authorization(now_ms: u64) -> CollectorAdminAuthorization {
    CollectorAdminAuthorization {
        scope: COLLECTOR_ADMIN_SCOPE.to_string(),
        step_up: true,
        expires_at_ms: now_ms.saturating_add(60_000),
    }
}

const fn collector_error_status(error: &CollectorError) -> u16 {
    match error {
        CollectorError::UnauthorizedAdmin => 403,
        CollectorError::InvalidCredential | CollectorError::InvalidSignature => 401,
        CollectorError::Replay | CollectorError::CredentialConflict => 409,
        CollectorError::InvalidObservation => 400,
        CollectorError::Internal => 500,
    }
}

fn unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| {
            let millis = duration.as_millis();
            u64::try_from(millis).unwrap_or(u64::MAX)
        })
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut difference = 0_u8;
    for (a, b) in left.iter().zip(right.iter()) {
        difference |= a ^ b;
    }
    difference == 0
}

fn decode_hex(text: &str) -> Result<Vec<u8>, CollectorError> {
    if !text.len().is_multiple_of(2) || !text.is_ascii() {
        return Err(CollectorError::InvalidObservation);
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    let mut index = 0;
    while index + 1 < bytes.len() {
        let high = hex_nibble(bytes[index])?;
        let low = hex_nibble(bytes[index + 1])?;
        out.push((high << 4) | low);
        index += 2;
    }
    Ok(out)
}

const fn hex_nibble(byte: u8) -> Result<u8, CollectorError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(CollectorError::InvalidObservation),
    }
}

struct HttpRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl HttpRequest {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

fn read_request(
    stream: &mut TcpStream,
    max_body_bytes: usize,
) -> Result<HttpRequest, (u16, String)> {
    let deadline = Instant::now()
        .checked_add(MAX_REQUEST_DURATION)
        .unwrap_or_else(Instant::now);
    read_request_with_deadline(stream, max_body_bytes, deadline)
}

fn read_request_with_deadline(
    stream: &mut TcpStream,
    max_body_bytes: usize,
    deadline: Instant,
) -> Result<HttpRequest, (u16, String)> {
    let mut raw = Vec::new();
    let mut buffer = [0_u8; READ_CHUNK_BYTES];
    let header_end = loop {
        let read = read_until_deadline(stream, &mut buffer, deadline)?;
        if read == 0 {
            return Err((400, String::from("truncated request")));
        }
        if let Some(chunk) = buffer.get(..read) {
            raw.extend_from_slice(chunk);
        }
        if raw.len() > MAX_SERVICE_HEADER_BYTES.saturating_add(max_body_bytes) {
            return Err((413, String::from("request exceeds service bounds")));
        }
        if let Some(position) = find_header_end(&raw) {
            break position;
        }
        if raw.len() > MAX_SERVICE_HEADER_BYTES {
            return Err((431, String::from("request headers too large")));
        }
    };
    if Instant::now() >= deadline {
        return Err((408, String::from("request timed out")));
    }
    let head = core::str::from_utf8(raw.get(..header_end).unwrap_or(&[]))
        .map_err(|_| (400, String::from("headers must be UTF-8")))?;
    let mut lines = head.split("\r\n");
    let request_line = lines
        .next()
        .ok_or_else(|| (400, String::from("missing request line")))?;
    let mut parts = request_line.split_whitespace();
    let method = parts
        .next()
        .ok_or_else(|| (400, String::from("missing method")))?
        .to_string();
    let target = parts
        .next()
        .ok_or_else(|| (400, String::from("missing target")))?;
    let path = target.split('?').next().unwrap_or(target).to_string();
    let _version = parts.next();
    let mut headers = Vec::new();
    let mut content_length = 0_usize;
    for line in lines {
        let Some((key, value)) = line.split_once(':') else {
            return Err((400, String::from("malformed header")));
        };
        let key = key.trim().to_ascii_lowercase();
        let value = value.trim().to_string();
        if key == "content-length" {
            content_length = value
                .parse::<usize>()
                .map_err(|_| (400, String::from("invalid content-length")))?;
        }
        if key == "transfer-encoding" {
            return Err((400, String::from("transfer-encoding is not supported")));
        }
        headers.push((key, value));
    }
    if content_length > max_body_bytes {
        return Err((413, String::from("request body exceeds service bounds")));
    }
    let body_start = header_end.saturating_add(4);
    let mut body = raw.get(body_start..).unwrap_or(&[]).to_vec();
    while body.len() < content_length {
        let read = read_until_deadline(stream, &mut buffer, deadline)?;
        if read == 0 {
            return Err((400, String::from("truncated request body")));
        }
        if let Some(chunk) = buffer.get(..read) {
            body.extend_from_slice(chunk);
        }
        if body.len() > content_length {
            break;
        }
    }
    body.truncate(content_length);
    Ok(HttpRequest {
        method,
        path,
        headers,
        body,
    })
}

fn read_until_deadline(
    stream: &mut TcpStream,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<usize, (u16, String)> {
    let remaining = deadline.saturating_duration_since(Instant::now());
    if remaining.is_zero() {
        return Err((408, String::from("request timed out")));
    }
    let timeout = remaining.min(Duration::from_secs(5));
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|_| (400, String::from("bad request")))?;
    stream.read(buffer).map_err(|error| match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => {
            (408, String::from("request timed out"))
        }
        _ => (400, String::from("bad request")),
    })
}

fn find_header_end(raw: &[u8]) -> Option<usize> {
    raw.windows(4).position(|window| window == b"\r\n\r\n")
}

fn write_json(stream: &mut TcpStream, status: u16, body: &str) -> std::io::Result<()> {
    let reason = match status {
        200 => "OK",
        201 => "Created",
        202 => "Accepted",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        409 => "Conflict",
        413 => "Payload Too Large",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Status",
    };
    let response = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(response.as_bytes())?;
    stream.flush()
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "server tests use fixed loopback requests and local fixtures"
    )]

    use super::*;

    #[test]
    fn decodes_admin_token_hex() {
        let hex = "00".repeat(ADMIN_TOKEN_BYTES);
        assert_eq!(
            decode_admin_token_hex(&hex).unwrap(),
            [0_u8; ADMIN_TOKEN_BYTES]
        );
        assert!(decode_admin_token_hex("abcd").is_err());
        assert!(decode_admin_token_hex("zz").is_err());
    }

    #[test]
    fn slow_dribbled_headers_hit_absolute_request_deadline() {
        use std::io::Write as _;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let (result_tx, result_rx) = mpsc::channel();
        let server = thread::spawn(move || {
            let (mut stream, _remote) = listener.accept().unwrap();
            let deadline = Instant::now()
                .checked_add(Duration::from_millis(150))
                .unwrap();
            let result = read_request_with_deadline(&mut stream, 1024, deadline);
            result_tx.send(result.map(|_| ())).unwrap();
        });
        let mut client = TcpStream::connect(address).unwrap();
        let started = Instant::now();
        client
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\n")
            .unwrap();
        while started.elapsed() < Duration::from_millis(600) {
            thread::sleep(Duration::from_millis(25));
            if client.write_all(b"X-Dribble: a\r\n").is_err() {
                break;
            }
        }
        let result = result_rx
            .recv_timeout(Duration::from_secs(2))
            .expect("server should finish after the absolute deadline");
        assert_eq!(result, Err((408, String::from("request timed out"))));
        assert!(started.elapsed() < Duration::from_secs(1));
        server.join().unwrap();
    }
}
