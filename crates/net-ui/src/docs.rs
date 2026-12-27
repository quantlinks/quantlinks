// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Versioned, build-pinned in-app documentation with stable anchors.

use alloc::string::String;
use alloc::vec::Vec;

/// Markdown source bundled into the UI and validated at build time.
pub const UI_GUIDE_MARKDOWN: &str = include_str!("../web/docs/ui-guide.md");

/// Build version pinned into documentation links.
pub const DOCS_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Anchors that every control and contextual help link may reference.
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

/// One anchored documentation section.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocSection {
    /// Stable anchor identifier.
    pub anchor: String,
    /// Human-readable section title.
    pub title: String,
    /// Markdown body without the heading line.
    pub body: String,
}

/// Parses all anchored `## Title {#anchor}` sections from the bundled guide.
#[must_use]
pub fn sections() -> Vec<DocSection> {
    parse_sections(UI_GUIDE_MARKDOWN)
}

/// Parses anchored sections from markdown text.
#[must_use]
pub fn parse_sections(markdown: &str) -> Vec<DocSection> {
    let lines: Vec<&str> = markdown.lines().collect();
    let mut sections = Vec::new();
    let mut index = 0_usize;
    while let Some(line) = lines.get(index) {
        if let Some((title, anchor)) = parse_heading(line) {
            let mut body_lines = Vec::new();
            let mut cursor = index.saturating_add(1);
            while let Some(candidate) = lines.get(cursor) {
                if parse_heading(candidate).is_some() {
                    break;
                }
                body_lines.push(*candidate);
                cursor = cursor.saturating_add(1);
            }
            sections.push(DocSection {
                anchor: String::from(anchor),
                title: String::from(title),
                body: body_lines.join("\n").trim().to_owned(),
            });
            index = cursor;
        } else {
            index = index.saturating_add(1);
        }
    }
    sections
}

/// Validates required anchors and rejects duplicates.
///
/// # Errors
///
/// Returns a description of the first missing or duplicate anchor.
pub fn validate_sections(markdown: &str) -> Result<(), String> {
    let sections = parse_sections(markdown);
    for required in REQUIRED_DOC_ANCHORS {
        let count = sections
            .iter()
            .filter(|section| section.anchor == required)
            .count();
        if count == 0 {
            return Err(alloc::format!("missing documentation anchor #{required}"));
        }
        if count > 1 {
            return Err(alloc::format!("duplicate documentation anchor #{required}"));
        }
    }
    Ok(())
}

/// Returns the contextual help deep link for a pinned anchor.
#[must_use]
pub fn help_deep_link(anchor: &str) -> String {
    alloc::format!("#/docs/{anchor}")
}

/// Returns the documentation versioned into this build.
#[must_use]
pub const fn version() -> &'static str {
    DOCS_VERSION
}

fn parse_heading(line: &str) -> Option<(&str, &str)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("## ")?;
    let start = rest.rfind("{#")?;
    let after_anchor = rest.get(start.saturating_add(2)..)?;
    let end = after_anchor.find('}')?;
    let anchor = after_anchor.get(..end)?;
    if anchor.is_empty()
        || !anchor
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return None;
    }
    let title = rest.get(..start)?.trim();
    if title.is_empty() {
        return None;
    }
    Some((title, anchor))
}
