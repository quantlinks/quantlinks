// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal reference signed-update artifact server over loopback/local HTTP.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    reason = "static update server parses bounded HTTP requests and serves repository files without a web framework dependency"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use core::net::SocketAddr;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::fs::{self, File};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::thread;

/// Maximum accepted HTTP request header bytes.
pub const MAX_UPDATE_SERVER_HEADER_BYTES: usize = 16_384;
/// Maximum number of concurrent connection worker threads.
const MAX_WORKER_THREADS: usize = 8;
/// Maximum queued accepted connections awaiting a worker.
const MAX_PENDING_CONNECTIONS: usize = 64;
/// Fixed-size streaming buffer size for file bodies.
const STREAM_BUFFER_BYTES: usize = 64 * 1024;

/// Per-request result surfaced by the reference update server.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UpdateServerStats {
    /// Requests served.
    pub requests: u64,
    /// Responses with 2xx status.
    pub successful: u64,
    /// Responses with 4xx/5xx status.
    pub rejected: u64,
    /// Bytes sent in response bodies.
    pub bytes_served: u64,
}

/// Atomic counters shared by concurrent connection handlers.
struct ServerCounters {
    /// Requests served.
    requests: AtomicU64,
    /// Responses with 2xx status.
    successful: AtomicU64,
    /// Responses with 4xx/5xx status.
    rejected: AtomicU64,
    /// Bytes sent in response bodies.
    bytes_served: AtomicU64,
}

impl ServerCounters {
    /// Creates zeroed counters.
    const fn new() -> Self {
        Self {
            requests: AtomicU64::new(0),
            successful: AtomicU64::new(0),
            rejected: AtomicU64::new(0),
            bytes_served: AtomicU64::new(0),
        }
    }

    /// Returns a consistent-enough snapshot for diagnostics.
    fn snapshot(&self) -> UpdateServerStats {
        UpdateServerStats {
            requests: self.requests.load(Ordering::Relaxed),
            successful: self.successful.load(Ordering::Relaxed),
            rejected: self.rejected.load(Ordering::Relaxed),
            bytes_served: self.bytes_served.load(Ordering::Relaxed),
        }
    }

    /// Adds one request/result sample using saturating updates.
    fn record(&self, status: u16, bytes: usize) {
        let _updated = self
            .requests
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                Some(current.saturating_add(1))
            });
        let bytes = u64::try_from(bytes).unwrap_or(u64::MAX);
        let _updated =
            self.bytes_served
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
                    Some(current.saturating_add(bytes))
                });
        let counter = if (200..300).contains(&status) {
            &self.successful
        } else {
            &self.rejected
        };
        let _updated = counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |current| {
            Some(current.saturating_add(1))
        });
    }
}

/// Minimal HTTP/1.1 static update server bound to an operator-selected address.
#[derive(Clone)]
pub struct UpdateServer {
    /// Bound listener shared by serving threads.
    listener: Arc<TcpListener>,
    /// Artifact directory root.
    root: PathBuf,
    /// Canonicalized artifact root used for traversal containment checks.
    canonical_root: PathBuf,
    /// Counters for diagnostics/tests.
    stats: Arc<ServerCounters>,
}

impl fmt::Debug for UpdateServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UpdateServer")
            .field("root", &self.root)
            .field("local_addr", &self.local_addr().ok())
            .finish_non_exhaustive()
    }
}

