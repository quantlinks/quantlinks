// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Redaction pipeline with a tested denylist for key material, session tokens,
//! plaintext payloads, and peer addresses.

use alloc::borrow::Cow;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use core::net::{Ipv4Addr, Ipv6Addr};

use serde::{Deserialize, Serialize};

/// Sensitive data classes redacted by default.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RedactionClass {
    /// Private keys, seeds, passphrases, DEKs/KEKs, wrapped key handles.
    KeyMaterial,
    /// Launch tokens, bearer credentials, cookies, auth headers.
    SessionToken,
    /// Plaintext message payloads or raw bodies.
    PlaintextPayload,
    /// Peer addresses, IPs, MACs, DIDs, remote endpoints.
    PeerAddress,
}

impl RedactionClass {
    /// Returns the stable lowercase class name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::KeyMaterial => "key_material",
            Self::SessionToken => "session_token",
            Self::PlaintextPayload => "plaintext_payload",
            Self::PeerAddress => "peer_address",
        }
    }

    /// Returns the redaction marker that replaces this class.
    #[must_use]
    pub const fn marker(self) -> &'static str {
        match self {
            Self::KeyMaterial => "[REDACTED:key_material]",
            Self::SessionToken => "[REDACTED:session_token]",
            Self::PlaintextPayload => "[REDACTED:plaintext_payload]",
            Self::PeerAddress => "[REDACTED:peer_address]",
        }
    }
}

/// Structured log severity level.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogLevel {
    /// Trace.
    Trace,
    /// Debug.
    Debug,
    /// Info.
    Info,
    /// Warning.
    Warn,
    /// Error.
    Error,
}

/// Structured log record before or after redaction.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogRecord {
    /// Injected timestamp in milliseconds.
    pub timestamp_ms: u64,
    /// Severity level.
    pub level: LogLevel,
    /// Component/target name.
    pub target: String,
    /// Human-readable message.
    pub message: String,
    /// Structured key/value fields.
    pub fields: BTreeMap<String, String>,
}

impl LogRecord {
    /// Creates a structured log record.
    #[must_use]
    pub fn new(
        timestamp_ms: u64,
        level: LogLevel,
        target: &str,
        message: &str,
        fields: BTreeMap<String, String>,
    ) -> Self {
        Self {
            timestamp_ms,
            level,
            target: String::from(target),
            message: String::from(message),
            fields,
        }
    }
}

/// Redaction counts by sensitive class.
#[non_exhaustive]
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RedactionSummary {
    /// Structured fields replaced by denylist match.
    pub fields_redacted: u64,
    /// Occurrences redacted per sensitive class.
    pub occurrences: BTreeMap<RedactionClass, u64>,
}

impl RedactionSummary {
    /// Creates an empty summary.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records one redaction occurrence.
    pub fn count(&mut self, class: RedactionClass) {
        let entry = self.occurrences.entry(class).or_insert(0);
        *entry = entry.saturating_add(1);
    }

    /// Merges another summary into this one.
    pub fn merge(&mut self, other: &Self) {
        self.fields_redacted = self.fields_redacted.saturating_add(other.fields_redacted);
        for (class, count) in &other.occurrences {
            let entry = self.occurrences.entry(*class).or_insert(0);
            *entry = entry.saturating_add(*count);
        }
    }

    /// Returns total textual/structure redactions across classes.
    #[must_use]
    pub fn total_occurrences(&self) -> u64 {
        self.occurrences
            .values()
            .copied()
            .fold(0_u64, u64::saturating_add)
    }
}

/// Default redaction pipeline.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Redactor;

impl Redactor {
    /// Creates a redactor with the default deny-all-sensitive-class policy.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Redacts one named structured field.
    #[must_use]
    pub fn redact_field(&self, name: &str, value: &str) -> (String, RedactionSummary) {
        let mut summary = RedactionSummary::new();
        if let Some(class) = classify_field(name) {
            summary.fields_redacted = 1;
            summary.count(class);
            return (String::from(class.marker()), summary);
        }
        let sanitized = Self::redact_text_into(value, &mut summary);
        (sanitized, summary)
    }

