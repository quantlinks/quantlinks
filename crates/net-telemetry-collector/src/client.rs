// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bounded HTTP/1.1 client for the authenticated telemetry ingest service.
//!
//! The client supports unlinkable credential enrollment with an owner admin
//! token, credential revocation, signed public submission, and public-dataset
//! reads. Request and response bodies are strictly bounded and connections are
//! short-lived.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::disallowed_methods,
    reason = "bounded HTTP client uses short-lived blocking sockets and fixed response limits"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write as _;
use core::net::SocketAddr;
use core::time::Duration;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::net::ToSocketAddrs;
use std::time::Instant;

use net_crypto::SignatureKeyPair;

use crate::{
    CollectorError, CredentialId, PublicDataset, TelemetrySubmission,
    server::{ADMIN_TOKEN_BYTES, ADMIN_TOKEN_HEADER, MAX_SERVICE_HEADER_BYTES},
};

/// Maximum accepted response body bytes from the collector.
pub const MAX_CLIENT_RESPONSE_BYTES: usize = 512 * 1024;
/// Default connect/read/write timeout.
pub const DEFAULT_CLIENT_TIMEOUT: Duration = Duration::from_secs(5);

/// Endpoint reference for one telemetry ingest service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectorEndpoint {
    /// Host name or IP address.
    pub host: String,
    /// TCP port.
    pub port: u16,
    /// Optional path prefix (for example `/telemetry`).
    pub base_path: String,
}

impl CollectorEndpoint {
    /// Parses an `http://host:port[/prefix]` endpoint URL.
    ///
    /// # Errors
    ///
    /// Returns an invalid-observation error for malformed or non-HTTP URLs.
    pub fn parse(url: &str) -> Result<Self, CollectorError> {
        let rest = url
            .strip_prefix("http://")
            .ok_or(CollectorError::InvalidObservation)?;
        let (authority, path) = rest
            .split_once('/')
            .map_or((rest, ""), |(authority, path)| (authority, path));
        let has_forbidden_url_char = |value: &str| {
            value
                .chars()
                .any(|ch| ch.is_whitespace() || ch.is_control())
        };
        if authority.is_empty() || has_forbidden_url_char(authority) || has_forbidden_url_char(path)
        {
            return Err(CollectorError::InvalidObservation);
        }
        let (host, port_text) = if let Some(stripped) = authority.strip_prefix('[') {
            let (host, remainder) = stripped
                .split_once(']')
                .ok_or(CollectorError::InvalidObservation)?;
            let port = remainder
                .strip_prefix(':')
                .ok_or(CollectorError::InvalidObservation)?;
            (host, port)
        } else if let Some((host, port)) = authority.rsplit_once(':') {
            if host.contains(':') {
                (authority, "80")
            } else {
                (host, port)
            }
        } else {
            (authority, "80")
        };
        let port = port_text
            .parse::<u16>()
            .map_err(|_| CollectorError::InvalidObservation)?;
        if host.is_empty() {
            return Err(CollectorError::InvalidObservation);
        }
        let base_path = if path.is_empty() {
            String::new()
        } else {
            format!("/{}", path.trim_matches('/'))
        };
        Ok(Self {
            host: host.to_string(),
            port,
            base_path,
        })
    }

    fn address(&self) -> Result<SocketAddr, CollectorError> {
        (self.host.as_str(), self.port)
            .to_socket_addrs()
            .map_err(|_| CollectorError::Internal)?
            .next()
            .ok_or(CollectorError::Internal)
    }
}

/// Result of a successful unlinkable enrollment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnrollmentReceipt {
    /// Rotating unlinkable credential identifier.
    pub credential_id: CredentialId,
    /// Expiry supplied to the collector.
    pub expires_at_ms: u64,
}

/// Bounded synchronous client for one telemetry ingest endpoint.
#[derive(Debug, Clone)]
pub struct CollectorHttpClient {
    endpoint: CollectorEndpoint,
    timeout: Duration,
}

impl CollectorHttpClient {
    /// Creates a client for `endpoint`.
    #[must_use]
    pub const fn new(endpoint: CollectorEndpoint) -> Self {
        Self {
            endpoint,
            timeout: DEFAULT_CLIENT_TIMEOUT,
        }
    }

    /// Parses an endpoint URL and creates a client.
    ///
    /// # Errors
    ///
    /// Returns an invalid-observation error for malformed URLs.
    pub fn from_url(url: &str) -> Result<Self, CollectorError> {
        Ok(Self::new(CollectorEndpoint::parse(url)?))
    }

