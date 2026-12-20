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
use core::time::Duration;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// Maximum accepted HTTP request header bytes.
pub const MAX_UPDATE_SERVER_HEADER_BYTES: usize = 16_384;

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

/// Minimal HTTP/1.1 static update server bound to an operator-selected address.
#[derive(Clone)]
pub struct UpdateServer {
    /// Bound listener shared by serving threads.
    listener: Arc<TcpListener>,
    /// Artifact directory root.
    root: PathBuf,
    /// Counters for diagnostics/tests.
    stats: Arc<Mutex<UpdateServerStats>>,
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
        let listener = TcpListener::bind(addr)?;
        Ok(Self {
            listener: Arc::new(listener),
            root: root.to_path_buf(),
            stats: Arc::new(Mutex::new(UpdateServerStats::default())),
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
        self.stats
            .lock()
            .map_or_else(|_| UpdateServerStats::default(), |stats| *stats)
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
        for _ in 0..count {
            self.serve_once()?;
        }
        Ok(())
    }

    /// Serves requests forever until the listener fails.
    ///
    /// # Errors
    ///
    /// Returns accept or connection I/O errors on listener failure.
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

    /// Handles one accepted TCP stream.
    fn handle_stream(&self, mut stream: TcpStream) {
        let _ignored = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let _ignored = stream.set_write_timeout(Some(Duration::from_secs(5)));
        let request = match read_http_request(&mut stream) {
            Ok(request) => request,
            Err(status) => {
                let _ignored = write_response(&mut stream, status, "text/plain", b"bad request\n");
                self.record(status, 12);
                return;
            }
        };
        let (status, content_type, body) = self.resolve_request(&request);
        if let Err(error) = write_response(&mut stream, status, content_type, &body) {
            if error.kind() != std::io::ErrorKind::Interrupted {
                self.record(499, body.len());
            }
            return;
        }
        self.record(status, body.len());
    }

    /// Maps one request to status, content type, and body.
    fn resolve_request(&self, request: &HttpRequest) -> (u16, &'static str, Vec<u8>) {
        if request.method != "GET" && request.method != "HEAD" {
            return (405, "text/plain", b"method not allowed\n".to_vec());
        }
        if request.target.len() > 2_048 {
            return (414, "text/plain", b"request target too long\n".to_vec());
        }
        let target = request
            .target
            .split('?')
            .next()
            .unwrap_or(request.target.as_str());
        if !target.starts_with('/') || target.contains('\\') || target.contains('\0') {
            return (400, "text/plain", b"invalid target\n".to_vec());
        }
        if target == "/healthz" {
            let body = serde_json::to_vec(&serde_json::json!({
                "status": "ok",
                "role": "update-server",
                "version": env!("CARGO_PKG_VERSION"),
            }))
            .unwrap_or_else(|_| b"{\"status\":\"ok\",\"role\":\"update-server\"}".to_vec());
            return (200, "application/json; charset=utf-8", body);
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
            return (200, "application/json; charset=utf-8", body);
        }
        let relative = target.trim_start_matches('/');
        if relative.is_empty()
            || relative
                .split('/')
                .any(|segment| segment == ".." || segment == ".")
        {
            return (404, "text/plain", b"not found\n".to_vec());
        }
        let candidate = self.root.join(relative);
        let Ok(canonical_root) = fs::canonicalize(&self.root) else {
            return (500, "text/plain", b"server root unavailable\n".to_vec());
        };
        let Ok(canonical_file) = fs::canonicalize(&candidate) else {
            return (404, "text/plain", b"not found\n".to_vec());
        };
        if !canonical_file.starts_with(&canonical_root) {
            return (403, "text/plain", b"forbidden\n".to_vec());
        }
        let metadata = match fs::metadata(&canonical_file) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => return (404, "text/plain", b"not found\n".to_vec()),
        };
        if metadata.len() > 128 * 1024 * 1024 {
            return (413, "text/plain", b"artifact too large\n".to_vec());
        }
        match fs::read(&canonical_file) {
            Ok(bytes) => {
                let content_type = content_type_for(&canonical_file);
                let body = if request.method == "HEAD" {
                    Vec::new()
                } else {
                    bytes
                };
                (200, content_type, body)
            }
            Err(_) => (500, "text/plain", b"read failure\n".to_vec()),
        }
    }

    /// Updates server counters and ignores poisoned locks.
    fn record(&self, status: u16, bytes: usize) {
        if let Ok(mut stats) = self.stats.lock() {
            stats.requests = stats.requests.saturating_add(1);
            stats.bytes_served = stats
                .bytes_served
                .saturating_add(u64::try_from(bytes).unwrap_or(0));
            if (200..300).contains(&status) {
                stats.successful = stats.successful.saturating_add(1);
            } else {
                stats.rejected = stats.rejected.saturating_add(1);
            }
        }
    }
}

struct HttpRequest {
    method: String,
    target: String,
}

fn read_http_request(stream: &mut TcpStream) -> Result<HttpRequest, u16> {
    let mut bytes = Vec::new();
    let mut buffer = [0_u8; 1024];
    loop {
        let read = stream.read(&mut buffer).map_err(|_| 400_u16)?;
        if read == 0 {
            return Err(400);
        }
        let chunk = buffer.get(..read).ok_or(400_u16)?;
        bytes.extend_from_slice(chunk);
        if bytes.len() > MAX_UPDATE_SERVER_HEADER_BYTES {
            return Err(431);
        }
        if find_header_end(&bytes).is_some() {
            break;
        }
    }
    let end = find_header_end(&bytes).ok_or(400_u16)?;
    let headers = core::str::from_utf8(bytes.get(..end).ok_or(400_u16)?).map_err(|_| 400_u16)?;
    let first = headers.lines().next().ok_or(400_u16)?;
    let mut parts = first.split_whitespace();
    let method = parts.next().ok_or(400_u16)?.to_string();
    let target = parts.next().ok_or(400_u16)?.to_string();
    Ok(HttpRequest { method, target })
}

fn find_header_end(bytes: &[u8]) -> Option<usize> {
    bytes.windows(4).position(|window| window == b"\r\n\r\n")
}

fn write_response(
    stream: &mut TcpStream,
    status: u16,
    content_type: &str,
    body: &[u8],
) -> Result<(), std::io::Error> {
    let reason = match status {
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
    };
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