    /// Redacts a structured log record and returns the counts.
    #[must_use]
    pub fn redact_log(&self, record: &LogRecord) -> (LogRecord, RedactionSummary) {
        let mut summary = RedactionSummary::new();
        let target = Self::redact_text_into(&record.target, &mut summary);
        let message = Self::redact_text_into(&record.message, &mut summary);
        let mut fields = BTreeMap::new();
        for (name, value) in &record.fields {
            if let Some(class) = classify_field(name) {
                summary.fields_redacted = summary.fields_redacted.saturating_add(1);
                summary.count(class);
                let _previous = fields.insert(name.clone(), String::from(class.marker()));
            } else {
                let sanitized = Self::redact_text_into(value, &mut summary);
                let _previous = fields.insert(name.clone(), sanitized);
            }
        }
        (
            LogRecord {
                timestamp_ms: record.timestamp_ms,
                level: record.level,
                target,
                message,
                fields,
            },
            summary,
        )
    }

    /// Redacts free-form text.
    #[must_use]
    pub fn redact_text(&self, text: &str) -> String {
        let mut summary = RedactionSummary::new();
        Self::redact_text_into(text, &mut summary)
    }

    /// Redacts free-form text and returns counts.
    #[must_use]
    pub fn redact_text_with_summary(&self, text: &str) -> (String, RedactionSummary) {
        let mut summary = RedactionSummary::new();
        let sanitized = Self::redact_text_into(text, &mut summary);
        (sanitized, summary)
    }

    /// Internal text redaction with summary accounting.
    fn redact_text_into(text: &str, summary: &mut RedactionSummary) -> String {
        let without_pem = redact_pem_blocks(text, summary);
        let without_json_pairs = redact_quoted_json_keys(without_pem.as_ref(), summary);
        let mut output = String::new();
        let mut redact_bearer = false;
        for segment in without_json_pairs.split_inclusive(char::is_whitespace) {
            let split_at = segment.find(char::is_whitespace).unwrap_or(segment.len());
            let token = segment.get(..split_at).unwrap_or(segment);
            let trailing = segment.get(split_at..).unwrap_or("");
            let sanitized = if redact_bearer && !token.is_empty() {
                redact_bearer = false;
                summary.count(RedactionClass::SessionToken);
                String::from(RedactionClass::SessionToken.marker())
            } else {
                redact_token(token, summary, &mut redact_bearer)
            };
            output.push_str(&sanitized);
            output.push_str(trailing);
        }
        output
    }
}

/// Convenience free function for default text redaction.
#[must_use]
pub fn redact_text(text: &str) -> String {
    Redactor::new().redact_text(text)
}

/// Returns whether text still contains a recognizable sensitive value.
#[must_use]
pub fn contains_unredacted_sensitive(text: &str) -> bool {
    let mut summary = RedactionSummary::new();
    let without_pem = redact_pem_blocks(text, &mut summary);
    let _without_json_pairs = redact_quoted_json_keys(without_pem.as_ref(), &mut summary);
    if summary.total_occurrences() > 0 {
        return true;
    }
    let mut redact_bearer = false;
    for segment in text.split_inclusive(char::is_whitespace) {
        let split_at = segment.find(char::is_whitespace).unwrap_or(segment.len());
        let token = segment.get(..split_at).unwrap_or(segment);
        if detect_token(token, &mut redact_bearer) {
            return true;
        }
    }
    false
}

/// Classifies a structured field name against the denylist.
fn classify_field(name: &str) -> Option<RedactionClass> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("token")
        || lower.contains("bearer")
        || lower.contains("authorization")
        || lower.contains("cookie")
    {
        return Some(RedactionClass::SessionToken);
    }
    if lower.contains("private")
        || lower.contains("secret")
        || lower.contains("seed")
        || lower.contains("passphrase")
        || lower.contains("password")
        || lower.contains("key")
        || lower.contains("dek")
        || lower.contains("kek")
    {
        return Some(RedactionClass::KeyMaterial);
    }
    if lower.contains("payload")
        || lower.contains("plaintext")
        || lower.contains("body")
        || lower.contains("raw_message")
        || lower == "message"
        || lower == "content"
    {
        return Some(RedactionClass::PlaintextPayload);
    }
    if lower.contains("peer")
        || lower.contains("address")
        || lower.contains("addr")
        || lower.contains("remote")
        || lower.contains("host")
        || lower.contains("endpoint")
        || lower.contains("socket")
        || lower.contains("did")
        || lower.contains("mac")
        || lower == "ip"
    {
        return Some(RedactionClass::PeerAddress);
    }
    None
}