    /// Overrides the socket timeout.
    #[must_use]
    pub const fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Returns the configured endpoint.
    #[must_use]
    pub const fn endpoint(&self) -> &CollectorEndpoint {
        &self.endpoint
    }

    /// Enrolls a rotating ephemeral credential using an owner admin token.
    ///
    /// # Errors
    ///
    /// Returns collector service or parsing errors.
    pub fn enroll_unlinkable(
        &self,
        admin_token: &[u8; ADMIN_TOKEN_BYTES],
        public_key: &[u8],
        expires_at_ms: u64,
    ) -> Result<EnrollmentReceipt, CollectorError> {
        let body = serde_json::json!({
            "public_key_hex": encode_hex(public_key),
            "expires_at_ms": expires_at_ms,
        })
        .to_string();
        let (status, response) = self.request_json(
            "POST",
            "/v1/admin/enroll-unlinkable",
            Some(encode_hex(admin_token)),
            body.as_bytes(),
        )?;
        if status != 201 {
            return Err(map_status(status));
        }
        let parsed: serde_json::Value =
            serde_json::from_slice(&response).map_err(|_| CollectorError::Internal)?;
        let credential_hex = parsed
            .get("credential_id")
            .and_then(serde_json::Value::as_str)
            .ok_or(CollectorError::Internal)?;
        let credential_id = parse_credential_id(credential_hex)?;
        Ok(EnrollmentReceipt {
            credential_id,
            expires_at_ms,
        })
    }

    /// Revokes a credential using the owner admin token.
    ///
    /// # Errors
    ///
    /// Returns collector service or parsing errors.
    pub fn revoke(
        &self,
        admin_token: &[u8; ADMIN_TOKEN_BYTES],
        credential_id: CredentialId,
    ) -> Result<(), CollectorError> {
        let body = serde_json::json!({
            "credential_id": credential_id.to_string(),
        })
        .to_string();
        let (status, _response) = self.request_json(
            "POST",
            "/v1/admin/revoke",
            Some(encode_hex(admin_token)),
            body.as_bytes(),
        )?;
        if status == 200 {
            Ok(())
        } else {
            Err(map_status(status))
        }
    }

    /// Signs and submits public-safe observations under a credential.
    ///
    /// # Errors
    ///
    /// Returns signing, service, or parsing errors.
    pub fn submit_observations(
        &self,
        credential_id: CredentialId,
        identity: &SignatureKeyPair,
        sequence: u64,
        submitted_at_ms: u64,
        observations: Vec<net_telemetry::PublicObservation>,
    ) -> Result<(), CollectorError> {
        let submission = TelemetrySubmission::sign_with_credential(
            credential_id,
            identity,
            sequence,
            submitted_at_ms,
            observations,
        )?;
        self.submit(&submission)
    }

    /// Submits an already-signed public telemetry batch.
    ///
    /// # Errors
    ///
    /// Returns service or parsing errors.
    pub fn submit(&self, submission: &TelemetrySubmission) -> Result<(), CollectorError> {
        let body = serde_json::to_vec(submission).map_err(|_| CollectorError::Internal)?;
        let (status, _response) =
            self.request_json("POST", "/v1/telemetry/submissions", None, &body)?;
        match status {
            200 | 202 => Ok(()),
            other => Err(map_status(other)),
        }
    }

    /// Reads the threshold-suppressed public dataset for one window.
    ///
    /// # Errors
    ///
    /// Returns service or parsing errors.
    pub fn public_dataset(&self, window_start_ms: u64) -> Result<PublicDataset, CollectorError> {
        let path = format!("/v1/telemetry/public/{window_start_ms}");
        let (status, response) = self.request_json("GET", &path, None, &[])?;
        if status != 200 {
            return Err(map_status(status));
        }
        serde_json::from_slice(&response).map_err(|_| CollectorError::Internal)
    }

