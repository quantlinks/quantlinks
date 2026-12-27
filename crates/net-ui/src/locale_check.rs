// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Standalone Fluent catalog parser and parity/placeholder validator shared by
//! `build.rs` and runtime tests. Uses only `std` so the build script can
//! include it without pulling workspace dependencies into the host build.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::std_instead_of_alloc,
    clippy::too_long_first_doc_paragraph,
    reason = "pure-std catalog parser is shared verbatim with build.rs before alloc workspace dependencies are available"
)]

use std::collections::{BTreeMap, BTreeSet};

/// All shipped catalogs including the pseudo-locale for layout testing.
pub const ALL_LOCALES: [&str; 6] = ["en", "fr", "zh-CN", "ar", "es", "pseudo"];

/// Marker required at the top of machine-generated translation catalogs.
pub const MACHINE_TRANSLATION_MARKER: &str = "Machine-generated translation";

/// Documentation anchors required for every control-plane surface and
/// contextual help link.
pub const REQUIRED_DOC_ANCHORS: [&str; 13] = [
    "overview",
    "connect",
    "messages",
    "delegation",
    "workloads",
    "network",
    "policy",
    "resilience",
    "diagnostics",
    "settings",
    "localization",
    "security",
    "docs",
];

/// Parsed message identifiers and named placeholders for one catalog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogSummary {
    /// Message identifier to sorted placeholder names.
    pub messages: BTreeMap<String, BTreeSet<String>>,
    /// Message identifier to trimmed message value.
    pub values: BTreeMap<String, String>,
    /// Comment lines at the start of the file.
    pub comments: Vec<String>,
}

/// Keys whose localized value may legitimately equal the English value
/// (proper names, acronyms, and terms that are the same word in a locale).
pub const ENGLISH_ALLOWLIST: [&str; 48] = [
    "active-peers",
    "app-title",
    "contact-card-label",
    "contact-label",
    "contact-message",
    "contact-message-action",
    "contact-window-active",
    "delegation-count",
    "delegation-revoked-count",
    "diagnostics-doctor",
    "diagnostics-fastpath-session",
    "diagnostics-fastpath-tun",
    "diagnostics-mesh-destination",
    "diagnostics-mesh-interface",
    "diagnostics-message",
    "diagnostics-probe",
    "diagnostics-resource-bytes",
    "diagnostics-title",
    "diagnostics-update-action",
    "diagnostics-update-cause",
    "dns-upstream",
    "granted-by",
    "locale-ar",
    "locale-en",
    "locale-es",
    "locale-fr",
    "locale-pseudo",
    "locale-zh-CN",
    "media-session",
    "messages-body-label",
    "messages-card",
    "messages-destination",
    "messages-title",
    "nav-messages",
    "chat-byte-count",
    "chat-radio-status",
    "messages-destination-label",
    "messages-direction",
    "messages-source",
    "nav-diagnostics",
    "nav-sites",
    "network-airtime-ms",
    "no",
    "overview-rtt",
    "overview-suite",
    "request-cid",
    "share-kind-site",
    "sites-title",
];

/// Parses a Fluent catalog enough to validate identifiers, placeholders, and
/// machine-translation markers.
///
/// # Errors
///
/// Returns a human-readable description of malformed entries or duplicates.
pub fn parse_catalog(source: &str) -> Result<CatalogSummary, String> {
    let mut messages: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let mut current_id: Option<String> = None;
    let mut current_value = String::new();
    let mut comments = Vec::new();
    let mut seen_message = false;

    for (index, line) in source.lines().enumerate() {
        let line_number = index.saturating_add(1);
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with('#') {
            if current_id.is_none() && !seen_message {
                comments.push(String::from(trimmed));
            }
            continue;
        }
        let is_message_start = line
            .chars()
            .next()
            .is_some_and(|first| !first.is_whitespace())
            && trimmed != "}";
        if is_message_start {
            if let Some(id) = current_id.take() {
                finish_message(&mut messages, &mut values, &id, &current_value, line_number)?;
            }
            current_value.clear();
            let Some((id, value)) = line.split_once('=') else {
                return Err(format!(
                    "line {line_number}: message entry must contain '='"
                ));
            };
            let id = id.trim();
            if !is_message_id(id) {
                return Err(format!("line {line_number}: invalid message id {id:?}"));
            }
            if messages.contains_key(id) {
                return Err(format!("line {line_number}: duplicate message id {id}"));
            }
            current_id = Some(String::from(id));
            current_value.push_str(value);
            seen_message = true;
        } else if let Some(_id) = current_id.as_ref() {
            current_value.push('\n');
            current_value.push_str(trimmed);
        } else {
            return Err(format!(
                "line {line_number}: continuation line outside a message"
            ));
        }
    }
    if let Some(id) = current_id {
        finish_message(
            &mut messages,
            &mut values,
            &id,
            &current_value,
            source.lines().count(),
        )?;
    }
    if messages.is_empty() {
        return Err(String::from("catalog has no messages"));
    }
    Ok(CatalogSummary {
        messages,
        values,
        comments,
    })
}

