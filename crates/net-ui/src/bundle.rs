//! Embedded single frontend bundle and strict security headers.

use alloc::string::String;
use alloc::vec::Vec;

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

/// Strict Content Security Policy for loopback web mode: no remote code, no
/// inline script/style, network limited to same-origin local resources/API.
pub const WEB_CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; \
    img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; \
    base-uri 'none'; frame-ancestors 'none'; form-action 'self'";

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

/// Returns standard response headers for every static asset.
#[must_use]
pub fn security_headers() -> Vec<(String, String)> {
    alloc::vec![
        (
            String::from("Content-Security-Policy"),
            String::from(WEB_CSP)
        ),
        (
            String::from("X-Content-Type-Options"),
            String::from("nosniff")
        ),
        (String::from("Referrer-Policy"), String::from("no-referrer")),
        (
            String::from("Cross-Origin-Opener-Policy"),
            String::from("same-origin")
        ),
        (
            String::from("Cross-Origin-Resource-Policy"),
            String::from("same-origin")
        ),
        (String::from("Cache-Control"), String::from("no-store")),
    ]
}