/// Redacts PEM private-key blocks, borrowing unchanged text without copying.
fn redact_pem_blocks<'a>(text: &'a str, summary: &mut RedactionSummary) -> Cow<'a, str> {
    if !text.contains("-----BEGIN ") {
        return Cow::Borrowed(text);
    }
    let mut output = String::new();
    let mut cursor = 0_usize;
    while let Some(relative_start) = text.get(cursor..).and_then(|rest| rest.find("-----BEGIN ")) {
        let start = cursor.saturating_add(relative_start);
        let header_tail_start = start.saturating_add("-----BEGIN ".len());
        let Some(header_rel) = text
            .get(header_tail_start..)
            .and_then(|rest| rest.find("PRIVATE KEY-----"))
        else {
            break;
        };
        let header_end = header_tail_start
            .saturating_add(header_rel)
            .saturating_add("PRIVATE KEY-----".len());
        let Some(end_rel) = text
            .get(header_end..)
            .and_then(|rest| rest.find("-----END "))
        else {
            if let Some(prefix) = text.get(cursor..start) {
                output.push_str(prefix);
            }
            output.push_str(RedactionClass::KeyMaterial.marker());
            summary.count(RedactionClass::KeyMaterial);
            return Cow::Owned(output);
        };
        let end_start = header_end.saturating_add(end_rel);
        let footer_tail_start = end_start.saturating_add("-----END ".len());
        let end_end = text
            .get(footer_tail_start..)
            .and_then(|rest| rest.find("-----"))
            .map_or(text.len(), |relative| {
                footer_tail_start
                    .saturating_add(relative)
                    .saturating_add("-----".len())
            });
        if let Some(prefix) = text.get(cursor..start) {
            output.push_str(prefix);
        }
        output.push_str(RedactionClass::KeyMaterial.marker());
        summary.count(RedactionClass::KeyMaterial);
        cursor = end_end;
    }
    if let Some(tail) = text.get(cursor..) {
        output.push_str(tail);
    }
    Cow::Owned(output)
}

/// Redacts values of quoted JSON-like keys with sensitive names.
///
/// Unchanged documents are returned borrowed; the owned copy is only allocated
/// once a redaction replacement is actually applied.
fn redact_quoted_json_keys<'a>(text: &'a str, summary: &mut RedactionSummary) -> Cow<'a, str> {
    if !text.contains('"') {
        return Cow::Borrowed(text);
    }
    let mut out: Option<String> = None;
    let mut emitted = 0_usize;
    let mut cursor = 0_usize;
    let bytes = text.as_bytes();
    while let Some(relative) = text.get(cursor..).and_then(|rest| rest.find('"')) {
        let key_start = cursor.saturating_add(relative);
        let key_inner_start = key_start.saturating_add(1);
        let Some(key_end_rel) = text.get(key_inner_start..).and_then(|rest| rest.find('"')) else {
            break;
        };
        let key_end = key_inner_start.saturating_add(key_end_rel);
        let Some(key) = text.get(key_inner_start..key_end) else {
            break;
        };
        let after_key_start = key_end.saturating_add(1);
        let Some(after_key) = text.get(after_key_start..) else {
            break;
        };
        let whitespace = after_key.len().saturating_sub(after_key.trim_start().len());
        let Some(after_ws) = after_key.get(whitespace..) else {
            break;
        };
        if !after_ws.starts_with(':') {
            cursor = after_key_start;
            continue;
        }
        let value_probe = after_key_start.saturating_add(whitespace).saturating_add(1);
        let Some(after_colon) = text.get(value_probe..) else {
            break;
        };
        let value_ws = after_colon
            .len()
            .saturating_sub(after_colon.trim_start().len());
        let value_start = value_probe.saturating_add(value_ws);
        if let Some(class) = classify_field(key) {
            let value_text = text.get(value_start..).unwrap_or("");
            let unquoted = value_text.strip_prefix('"').unwrap_or(value_text);
            if unquoted.starts_with("[REDACTED:") {
                cursor = after_key_start;
                continue;
            }
            let (end, quoted) = quoted_json_value_end(bytes, value_start, value_text);
            if end > value_start {
                push_redaction(
                    &mut out,
                    text,
                    &mut emitted,
                    value_start,
                    end,
                    class,
                    quoted,
                );
                summary.count(class);
                cursor = end;
                continue;
            }
        }
        cursor = after_key_start;
    }
    out.map_or(Cow::Borrowed(text), |mut owned| {
        if let Some(tail) = text.get(emitted..) {
            owned.push_str(tail);
        }
        Cow::Owned(owned)
    })
}