impl UpdateServer {
    /// Binds a static artifact server rooted at an existing directory.
    ///
    /// # Errors
    ///
    /// Returns I/O errors for invalid roots or bind failures.
    pub fn bind(root: &Path, addr: SocketAddr) -> Result<Self, std::io::Error> {
        if !root.is_dir() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("update server root {} is not a directory", root.display()),
            ));
        }
        let canonical_root = fs::canonicalize(root)?;
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener: Arc::new(listener),
            root: root.to_path_buf(),
            canonical_root,
            stats: Arc::new(ServerCounters::new()),
        })
    }

    /// Returns the bound socket address.
    ///
    /// # Errors
    ///
    /// Returns OS errors when the listener address cannot be read.
    pub fn local_addr(&self) -> Result<SocketAddr, std::io::Error> {
        self.listener.local_addr()
    }

    /// Returns the artifact root.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns current server counters.
    #[must_use]
    pub fn stats(&self) -> UpdateServerStats {
        self.stats.snapshot()
    }

    /// Accepts and serves exactly one request.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_once(&self) -> Result<(), std::io::Error> {
        let (stream, _remote) = self.listener.accept()?;
        self.handle_stream(stream);
        Ok(())
    }

    /// Accepts and serves `count` requests, then returns.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors.
    pub fn serve_n(&self, count: u64) -> Result<(), std::io::Error> {
        if count == 0 {
            return Ok(());
        }
        self.serve_pool(Some(count))
    }

    /// Serves requests forever until the listener fails.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors on listener failure.
    pub fn serve_forever(&self) -> Result<(), std::io::Error> {
        self.serve_pool(None)
    }

    /// Runs a bounded pool of worker threads over accepted connections.
    fn serve_pool(&self, limit: Option<u64>) -> Result<(), std::io::Error> {
        thread::scope(|scope| {
            let (sender, receiver) =
                std::sync::mpsc::sync_channel::<TcpStream>(MAX_PENDING_CONNECTIONS);
            let receiver = Arc::new(Mutex::new(receiver));
            for index in 0..MAX_WORKER_THREADS {
                let worker_receiver = Arc::clone(&receiver);
                thread::Builder::new()
                    .name(format!("ql-update-conn-{index}"))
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
                            self.handle_stream(stream);
                        }
                    })?;
            }
            let mut accepted = 0_u64;
            loop {
                if limit.is_some_and(|max| accepted >= max) {
                    break;
                }
                match self.listener.accept() {
                    Ok((stream, _remote)) => {
                        if sender.send(stream).is_err() {
                            break;
                        }
                        accepted = accepted.saturating_add(1);
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(error) => return Err(error),
                }
            }
            drop(sender);
            Ok(())
        })
    }

    /// Handles one accepted TCP stream.
    fn handle_stream(&self, mut stream: TcpStream) {
        let _ignored = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ignored = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let request = match read_http_request(&mut stream) {
            Ok(request) => request,
            Err(status) => {
                let body = b"bad request\n";
                let _ignored = write_response(&mut stream, status, "text/plain", body);
                self.record(status, body.len());
                return;
            }
        };
        match self.resolve_request(&request) {
            ResolvedResponse::Bytes {
                status,
                content_type,
                body,
            } => {
                let body_len = body.len();
                if let Err(error) = write_response(&mut stream, status, content_type, &body) {
                    if error.kind() != std::io::ErrorKind::Interrupted {
                        self.record(499, body_len);
                    }
                    return;
                }
                self.record(status, body_len);
            }
            ResolvedResponse::File {
                status,
                content_type,
                mut file,
                len,
                include_body,
            } => {
                let body_len = if include_body {
                    usize::try_from(len).unwrap_or(usize::MAX)
                } else {
                    0
                };
                if let Err(error) = write_file_response(
                    &mut stream,
                    status,
                    content_type,
                    len,
                    &mut file,
                    include_body,
                ) {
                    if error.kind() != std::io::ErrorKind::Interrupted {
                        self.record(499, body_len);
                    }
                    return;
                }
                self.record(status, body_len);
            }
        }
    }

    /// Maps one request to buffered bytes or a streamed file response.
    fn resolve_request(&self, request: &HttpRequest) -> ResolvedResponse {
        if request.method != "GET" && request.method != "HEAD" {
            return ResolvedResponse::bytes(405, "text/plain", b"method not allowed\n");
        }
        if request.target.len() > 2_048 {
            return ResolvedResponse::bytes(414, "text/plain", b"request target too long\n");
        }
        let target = request
            .target
            .split('?')
            .next()
            .unwrap_or(request.target.as_str());
        if !target.starts_with('/') || target.contains('\\') || target.contains('\0') {
            return ResolvedResponse::bytes(400, "text/plain", b"invalid target\n");
        }
        if target == "/healthz" {
            let body = serde_json::to_vec(&serde_json::json!({
                "status": "ok",
                "role": "update-server",
                "version": env!("CARGO_PKG_VERSION"),
            }))
            .unwrap_or_else(|_| b"{\"status\":\"ok\",\"role\":\"update-server\"}".to_vec());
            return ResolvedResponse::bytes(200, "application/json; charset=utf-8", &body);
        }
        if target == "/metrics" {
            let stats = self.stats();
            let body = serde_json::to_vec(&serde_json::json!({
                "role": "update-server",
                "version": env!("CARGO_PKG_VERSION"),
                "root": self.root.display().to_string(),
                "stats": {
                    "requests": stats.requests,
                    "successful": stats.successful,
                    "rejected": stats.rejected,
                    "bytes_served": stats.bytes_served,
                },
                "metrics": net_obs::collect_host_metrics("quantlinks-update-server"),
            }))
            .unwrap_or_else(|_| b"{}".to_vec());
            return ResolvedResponse::bytes(200, "application/json; charset=utf-8", &body);
        }
        let relative = target.trim_start_matches('/');
        if relative.is_empty()
            || relative
                .split('/')
                .any(|segment| segment == ".." || segment == ".")
        {
            return ResolvedResponse::bytes(404, "text/plain", b"not found\n");
        }
        let candidate = self.root.join(relative);
        let Ok(canonical_file) = fs::canonicalize(&candidate) else {
            return ResolvedResponse::bytes(404, "text/plain", b"not found\n");
        };
        if !canonical_file.starts_with(&self.canonical_root) {
            return ResolvedResponse::bytes(403, "text/plain", b"forbidden\n");
        }
        let metadata = match fs::metadata(&canonical_file) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => return ResolvedResponse::bytes(404, "text/plain", b"not found\n"),
        };
        if metadata.len() > 128 * 1024 * 1024 {
            return ResolvedResponse::bytes(413, "text/plain", b"artifact too large\n");
        }
        let Ok(file) = File::open(&canonical_file) else {
            return ResolvedResponse::bytes(500, "text/plain", b"read failure\n");
        };
        ResolvedResponse::File {
            status: 200,
            content_type: content_type_for(&canonical_file),
            file,
            len: metadata.len(),
            include_body: request.method == "GET",
        }
    }

    /// Updates server counters using lock-free atomics.
    fn record(&self, status: u16, bytes: usize) {
        self.stats.record(status, bytes);
    }
}

