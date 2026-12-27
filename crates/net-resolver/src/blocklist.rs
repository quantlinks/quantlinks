// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic hosts/domain blocklist parsing and label-aware matching.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;

use crate::error::ResolverError;
use crate::zone::canonical_name;

/// Maximum accepted blocklist document bytes.
pub const MAX_BLOCKLIST_BYTES: usize = 16 * 1024 * 1024;
/// Maximum accepted entries in one blocklist or allowlist.
pub const MAX_BLOCKLIST_ENTRIES: usize = 1_000_000;
/// Maximum accepted line length in bytes.
pub const MAX_BLOCKLIST_LINE_BYTES: usize = 512;

/// Parsed blocklist with allowlist precedence and label-aware suffix matching.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Blocklist {
    /// Blocked canonical names; wildcard entries are prefixed with `.`.
    blocked: BTreeSet<String>,
    /// Allowlist canonical names with wildcard precedence markers.
    allowed: BTreeSet<String>,
    /// Accepted document bytes charged to this list.
    bytes: usize,
}

impl Blocklist {
    /// Creates an empty blocklist.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Parses a hosts/domain blocklist document.
    ///
    /// Accepts comments, blank lines, plain domain lines, and hosts-file lines
    /// with a leading address field. Wildcard prefixes (`*.`) use the same
    /// label-suffix semantics as plain entries.
    ///
    /// # Errors
    ///
    /// Returns configuration errors for oversized input, lines, or entries,
    /// and invalid DNS names.
    pub fn parse_blocked(text: &str) -> Result<Self, ResolverError> {
        let mut list = Self::new();
        list.add_document(text, false)?;
        Ok(list)
    }

    /// Parses an allowlist document. Allowlist entries override blocklists
    /// for exact names and their subdomains.
    ///
    /// # Errors
    ///
    /// Returns configuration errors for oversized input, lines, or entries,
    /// and invalid DNS names.
    pub fn parse_allowed(text: &str) -> Result<Self, ResolverError> {
        let mut list = Self::new();
        list.add_document(text, true)?;
        Ok(list)
    }

    /// Adds blocked lines to an existing list.
    ///
    /// # Errors
    ///
    /// Returns parse/limit errors.
    pub fn extend_blocked(&mut self, text: &str) -> Result<(), ResolverError> {
        self.add_document(text, false)
    }

    /// Adds allowlist lines to an existing list.
    ///
    /// # Errors
    ///
    /// Returns parse/limit errors.
    pub fn extend_allowed(&mut self, text: &str) -> Result<(), ResolverError> {
        self.add_document(text, true)
    }

    /// Parses and merges a blocklist or allowlist document.
    fn add_document(&mut self, text: &str, allow: bool) -> Result<(), ResolverError> {
        let next_bytes = self
            .bytes
            .checked_add(text.len())
            .ok_or(ResolverError::InvalidConfig(
                "blocklist byte count overflow",
            ))?;
        if next_bytes > MAX_BLOCKLIST_BYTES {
            return Err(ResolverError::InvalidConfig("blocklist size exceeds limit"));
        }
        let mut parsed: Vec<String> = Vec::new();
        for raw_line in text.lines() {
            if raw_line.len() > MAX_BLOCKLIST_LINE_BYTES {
                return Err(ResolverError::InvalidConfig("blocklist line exceeds limit"));
            }
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let mut fields = line.split_whitespace();
            let first = fields
                .next()
                .ok_or(ResolverError::InvalidConfig("blocklist line is empty"))?;
            let mut aliases: Vec<&str> = Vec::new();
            if first.parse::<core::net::IpAddr>().is_ok() {
                let domain = fields
                    .next()
                    .ok_or(ResolverError::InvalidConfig("hosts line missing domain"))?;
                aliases.push(domain);
                aliases.extend(fields);
            } else {
                if fields.next().is_some() {
                    return Err(ResolverError::InvalidConfig(
                        "plain blocklist line must contain one domain",
                    ));
                }
                aliases.push(first);
            }
            for alias in aliases {
                if let Some(candidate) = alias.strip_prefix("*.") {
                    let canonical = canonical_name(candidate)?;
                    parsed.push(alloc::format!(".{canonical}"));
                } else {
                    parsed.push(canonical_name(alias)?);
                }
            }
        }
        let total = self
            .blocked
            .len()
            .saturating_add(self.allowed.len())
            .saturating_add(parsed.len());
        if total > MAX_BLOCKLIST_ENTRIES {
            return Err(ResolverError::InvalidConfig(
                "blocklist entry count exceeds limit",
            ));
        }
        for entry in parsed {
            if allow {
                let _inserted = self.allowed.insert(entry);
            } else {
                let _inserted = self.blocked.insert(entry);
            }
        }
        self.bytes = next_bytes;
        Ok(())
    }