/// Finds the end byte offset of a quoted or bare JSON-like value.
fn quoted_json_value_end(bytes: &[u8], value_start: usize, value_text: &str) -> (usize, bool) {
    if value_text.starts_with('"') {
        let mut index = value_start.saturating_add(1);
        let mut escaped = false;
        while index < bytes.len() {
            let Some(current) = bytes.get(index) else {
                break;
            };
            if escaped {
                escaped = false;
                index = index.saturating_add(1);
                continue;
            }
            if *current == b'\\' {
                escaped = true;
                index = index.saturating_add(1);
                continue;
            }
            if *current == b'"' {
                break;
            }
            index = index.saturating_add(1);
        }
        return (index.saturating_add(1).min(bytes.len()), true);
    }
    let mut index = value_start;
    while let Some(current) = bytes.get(index) {
        if matches!(*current, b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
            break;
        }
        index = index.saturating_add(1);
    }
    (index, false)
}

/// Appends unchanged text plus one replacement marker to a lazy owned buffer.
fn push_redaction(
    out: &mut Option<String>,
    text: &str,
    emitted: &mut usize,
    value_start: usize,
    end: usize,
    class: RedactionClass,
    quoted: bool,
) {
    let owned = out.get_or_insert_with(String::new);
    if let Some(unchanged) = text.get(*emitted..value_start) {
        owned.push_str(unchanged);
    }
    if quoted {
        owned.push('"');
    }
    owned.push_str(class.marker());
    if quoted {
        owned.push('"');
    }
    *emitted = end;
}

/// Redacts one whitespace-delimited token, preserving key prefixes.
fn redact_token(token: &str, summary: &mut RedactionSummary, next_bearer: &mut bool) -> String {
    if token.eq_ignore_ascii_case("bearer") {
        *next_bearer = true;
        return token.to_string();
    }
    if let Some((left, right)) = token.split_once('=')
        && let Some(class) = classify_field(left.trim_matches(|c| matches!(c, '"' | '{')))
    {
        if !right.starts_with("[REDACTED:") {
            summary.count(class);
            return format!("{left}={}", class.marker());
        }
        return token.to_string();
    }
    if let Some((left, right)) = token.split_once(':')
        && right.starts_with('"')
        && let key = left.trim_matches(|c| matches!(c, '"' | '{'))
        && let Some(class) = classify_field(key)
    {
        let trimmed = right.trim_start_matches('"');
        if !trimmed.starts_with("[REDACTED:") {
            summary.count(class);
            return format!("{left}:\"{}\"", class.marker());
        }
    }
    if let Some(class) = detect_value_class(token) {
        summary.count(class);
        return String::from(class.marker());
    }
    token.to_string()
}

/// Detects standalone sensitive value tokens.
fn detect_value_class(token: &str) -> Option<RedactionClass> {
    let trimmed =
        token.trim_matches(|c: char| matches!(c, ',' | ';' | '(' | ')' | '[' | ']' | '"' | '\''));
    if trimmed.starts_with("did:key:")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
    {
        return Some(RedactionClass::PeerAddress);
    }
    if let Ok(_addr) = trimmed.parse::<Ipv4Addr>() {
        return Some(RedactionClass::PeerAddress);
    }
    if let Ok(_addr) = trimmed
        .trim_matches(|c| c == '[' || c == ']')
        .parse::<Ipv6Addr>()
    {
        return Some(RedactionClass::PeerAddress);
    }
    if let Some((host, port)) = trimmed.split_once(':')
        && host.parse::<Ipv4Addr>().is_ok()
        && !port.is_empty()
        && port.bytes().all(|byte| byte.is_ascii_digit())
    {
        return Some(RedactionClass::PeerAddress);
    }
    if is_mac_address(trimmed) {
        return Some(RedactionClass::PeerAddress);
    }
    None
}

/// Detects whether a token contains unredacted secret material.
fn detect_token(token: &str, next_bearer: &mut bool) -> bool {
    if token.eq_ignore_ascii_case("bearer") {
        *next_bearer = true;
        return false;
    }
    if *next_bearer && !token.is_empty() {
        *next_bearer = false;
        if !token.starts_with("[REDACTED:") {
            return true;
        }
    }
    if let Some((left, right)) = token.split_once('=')
        && let Some(class) = classify_field(left.trim_matches(|c| matches!(c, '"' | '{')))
    {
        let marker = class.marker();
        let value = right.trim_matches(|c| matches!(c, ',' | ';' | '"' | '\''));
        if !value.starts_with(marker) && !value.starts_with("[REDACTED:") {
            return true;
        }
    }
    detect_value_class(token).is_some()
}

/// Checks whether a token has six colon-separated hex octets.
fn is_mac_address(token: &str) -> bool {
    let mut groups = token.split(':');
    let mut count = 0_usize;
    for group in groups.by_ref() {
        if group.len() != 2 || !group.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return false;
        }
        count = count.saturating_add(1);
    }
    count == 6
}