/// Resolved static response ready to write to a connection.
enum ResolvedResponse {
    /// In-memory response body.
    Bytes {
        status: u16,
        content_type: &'static str,
        body: Vec<u8>,
    },
    /// File response streamed with a fixed buffer.
    File {
        status: u16,
        content_type: &'static str,
        file: File,
        len: u64,
        include_body: bool,
    },
}

impl ResolvedResponse {
    /// Builds an in-memory response.
    fn bytes(status: u16, content_type: &'static str, body: &[u8]) -> Self {
        Self::Bytes {
            status,
            content_type,
            body: body.to_vec(),
        }
    }
}

struct HttpRequest {
    method: String,
    target: String,
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, u16> {
    let mut bytes = Vec::with_capacity(1024);
    let mut buffer = [0_u8; 1024];
    let mut scan_from = 0_usize;
    let end = loop {
        let read = stream.read(&mut buffer).map_err(|_| 400_u16)?;
        if read == 0 {
            return Err(400);
        }
        let chunk = buffer.get(..read).ok_or(400_u16)?;
        bytes.extend_from_slice(chunk);
        if bytes.len() > MAX_UPDATE_SERVER_HEADER_BYTES {
            return Err(431);
        }
        if let Some(position) = find_header_end_from(&bytes, scan_from) {
            break position;
        }
        scan_from = bytes.len().saturating_sub(3);
    };
    let headers = core::str::from_utf8(bytes.get(..end).ok_or(400_u16)?).map_err(|_| 400_u16)?;
    let first = headers.lines().next().ok_or(400_u16)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().ok_or(400_u16)?.to_string();
    let target = parts.next().ok_or(400_u16)?.to_string();
    Ok(HttpRequest { method, target })
}

fn find_header_end_from(bytes: &[u8], start: usize) -> Option<usize> {
    let slice = bytes.get(start..)?;
    slice
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .map(|position| start.saturating_add(position))
}

fn reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        400 => "Bad Request",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Payload Too Large",
        414 => "URI Too Long",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        _ => "Error",
    }
}

fn write_file_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    content_length: u64,
    file: &mut File,
    include_body: bool,
) -> Result<(), std::io::Error> {
    let reason = reason_phrase(status);
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {content_length}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
    );
    stream.write_all(head.as_bytes())?;
    if include_body {
        let mut buffer = vec![0_u8; STREAM_BUFFER_BYTES];
        loop {
            let read = match file.read(&mut buffer) {
                Ok(read) => read,
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(error) => return Err(error),
            };
            if read == 0 {
                break;
            }
            let chunk = buffer.get(..read).unwrap_or(&[]);
            stream.write_all(chunk)?;
        }
    }
    stream.flush()
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), std::io::Error> {
    let reason = reason_phrase(status);
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes())?;
    stream.write_all(body)?;
    stream.flush()
}

fn content_type_for(path: &Path) -> &'static str {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("json") => "application/json; charset=utf-8",
        Some("txt" | "md") => "text/plain; charset=utf-8",
        Some("tar" | "gz") => "application/gzip",
        Some("zip") => "application/zip",
        Some("deb") => "application/vnd.debian.binary-package",
        Some("rpm") => "application/x-rpm",
        _ => "application/octet-stream",
    }
}
