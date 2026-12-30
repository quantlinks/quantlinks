// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Embedded single frontend bundle and strict security headers.

use alloc::string::String;
use alloc::vec::Vec;
use std::collections::HashMap;
use std::sync::OnceLock;

static ASSET_INDEX: OnceLock<HashMap<&'static str, EmbeddedAsset>> = OnceLock::new();

/// One embedded static asset from `web/dist`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EmbeddedAsset {
    /// Normalized relative path using `/` separators.
    pub path: &'static str,
    /// File bytes.
    pub bytes: &'static [u8],
    /// MIME content type.
    pub content_type: &'static str,
}

include!(concat!(env!("OUT_DIR"), "/assets.rs"));

/// Strict Content Security Policy for loopback web mode.
///
/// No remote code or inline script/style is allowed; frames may load only the
/// daemon's loopback site preview listeners.
pub const WEB_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
    img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; \
    frame-src http://*.preview.localhost:*; \
    base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

/// The only source allowed in `frame-src`: per-preview loopback listeners.
pub const PREVIEW_FRAME_SOURCE: &str = "http://*.preview.localhost:*";

/// Checks that a policy confines framing to the preview source and names no
/// other explicit HTTP origin. `ipc` lists sources allowed in `connect-src`.
#[must_use]
pub fn csp_origins_confined(policy: &str, ipc: &[&str]) -> bool {
    let mut frames = 0_usize;
    for directive in policy.split(';') {
        let mut parts = directive.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        let sources: Vec<&str> = parts.collect();
        if name.eq_ignore_ascii_case("child-src") {
            return false;
        }
        if name.eq_ignore_ascii_case("frame-src") {
            frames += 1;
            if sources != [PREVIEW_FRAME_SOURCE] {
                return false;
            }
            continue;
        }
        for source in sources {
            if name == "connect-src" && ipc.contains(&source) {
                continue;
            }
            let lower = source.to_ascii_lowercase();
            if lower.contains("://") || lower.contains('*') || lower.starts_with("http") {
                return false;
            }
        }
    }
    frames == 1
}

/// Returns every embedded asset.
#[must_use]
pub const fn assets() -> &'static [EmbeddedAsset] {
    EMBEDDED_ASSETS
}

/// Looks up an asset by request path, mapping `/` to `index.html`.
#[must_use]
pub fn find_asset(request_path: &str) -> Option<EmbeddedAsset> {
    let clean = request_path
        .split('?')
        .next()
        .unwrap_or(request_path)
        .trim_start_matches('/');
    let normalized = if clean.is_empty() {
        "index.html"
    } else {
        clean
    };
    if normalized
        .split('/')
        .any(|segment| segment == ".." || segment == "\\")
    {
        return None;
    }
    if let Some(asset) = ASSET_INDEX
        .get_or_init(|| {
            EMBEDDED_ASSETS
                .iter()
                .map(|asset| (asset.path, *asset))
                .collect()
        })
        .get(normalized)
    {
        return Some(*asset);
    }
    EMBEDDED_ASSETS
        .iter()
        .find(|asset| asset.path == normalized)
        .copied()
}

/// Returns the index HTML bytes.
#[must_use]
pub fn index_html() -> &'static [u8] {
    find_asset("index.html").map_or(&[], |asset| asset.bytes)
}

/// Returns the bundled `JavaScript` bytes.
#[must_use]
pub fn app_js() -> &'static [u8] {
    find_asset("app.js").map_or(&[], |asset| asset.bytes)
}

/// Returns the bundled CSS bytes.
#[must_use]
pub fn app_css() -> &'static [u8] {
    find_asset("app.css").map_or(&[], |asset| asset.bytes)
}

const STATIC_SECURITY_HEADERS: &[(&str, &str)] = &[
    ("Content-Security-Policy", WEB_CSP),
    ("X-Content-Type-Options", "nosniff"),
    ("Referrer-Policy", "no-referrer"),
    ("Cross-Origin-Opener-Policy", "same-origin"),
    ("Cross-Origin-Resource-Policy", "same-origin"),
    ("Cache-Control", "no-store"),
];

/// Returns the static security header table without allocating.
#[must_use]
pub const fn security_headers_static() -> &'static [(&'static str, &'static str)] {
    STATIC_SECURITY_HEADERS
}

/// Returns standard response headers for every static asset.
#[must_use]
pub fn security_headers() -> Vec<(String, String)> {
    STATIC_SECURITY_HEADERS
        .iter()
        .map(|(name, value)| (String::from(*name), String::from(*value)))
        .collect()
}
