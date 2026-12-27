// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bounded HTTP artifact/manifest fetcher for the reference update workflow.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    reason = "reference HTTP client parses bounded headers and enforces explicit response byte limits"
)]

use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::time::Duration;
use std::io::{Read, Write};
use std::net::TcpStream;

use crate::error::UpdateError;

/// Maximum accepted HTTP header bytes from a release endpoint.
pub const MAX_REMOTE_HEADER_BYTES: usize = 16_384;

/// Fetches a bounded HTTP URL body from a local/operator update endpoint.
///
/// # Errors
///
/// Returns [`UpdateError::Remote`] for invalid URLs, transport failures,
/// non-200 responses, or bodies exceeding `max_bytes`.
pub fn fetch_http_url(url: &str, max_bytes: usize) -> Result<Vec<u8>, UpdateError> {
    if max_bytes == 0 {
        return Err(UpdateError::Remote(String::from(
            "remote fetch byte limit must be non-zero",
        )));
    }
    let rest = url.strip_prefix("http://").ok_or_else(|| {
        UpdateError::Remote(String::from(
            "remote update fetch currently requires an http:// endpoint",
        ))
    })?;
    let (authority, path) = rest
        .split_once('/')
        .map_or((rest, ""), |(host, path)| (host, path));
    if authority.is_empty() || authority.chars().any(char::is_whitespace) {
        return Err(UpdateError::Remote(String::from(
            "invalid remote update host",
        )));
    }
    let host = http_connect_host(authority)?;
    let request_path = if path.is_empty() {
        String::from("/")
    } else {
        format!("/{path}")
    };
    let mut stream = TcpStream::connect(&host)
        .map_err(|error| UpdateError::Remote(format!("connect {host} failed: {error}")))?;
    let timeout = Duration::from_secs(5);
    stream
        .set_read_timeout(Some(timeout))
        .map_err(|error| UpdateError::Remote(error.to_string()))?;
    stream
        .set_write_timeout(Some(timeout))
        .map_err(|error| UpdateError::Remote(error.to_string()))?;
    let request = format!(
        "GET {request_path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: */*\r\n\r\n"
    );
    stream
        .write_all(request.as_bytes())
        .map_err(|error| UpdateError::Remote(error.to_string()))?;
    stream
        .flush()
        .map_err(|error| UpdateError::Remote(error.to_string()))?;
    let mut response = Vec::new();
    let max_total = MAX_REMOTE_HEADER_BYTES.saturating_add(max_bytes);
    let mut buffer = [0_u8; 8192];
    loop {
        let read = stream
            .read(&mut buffer)
            .map_err(|error| UpdateError::Remote(error.to_string()))?;
        if read == 0 {
            break;
        }
        let chunk = buffer
            .get(..read)
            .ok_or_else(|| UpdateError::Remote(String::from("invalid read buffer")))?;
        response.extend_from_slice(chunk);
        if response.len() > max_total {
            return Err(UpdateError::Remote(format!(
                "remote response exceeds {max_bytes} byte limit"
            )));
        }
    }
    let header_end = response
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .ok_or_else(|| UpdateError::Remote(String::from("malformed HTTP response")))?;
    if header_end > MAX_REMOTE_HEADER_BYTES {
        return Err(UpdateError::Remote(String::from(
            "HTTP headers exceed limit",
        )));
    }
    let headers = core::str::from_utf8(
        response
            .get(..header_end)
            .ok_or_else(|| UpdateError::Remote(String::from("missing headers")))?,
    )
    .map_err(|_| UpdateError::Remote(String::from("HTTP headers are not UTF-8")))?;
    let status_line = headers
        .lines()
        .next()
        .ok_or_else(|| UpdateError::Remote(String::from("missing status line")))?;
    if http_status_code(status_line) != Some(200) {
        return Err(UpdateError::Remote(format!(
            "remote update endpoint returned {status_line}"
        )));
    }
    let body = response
        .get(header_end.saturating_add(4)..)
        .ok_or_else(|| UpdateError::Remote(String::from("missing response body")))?
        .to_vec();
    if body.len() > max_bytes {
        return Err(UpdateError::Remote(format!(
            "remote body exceeds {max_bytes} byte limit"
        )));
    }
    Ok(body)
}

/// Builds a `host:port` connect target, adding port 80 for bare hosts and `[ipv6]`.
fn http_connect_host(authority: &str) -> Result<String, UpdateError> {
    if let Some(rest) = authority.strip_prefix('[') {
        let (inside, after) = rest
            .split_once(']')
            .ok_or_else(|| UpdateError::Remote(String::from("invalid remote update host")))?;
        if inside.is_empty() {
            return Err(UpdateError::Remote(String::from(
                "invalid remote update host",
            )));
        }
        if after.is_empty() {
            return Ok(format!("[{inside}]:80"));
        }
        let port = after
            .strip_prefix(':')
            .ok_or_else(|| UpdateError::Remote(String::from("invalid remote update host")))?;
        if port.is_empty() || !port.bytes().all(|byte| byte.is_ascii_digit()) {
            return Err(UpdateError::Remote(String::from(
                "invalid remote update host",
            )));
        }
        return Ok(format!("[{inside}]:{port}"));
    }
    if let Some((host, port)) = authority.rsplit_once(':') {
        if host.is_empty()
            || port.is_empty()
            || host.contains(':')
            || !port.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(UpdateError::Remote(String::from(
                "invalid remote update host",
            )));
        }
        return Ok(authority.to_string());
    }
    Ok(format!("{authority}:80"))
}

/// Parses the numeric HTTP status code from a status line.
fn http_status_code(status_line: &str) -> Option<u16> {
    let mut parts = status_line.split_whitespace();
    let version = parts.next()?;
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return None;
    }
    let code = parts.next()?;
    if code.len() != 3 || !code.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    code.parse().ok()
}

/// Fetches a signed manifest and artifact from a reference update server.
///
/// # Errors
///
/// Returns [`UpdateError::Remote`] on fetch failures or size violations.
pub fn fetch_release_files(
    base_url: &str,
    manifest_path: &str,
    artifact_path: &str,
    max_manifest_bytes: usize,
    max_artifact_bytes: usize,
) -> Result<(Vec<u8>, Vec<u8>), UpdateError> {
    let base = base_url.trim_end_matches('/');
    let manifest_url = format!("{base}/{}", manifest_path.trim_start_matches('/'));
    let artifact_url = format!("{base}/{}", artifact_path.trim_start_matches('/'));
    let manifest = fetch_http_url(&manifest_url, max_manifest_bytes)?;
    let artifact = fetch_http_url(&artifact_url, max_artifact_bytes)?;
    Ok((manifest, artifact))
}

#[cfg(test)]
mod tests {
    use super::{http_connect_host, http_status_code};

    #[test]
    fn parses_ipv6_default_port_and_strict_status() {
        assert_eq!(http_connect_host("[::1]").unwrap(), "[::1]:80");
        assert_eq!(http_connect_host("[::1]:8080").unwrap(), "[::1]:8080");
        assert_eq!(http_connect_host("127.0.0.1").unwrap(), "127.0.0.1:80");
        assert_eq!(http_status_code("HTTP/1.1 200 OK"), Some(200));
        assert_eq!(http_status_code("HTTP/1.1 2000 OK"), None);
        assert_ne!(http_status_code("HTTP/1.1 404 Not Found"), Some(200));
        assert_eq!(http_status_code("not-http 200"), None);
    }
}