    fn request_json(
        &self,
        method: &str,
        path: &str,
        admin_token_hex: Option<String>,
        body: &[u8],
    ) -> Result<(u16, Vec<u8>), CollectorError> {
        let deadline = Instant::now() + self.timeout;
        let address = self.endpoint.address()?;
        let connect_budget = deadline.saturating_duration_since(Instant::now());
        if connect_budget.is_zero() {
            return Err(CollectorError::Internal);
        }
        let mut stream = TcpStream::connect_timeout(&address, connect_budget)
            .map_err(|_| CollectorError::Internal)?;
        let _read_timeout = stream.set_read_timeout(Some(self.timeout));
        let _write_timeout = stream.set_write_timeout(Some(self.timeout));
        let mut head = format!(
            "{method} {}{} HTTP/1.1\r\nHost: {}:{}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            self.endpoint.base_path,
            path,
            self.endpoint.host,
            self.endpoint.port,
            body.len()
        );
        if let Some(token) = admin_token_hex {
            let _written = write!(head, "{ADMIN_TOKEN_HEADER}: {token}\r\n");
        }
        head.push_str("\r\n");
        stream
            .write_all(head.as_bytes())
            .map_err(|_| CollectorError::Internal)?;
        if !body.is_empty() {
            stream
                .write_all(body)
                .map_err(|_| CollectorError::Internal)?;
        }
        let mut response = Vec::new();
        let mut buffer = [0_u8; 4096];
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(CollectorError::Internal);
            }
            let _remaining_read_timeout = stream.set_read_timeout(Some(remaining));
            match stream.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if response.len().saturating_add(read)
                        > MAX_SERVICE_HEADER_BYTES.saturating_add(MAX_CLIENT_RESPONSE_BYTES)
                    {
                        return Err(CollectorError::InvalidObservation);
                    }
                    if let Some(chunk) = buffer.get(..read) {
                        response.extend_from_slice(chunk);
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::ConnectionReset => break,
                Err(_) => return Err(CollectorError::Internal),
            }
        }
        let split = response
            .windows(4)
            .position(|window| window == b"\r\n\r\n")
            .ok_or(CollectorError::Internal)?;
        let head_text =
            core::str::from_utf8(response.get(..split).ok_or(CollectorError::Internal)?)
                .map_err(|_| CollectorError::Internal)?;
        let status = head_text
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse::<u16>().ok())
            .ok_or(CollectorError::Internal)?;
        let body = response
            .get(split.saturating_add(4)..)
            .ok_or(CollectorError::Internal)?
            .to_vec();
        Ok((status, body))
    }
}

const fn map_status(status: u16) -> CollectorError {
    match status {
        401 => CollectorError::InvalidSignature,
        403 => CollectorError::UnauthorizedAdmin,
        409 => CollectorError::Replay,
        400 => CollectorError::InvalidObservation,
        _ => CollectorError::Internal,
    }
}

fn parse_credential_id(text: &str) -> Result<CredentialId, CollectorError> {
    let bytes = decode_hex(text)?;
    let array: [u8; 16] = bytes
        .try_into()
        .map_err(|_| CollectorError::InvalidObservation)?;
    Ok(CredentialId::from_bytes(array))
}

fn encode_hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _written = write!(out, "{byte:02x}");
    }
    out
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

#[cfg(test)]
mod endpoint_tests {
    use super::*;

    #[test]
    fn endpoint_parser_rejects_control_and_whitespace_in_authority_and_path() {
        for bad in [
            "http://127.0.0.1:4319/ok\r\nX-Admin-Token: 00",
            "http://127.0.0.1:4319/ok\tX-Admin-Token: 00",
            "http://127.0.0.1:4319/has space",
            "http://127.0.0.1:4319/\u{0000}",
            "http://127.0.0.1:4319\t/ok",
            "http://127.0.0.1:4319 /ok",
        ] {
            assert!(
                CollectorEndpoint::parse(bad).is_err(),
                "endpoint must reject control/whitespace: {bad:?}"
            );
        }
        let parsed = CollectorEndpoint::parse("http://127.0.0.1:4319/telemetry/events").unwrap();
        assert_eq!(parsed.host, "127.0.0.1");
        assert_eq!(parsed.port, 4319);
        assert_eq!(parsed.base_path, "/telemetry/events");
    }
}

#[cfg(test)]
mod timeout_tests {
    use super::*;
    use std::net::TcpListener;
    use std::time::Instant;

    #[test]
    fn request_deadline_bounds_slow_drip_peer() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 512];
            let _read = stream.read(&mut request);
            stream
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\n")
                .unwrap();
            for _ in 0..20 {
                if stream.write_all(b"a").is_err() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(30));
            }
        });
        let client = CollectorHttpClient::new(CollectorEndpoint {
            host: String::from("127.0.0.1"),
            port: address.port(),
            base_path: String::new(),
        })
        .with_timeout(Duration::from_millis(80));
        let started = Instant::now();
        let result = client.public_dataset(0);
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(1));
        drop(server.join());
    }
}