    /// Returns whether `name` is blocked, walking label suffixes and applying
    /// allowlist precedence. Invalid names return `false`.
    #[must_use]
    pub fn is_blocked(&self, name: &str) -> bool {
        let Ok(canonical) = canonical_name(name) else {
            return false;
        };
        if Self::matches_suffix(&self.allowed, &canonical) {
            return false;
        }
        Self::matches_suffix(&self.blocked, &canonical)
    }

    /// Matches exact names, parent label suffixes, and parent wildcard entries.
    fn matches_suffix(set: &BTreeSet<String>, canonical: &str) -> bool {
        let mut suffix = canonical;
        let mut is_parent = false;
        loop {
            if set.contains(suffix) {
                return true;
            }
            if is_parent && set.contains(&alloc::format!(".{suffix}")) {
                return true;
            }
            let Some((_label, rest)) = suffix.split_once('.') else {
                return false;
            };
            suffix = rest;
            is_parent = true;
        }
    }

    /// Returns the number of blocked entries.
    #[must_use]
    pub fn blocked_len(&self) -> usize {
        self.blocked.len()
    }

    /// Returns the number of allowlist entries.
    #[must_use]
    pub fn allowed_len(&self) -> usize {
        self.allowed.len()
    }

    /// Returns whether the list is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.blocked.is_empty() && self.allowed.is_empty()
    }

    /// Returns accepted document bytes charged to this list.
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::{Blocklist, MAX_BLOCKLIST_ENTRIES};

    #[test]
    fn parses_hosts_and_plain_lines_with_comments() {
        let list = Blocklist::parse_blocked(
            "# ads\n0.0.0.0 tracker.example\n127.0.0.1 ads.example extra.example # inline\nplain.example\n",
        )
        .expect("parse");
        assert_eq!(list.blocked_len(), 4);
        assert!(list.is_blocked("tracker.example"));
        assert!(list.is_blocked("sub.tracker.example"));
        assert!(list.is_blocked("ads.example"));
        assert!(list.is_blocked("extra.example"));
        assert!(list.is_blocked("plain.example"));
        assert!(list.is_blocked("A.PLAIN.EXAMPLE."));
        assert!(!list.is_blocked("example"));
        assert!(!list.is_blocked("notplain.example"));
        assert_eq!(list.allowed_len(), 0);
    }

    #[test]
    fn allowlist_overrides_exact_and_subdomains() {
        let mut list = Blocklist::parse_blocked("example\n").expect("blocked");
        let allowed = Blocklist::parse_allowed("ok.example\n").expect("allowed");
        list.extend_allowed("ok.example\n").expect("extend");
        assert!(list.is_blocked("bad.example"));
        assert!(!list.is_blocked("ok.example"));
        assert!(!list.is_blocked("deep.ok.example"));
        assert_eq!(allowed.allowed_len(), 1);
    }

    #[test]
    fn wildcard_prefix_uses_label_suffix() {
        let list = Blocklist::parse_blocked("*.tracker.example\n").expect("parse");
        assert!(list.is_blocked("a.tracker.example"));
        assert!(!list.is_blocked("tracker.example"));
        assert!(!list.is_blocked("nottracker.example"));
    }

    #[test]
    fn rejects_invalid_names_and_oversized_lines() {
        assert!(Blocklist::parse_blocked("0.0.0.0\n").is_err());
        assert!(Blocklist::parse_blocked("bad name\n").is_err());
        assert!(Blocklist::parse_blocked("bad_underscore..example\n").is_err());
        let long = alloc::format!("{}\n", "a".repeat(600));
        assert!(Blocklist::parse_blocked(&long).is_err());
        assert!(
            Blocklist::parse_blocked(&"a.example\n".repeat(MAX_BLOCKLIST_ENTRIES + 1)).is_err()
        );
    }

    #[test]
    fn invalid_query_names_are_not_blocked() {
        let list = Blocklist::parse_blocked("example\n").expect("parse");
        assert!(!list.is_blocked("not a domain"));
        assert!(!list.is_blocked(""));
        assert!(!list.is_blocked("example..bad"));
    }
}