fn finish_message(
    messages: &mut BTreeMap<String, BTreeSet<String>>,
    values: &mut BTreeMap<String, String>,
    id: &str,
    value: &str,
    line_number: usize,
) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!(
            "line {line_number}: message {id} has an empty value"
        ));
    }
    let placeholders = extract_placeholders(value);
    let _previous = messages.insert(String::from(id), placeholders);
    let _previous_value = values.insert(String::from(id), String::from(value.trim()));
    Ok(())
}

fn is_message_id(id: &str) -> bool {
    let mut chars = id.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

/// Extracts named Fluent variables such as `$count` from a message value.
#[must_use]
pub fn extract_placeholders(value: &str) -> BTreeSet<String> {
    let mut placeholders = BTreeSet::new();
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch != '$' {
            continue;
        }
        let mut name = String::new();
        while let Some(next) = chars.peek().copied() {
            if next.is_ascii_alphanumeric() || next == '_' || next == '-' {
                name.push(next);
                let _consumed = chars.next();
            } else {
                break;
            }
        }
        if !name.is_empty() {
            let _inserted = placeholders.insert(name);
        }
    }
    placeholders
}

/// Validates catalog completeness, placeholder parity, and translation
/// provenance markers across every launch locale and the pseudo-locale.
///
/// # Errors
///
/// Returns every discovered problem rather than stopping at the first one.
pub fn validate_catalogs(catalogs: &BTreeMap<String, String>) -> Result<(), Vec<String>> {
    let mut errors = Vec::new();
    let mut parsed: BTreeMap<String, CatalogSummary> = BTreeMap::new();
    for locale in ALL_LOCALES {
        let Some(source) = catalogs.get(locale) else {
            errors.push(format!("missing catalog for locale {locale}"));
            continue;
        };
        match parse_catalog(source) {
            Ok(summary) => {
                if locale != "en"
                    && locale != "pseudo"
                    && !summary
                        .comments
                        .iter()
                        .any(|comment| comment.contains(MACHINE_TRANSLATION_MARKER))
                {
                    errors.push(format!(
                        "locale {locale} must mark machine-generated translations with '{MACHINE_TRANSLATION_MARKER}'"
                    ));
                }
                let _previous = parsed.insert(String::from(locale), summary);
            }
            Err(error) => errors.push(format!("locale {locale}: {error}")),
        }
    }
    let Some(english) = parsed.get("en") else {
        return Err(errors);
    };
    for locale in ALL_LOCALES {
        if locale == "en" {
            continue;
        }
        let Some(summary) = parsed.get(locale) else {
            continue;
        };
        for (id, placeholders) in &english.messages {
            match summary.messages.get(id) {
                None => errors.push(format!("locale {locale} is missing message {id}")),
                Some(local_placeholders) if local_placeholders != placeholders => errors.push(
                    format!(
                        "locale {locale} message {id} placeholders differ: expected {placeholders:?}, got {local_placeholders:?}"
                    ),
                ),
                Some(_matching) => {}
            }
            if locale != "pseudo"
                && !ENGLISH_ALLOWLIST.contains(&id.as_str())
                && summary.values.get(id) == english.values.get(id)
            {
                errors.push(format!(
                    "locale {locale} message {id} is untranslated (matches English)"
                ));
            }
        }
        for id in summary.messages.keys() {
            if !english.messages.contains_key(id) {
                errors.push(format!("locale {locale} has unknown message {id}"));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}
