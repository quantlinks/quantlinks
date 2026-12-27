// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local-only user aliases. Aliases are never parsed from `p2p://` URLs and
//! have no wire encoding or transmission path.

use alloc::collections::BTreeMap;
use alloc::string::String;

use crate::error::WebError;
use crate::url::SiteId;

/// Local alias table mapping user-chosen names to site identifiers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasBook {
    /// Local aliases keyed by display name.
    aliases: BTreeMap<String, SiteId>,
}

impl AliasBook {
    /// Creates an empty alias book.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            aliases: BTreeMap::new(),
        }
    }

    /// Sets a local alias for a site identifier.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] for empty, oversized, control, or
    /// bidi-control alias names.
    pub fn set_alias(&mut self, name: &str, site: SiteId) -> Result<(), WebError> {
        validate_alias(name)?;
        let _previous = self.aliases.insert(String::from(name), site);
        Ok(())
    }

    /// Resolves a local alias without network or DNS access.
    #[must_use]
    pub fn resolve_alias(&self, name: &str) -> Option<&SiteId> {
        self.aliases.get(name)
    }

    /// Removes a local alias.
    #[must_use]
    pub fn remove_alias(&mut self, name: &str) -> Option<SiteId> {
        self.aliases.remove(name)
    }

    /// Returns the number of local aliases.
    #[must_use]
    pub fn len(&self) -> usize {
        self.aliases.len()
    }

    /// Returns whether the alias book is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.aliases.is_empty()
    }

    /// Iterates local aliases in deterministic name order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &SiteId)> {
        self.aliases
            .iter()
            .map(|(name, site)| (name.as_str(), site))
    }
}

/// Validates a local-only alias name.
fn validate_alias(name: &str) -> Result<(), WebError> {
    if name.is_empty() || name.chars().count() > 64 {
        return Err(WebError::InvalidConfig("alias must be 1-64 characters"));
    }
    if name.starts_with("did:") || name.contains('/') || name.contains(':') {
        return Err(WebError::InvalidConfig(
            "alias must not look like a site identifier or URL",
        ));
    }
    for ch in name.chars() {
        let code = u32::from(ch);
        let bidi_control = matches!(
            code,
            0x061c | 0x200e | 0x200f | 0x202a..=0x202e | 0x2066..=0x2069
        );
        if ch.is_control() || bidi_control {
            return Err(WebError::InvalidConfig(
                "alias contains control or bidi-control character",
            ));
        }
    }
    Ok(())
}
