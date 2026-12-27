// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `p2p://` site identifiers and URLs. No DNS names are accepted.

use alloc::string::String;
use core::cmp::Ordering;
use core::fmt;
use core::str::FromStr;

use net_auth::DidKey;

use crate::error::WebError;
use crate::hex;

/// SHA-384 digest length for content-addressed site identifiers.
pub const SITE_HASH_LEN: usize = 48;

/// Site identifier: a `did:key` principal or a SHA-384 content hash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum SiteId {
    /// A post-quantum `did:key` site principal.
    Did(DidKey),
    /// A SHA-384 content hash of a signed manifest bundle.
    Hash([u8; SITE_HASH_LEN]),
}

impl SiteId {
    /// Parses a site identifier strictly.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidUrl`] for DNS-like names or malformed IDs.
    pub fn parse(text: &str) -> Result<Self, WebError> {
        if text.starts_with("did:key:") {
            let did = DidKey::parse(text).map_err(|_| WebError::InvalidUrl("invalid did:key"))?;
            return Ok(Self::Did(did));
        }
        if text.len() == SITE_HASH_LEN.saturating_mul(2) {
            let bytes = hex::decode(text).map_err(|_| WebError::InvalidUrl("invalid site hash"))?;
            let hash: [u8; SITE_HASH_LEN] = bytes
                .try_into()
                .map_err(|_| WebError::InvalidUrl("invalid site hash length"))?;
            return Ok(Self::Hash(hash));
        }
        Err(WebError::InvalidUrl(
            "site must be did:key or a 96-char SHA-384 hex hash; DNS names are not allowed",
        ))
    }

    /// Returns the canonical identifier text.
    #[must_use]
    pub fn identifier(&self) -> String {
        match self {
            Self::Did(did) => did.to_did_string(),
            Self::Hash(hash) => hex::encode(hash),
        }
    }

    /// Returns the SHA-384 content hash for hash-addressed sites.
    #[must_use]
    pub const fn content_hash(&self) -> Option<[u8; SITE_HASH_LEN]> {
        match self {
            Self::Hash(hash) => Some(*hash),
            Self::Did(_) => None,
        }
    }
}

impl fmt::Display for SiteId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.identifier())
    }
}

impl FromStr for SiteId {
    type Err = WebError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl PartialOrd for SiteId {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for SiteId {
    fn cmp(&self, other: &Self) -> Ordering {
        match (self, other) {
            (Self::Did(left), Self::Did(right)) => left.to_did_string().cmp(&right.to_did_string()),
            (Self::Did(_), Self::Hash(_)) => Ordering::Less,
            (Self::Hash(_), Self::Did(_)) => Ordering::Greater,
            (Self::Hash(left), Self::Hash(right)) => left.cmp(right),
        }
    }
}

/// Parsed `p2p://` site URL.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct P2pUrl {
    /// Site identifier (never a DNS name or local alias).
    site: SiteId,
    /// Absolute asset path beginning with `/`.
    path: String,
}

impl P2pUrl {
    /// Creates a URL from a site ID and validated asset path.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidUrl`] for malformed paths.
    pub fn new(site: SiteId, path: &str) -> Result<Self, WebError> {
        let normalized = if path.is_empty() { "/" } else { path };
        validate_site_path(normalized)?;
        Ok(Self {
            site,
            path: String::from(normalized),
        })
    }

    /// Parses a `p2p://<site>/<path>` URL without any DNS lookup.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidUrl`] for unsupported schemes, aliases,
    /// query/fragment components, or malformed identifiers/paths.
    pub fn parse(text: &str) -> Result<Self, WebError> {
        let rest = text
            .strip_prefix("p2p://")
            .ok_or(WebError::InvalidUrl("scheme must be p2p://"))?;
        if rest.contains('?') || rest.contains('#') || rest.contains('\\') {
            return Err(WebError::InvalidUrl(
                "query, fragment, and backslash are not allowed",
            ));
        }
        let (authority, path) = match rest.split_once('/') {
            Some((authority, tail)) => (authority, alloc::format!("/{tail}")),
            None => (rest, String::from("/")),
        };
        if authority.is_empty() {
            return Err(WebError::InvalidUrl("missing site identifier"));
        }
        let site = SiteId::parse(authority)?;
        Self::new(site, &path)
    }

    /// Returns the site identifier.
    #[must_use]
    pub const fn site(&self) -> &SiteId {
        &self.site
    }

    /// Returns the validated asset path.
    #[must_use]
    pub fn path(&self) -> &str {
        &self.path
    }
}

impl fmt::Display for P2pUrl {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "p2p://{}{}", self.site.identifier(), self.path)
    }
}

impl FromStr for P2pUrl {
    type Err = WebError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

/// Validates a site asset path.
///
/// # Errors
///
/// Returns [`WebError::InvalidUrl`] for empty, relative, traversal, or
/// control-character paths.
pub(crate) fn validate_site_path(path: &str) -> Result<(), WebError> {
    if !path.starts_with('/') {
        return Err(WebError::InvalidUrl("path must begin with /"));
    }
    if path.len() > 1_024 {
        return Err(WebError::InvalidUrl("path exceeds length limit"));
    }
    if path
        .chars()
        .any(|ch| ch.is_control() || ch == '\\' || ch == '?')
    {
        return Err(WebError::InvalidUrl("path contains forbidden character"));
    }
    for segment in path.split('/') {
        if segment == ".." || segment == "." {
            return Err(WebError::InvalidUrl("path traversal is not allowed"));
        }
    }
    Ok(())
}
