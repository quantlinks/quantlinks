// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Durable `p2p://` manifest cache and local alias book backed by redb with
//! quota enforcement and garbage collection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    reason = "cache quota and database accounting use bounded manifest sizes and checked paths"
)]

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use net_crypto::hash::sha384;
use redb::{Database, ReadableDatabase, ReadableTable, TableDefinition};

use crate::alias::AliasBook;
use crate::error::WebError;
use crate::manifest::SignedSiteManifest;
use crate::resolver::{ResolutionSource, ResolvedSite, SiteDirectory};
use crate::url::{P2pUrl, SiteId};

/// Database filename used by [`DiskSiteStore`].
pub const STORE_FILE: &str = "sites.redb";
/// Table of verified manifests keyed by digest bytes.
const MANIFESTS_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("site_manifests");
/// Table of local aliases keyed by alias name bytes with identifier values.
const ALIASES_TABLE: TableDefinition<'_, &[u8], &[u8]> = TableDefinition::new("site_aliases");

/// Persistent site cache and alias quota configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteStoreConfig {
    /// Maximum number of distinct signed manifests retained.
    pub max_manifests: usize,
    /// Maximum encoded manifest bytes retained.
    pub max_bytes: usize,
    /// Maximum local aliases retained.
    pub max_aliases: usize,
}

impl SiteStoreConfig {
    /// Creates a validated store configuration.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] for zero limits.
    pub const fn new(
        max_manifests: usize,
        max_bytes: usize,
        max_aliases: usize,
    ) -> Result<Self, WebError> {
        if max_manifests == 0 || max_bytes == 0 || max_aliases == 0 {
            return Err(WebError::InvalidConfig(
                "site store quota limits must be non-zero",
            ));
        }
        Ok(Self {
            max_manifests,
            max_bytes,
            max_aliases,
        })
    }
}

impl Default for SiteStoreConfig {
    fn default() -> Self {
        Self {
            max_manifests: 256,
            max_bytes: 16 * 1024 * 1024,
            max_aliases: 128,
        }
    }
}

/// Result of site store garbage collection.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SiteGcReport {
    /// Manifest records removed (corrupt or non-canonical).
    pub removed_manifests: usize,
    /// Aliases removed because their site no longer resolves locally.
    pub removed_aliases: usize,
    /// Encoded manifest bytes reclaimed.
    pub reclaimed_bytes: u64,
}

/// Lazily decoded and verified manifest record.
struct LazyManifest {
    /// Digest key the stored bytes must match.
    expected_digest: [u8; 48],
    /// Canonical encoded signed manifest bytes from disk.
    bytes: Vec<u8>,
    /// Lazily decoded, verified manifest (or `None` when corrupt).
    verified: OnceLock<Option<SignedSiteManifest>>,
}

impl LazyManifest {
    /// Creates a pending lazy manifest entry.
    const fn pending(expected_digest: [u8; 48], bytes: Vec<u8>) -> Self {
        Self {
            expected_digest,
            bytes,
            verified: OnceLock::new(),
        }
    }

    /// Creates an entry from an already verified manifest.
    fn from_verified(
        expected_digest: [u8; 48],
        bytes: Vec<u8>,
        manifest: SignedSiteManifest,
    ) -> Self {
        let verified = OnceLock::new();
        let _set = verified.set(Some(manifest));
        Self {
            expected_digest,
            bytes,
            verified,
        }
    }

    /// Decodes and verifies the manifest on first access, caching the result.
    fn get(&self) -> Option<&SignedSiteManifest> {
        self.verified
            .get_or_init(|| {
                let Ok(manifest) = SignedSiteManifest::decode(&self.bytes) else {
                    return None;
                };
                let Ok(digest) = sha384(&self.bytes) else {
                    return None;
                };
                if digest != self.expected_digest {
                    return None;
                }
                Some(manifest)
            })
            .as_ref()
    }
}

/// Durable local manifest cache and alias store.
pub struct DiskSiteStore {
    /// Store root directory (database parent must exist).
    root: PathBuf,
    /// Quota configuration.
    config: SiteStoreConfig,
    /// redb database holding manifests and aliases.
    database: Database,
    /// Verified manifests keyed by digest, loaded lazily on first use.
    manifests: BTreeMap<[u8; 48], LazyManifest>,
    /// Canonical DID-to-digest index; the lowest digest wins for a site DID.
    did_index: BTreeMap<String, [u8; 48]>,
    /// Encoded size of each manifest.
    sizes: BTreeMap<[u8; 48], usize>,
    /// Total encoded manifest bytes.
    total_bytes: usize,
    /// Local-only aliases.
    aliases: AliasBook,
}

impl core::fmt::Debug for DiskSiteStore {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("DiskSiteStore")
            .field("root", &self.root)
            .field("config", &self.config)
            .field("manifests", &self.manifests.len())
            .field("total_bytes", &self.total_bytes)
            .field("aliases", &self.aliases.len())
            .finish_non_exhaustive()
    }
}

impl DiskSiteStore {
    /// Opens or creates a durable site store rooted at an existing directory.
    ///
    /// # Errors
    ///
    /// Returns database I/O or encoding errors for unreadable storage.
    pub fn open(root: &Path, config: SiteStoreConfig) -> Result<Self, WebError> {
        let database = Database::create(root.join(STORE_FILE))
            .map_err(|_| WebError::Io("cannot open site store"))?;
        {
            let write_txn = database
                .begin_write()
                .map_err(|_| WebError::Io("cannot begin site store init"))?;
            {
                let _manifests = write_txn
                    .open_table(MANIFESTS_TABLE)
                    .map_err(|_| WebError::Io("cannot open manifest table"))?;
                let _aliases = write_txn
                    .open_table(ALIASES_TABLE)
                    .map_err(|_| WebError::Io("cannot open alias table"))?;
            }
            write_txn
                .commit()
                .map_err(|_| WebError::Io("cannot commit site store init"))?;
        }
        let mut store = Self {
            root: root.to_path_buf(),
            config,
            database,
            manifests: BTreeMap::new(),
            did_index: BTreeMap::new(),
            sizes: BTreeMap::new(),
            total_bytes: 0,
            aliases: AliasBook::new(),
        };
        store.load_index()?;
        store.rebuild_did_index();
        Ok(store)
    }

    /// Rebuilds the canonical DID-to-digest index from verified manifests.
    fn rebuild_did_index(&mut self) {
        self.did_index.clear();
        for (digest, entry) in &self.manifests {
            let Some(manifest) = entry.get() else {
                continue;
            };
            let did = manifest.manifest.site.to_did_string();
            match self.did_index.get(&did) {
                Some(existing) if existing <= digest => {}
                _ => {
                    let _previous = self.did_index.insert(did, *digest);
                }
            }
        }
    }

    /// Loads manifest/alias indexes from disk without verifying manifest payloads.
    fn load_index(&mut self) -> Result<(), WebError> {
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| WebError::Io("cannot begin site store read"))?;
        {
            let manifests = read_txn
                .open_table(MANIFESTS_TABLE)
                .map_err(|_| WebError::Io("cannot open manifest table"))?;
            for entry in manifests
                .iter()
                .map_err(|_| WebError::Io("cannot scan manifest table"))?
            {
                let Ok((key, value)) = entry else {
                    continue;
                };
                let Ok(digest) = <[u8; 48]>::try_from(key.value()) else {
                    continue;
                };
                let bytes = value.value();
                if bytes.len() > self.config.max_bytes {
                    return Err(WebError::InvalidConfig(
                        "site manifest exceeds configured byte quota",
                    ));
                }
                if !self.manifests.contains_key(&digest)
                    && self.manifests.len() >= self.config.max_manifests
                {
                    return Err(WebError::InvalidConfig(
                        "site manifest count quota exceeded",
                    ));
                }
                let new_total = self.total_bytes.saturating_add(bytes.len());
                if new_total > self.config.max_bytes {
                    return Err(WebError::InvalidConfig("site manifest byte quota exceeded"));
                }
                self.total_bytes = new_total;
                let _sized = self.sizes.insert(digest, bytes.len());
                let _inserted = self
                    .manifests
                    .insert(digest, LazyManifest::pending(digest, bytes.to_vec()));
            }
        }
        {
            let aliases = read_txn
                .open_table(ALIASES_TABLE)
                .map_err(|_| WebError::Io("cannot open alias table"))?;
            for entry in aliases
                .iter()
                .map_err(|_| WebError::Io("cannot scan alias table"))?
            {
                let Ok((key, value)) = entry else {
                    continue;
                };
                let name = core::str::from_utf8(key.value())
                    .map_err(|_| WebError::InvalidEncoding("alias name is not UTF-8"))?;
                let site_text = core::str::from_utf8(value.value())
                    .map_err(|_| WebError::InvalidEncoding("alias site identifier is not UTF-8"))?;
                let site = SiteId::parse(site_text)?;
                self.aliases.set_alias(name, site)?;
            }
            if self.aliases.len() > self.config.max_aliases {
                return Err(WebError::InvalidConfig(
                    "alias table exceeds configured alias quota",
                ));
            }
        }
        Ok(())
    }

    /// Returns the store root directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Returns the quota configuration.
    #[must_use]
    pub const fn config(&self) -> SiteStoreConfig {
        self.config
    }

    /// Returns the number of cached manifests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    /// Returns whether no manifests are cached.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }

    /// Returns total encoded manifest bytes cached.
    #[must_use]
    pub const fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    /// Returns the local alias book.
    #[must_use]
    pub const fn aliases(&self) -> &AliasBook {
        &self.aliases
    }

    /// Stores a verified manifest under its content digest.
    ///
    /// # Errors
    ///
    /// Returns verification, quota, or database errors.
    pub fn store_manifest(&mut self, manifest: SignedSiteManifest) -> Result<[u8; 48], WebError> {
        let (encoded, digest) = manifest.verify_and_encode()?;
        if self.sizes.contains_key(&digest) {
            return Ok(digest);
        }
        if self.manifests.len() >= self.config.max_manifests {
            return Err(WebError::InvalidConfig(
                "site manifest count quota exceeded",
            ));
        }
        let size = encoded.len();
        if self.total_bytes.saturating_add(size) > self.config.max_bytes {
            return Err(WebError::InvalidConfig("site manifest byte quota exceeded"));
        }
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| WebError::Io("cannot begin manifest write"))?;
        {
            let mut table = write_txn
                .open_table(MANIFESTS_TABLE)
                .map_err(|_| WebError::Io("cannot open manifest table for write"))?;
            let _previous = table
                .insert(digest.as_slice(), encoded.as_slice())
                .map_err(|_| WebError::Io("cannot insert manifest"))?;
        }
        write_txn
            .commit()
            .map_err(|_| WebError::Io("cannot commit manifest write"))?;
        self.total_bytes = self.total_bytes.saturating_add(size);
        let _sized = self.sizes.insert(digest, size);
        let did = manifest.manifest.site.to_did_string();
        let _inserted = self.manifests.insert(
            digest,
            LazyManifest::from_verified(digest, encoded, manifest),
        );
        match self.did_index.get(&did) {
            Some(existing) if existing <= &digest => {}
            _ => {
                let _previous = self.did_index.insert(did, digest);
            }
        }
        Ok(digest)
    }

    /// Returns a cached manifest by digest.
    #[must_use]
    pub fn manifest(&self, digest: &[u8; 48]) -> Option<&SignedSiteManifest> {
        self.manifests.get(digest).and_then(LazyManifest::get)
    }

    /// Finds a verified manifest and digest matching a site identifier.
    fn manifest_with_digest_for_site(
        &self,
        site: &SiteId,
    ) -> Option<(&SignedSiteManifest, [u8; 48])> {
        match site {
            SiteId::Hash(hash) => {
                let manifest = self.manifests.get(hash).and_then(LazyManifest::get)?;
                Some((manifest, *hash))
            }
            SiteId::Did(did) => {
                let digest = self.did_index.get(&did.to_did_string())?;
                let manifest = self.manifests.get(digest).and_then(LazyManifest::get)?;
                if &manifest.manifest.site != did {
                    return None;
                }
                Some((manifest, *digest))
            }
        }
    }

    /// Resolves a site identifier against cached verified manifests.
    #[must_use]
    pub fn manifest_for_site(&self, site: &SiteId) -> Option<SignedSiteManifest> {
        self.manifest_with_digest_for_site(site)
            .map(|(manifest, _digest)| manifest.clone())
    }

    /// Resolves a site URL from cached manifests only (no DNS/directory).
    ///
    /// # Errors
    ///
    /// Returns site/manifest errors without any network fallback.
    pub fn resolve_url(&self, url: &P2pUrl) -> Result<ResolvedSite, WebError> {
        let site = url.site();
        let (manifest, _digest) = self
            .manifest_with_digest_for_site(site)
            .ok_or(WebError::OfflineMiss)?;
        let asset = manifest.manifest.asset(url.path()).cloned();
        Ok(ResolvedSite {
            requested_site: site.clone(),
            manifest: manifest.clone(),
            source: ResolutionSource::LocalCache,
            asset,
        })
    }

    /// Sets and persists a local alias.
    ///
    /// # Errors
    ///
    /// Returns validation, alias quota, or database errors.
    #[allow(
        clippy::needless_pass_by_value,
        reason = "public alias setter mirrors the in-memory AliasBook value API"
    )]
    pub fn set_alias(&mut self, name: &str, site: SiteId) -> Result<(), WebError> {
        if self.aliases.resolve_alias(name).is_none()
            && self.aliases.len() >= self.config.max_aliases
        {
            return Err(WebError::InvalidConfig("local alias quota exceeded"));
        }
        self.aliases.set_alias(name, site.clone())?;
        self.persist_alias(name, Some(&site))
    }

    /// Resolves a local alias to a cached site identifier and manifest.
    ///
    /// # Errors
    ///
    /// Returns not-found errors when the alias or target manifest is absent.
    pub fn resolve_alias(&self, name: &str) -> Result<ResolvedSite, WebError> {
        let site = self
            .aliases
            .resolve_alias(name)
            .ok_or(WebError::SiteNotFound)?;
        let url = P2pUrl::new(site.clone(), "/")?;
        self.resolve_url(&url)
    }

    /// Removes and persists removal of a local alias.
    ///
    /// # Errors
    ///
    /// Returns database errors while deleting the alias.
    pub fn remove_alias(&mut self, name: &str) -> Result<Option<SiteId>, WebError> {
        let removed = self.aliases.remove_alias(name);
        if removed.is_some() {
            self.persist_alias(name, None)?;
        }
        Ok(removed)
    }

    /// Removes one cached manifest and aliases referencing it.
    ///
    /// # Errors
    ///
    /// Returns database errors.
    pub fn remove_manifest(&mut self, digest: &[u8; 48]) -> Result<bool, WebError> {
        let Some(manifest) = self.manifests.remove(digest) else {
            return Ok(false);
        };
        let Some(size) = self.sizes.remove(digest) else {
            return Ok(true);
        };
        self.total_bytes = self.total_bytes.saturating_sub(size);
        self.rebuild_did_index();
        let did_site = manifest
            .get()
            .map(|decoded| SiteId::Did(decoded.manifest.site.clone()));
        let hash_site = SiteId::Hash(*digest);
        let matching: Vec<String> = self
            .aliases
            .iter()
            .filter(|(_, target)| {
                **target == hash_site || did_site.as_ref().is_some_and(|did| did == *target)
            })
            .map(|(name, _)| name.to_string())
            .collect();
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| WebError::Io("cannot begin manifest delete"))?;
        {
            let mut manifests = write_txn
                .open_table(MANIFESTS_TABLE)
                .map_err(|_| WebError::Io("cannot open manifest table for delete"))?;
            let _removed_manifest = manifests
                .remove(digest.as_slice())
                .map_err(|_| WebError::Io("cannot delete manifest"))?;
            let mut aliases = write_txn
                .open_table(ALIASES_TABLE)
                .map_err(|_| WebError::Io("cannot open alias table for delete"))?;
            for name in matching {
                let _removed_alias = aliases
                    .remove(name.as_bytes())
                    .map_err(|_| WebError::Io("cannot delete alias"))?;
                let _removed_memory = self.aliases.remove_alias(&name);
            }
        }
        write_txn
            .commit()
            .map_err(|_| WebError::Io("cannot commit manifest delete"))?;
        Ok(true)
    }

    /// Removes corrupt manifest records and dangling aliases.
    ///
    /// # Errors
    ///
    /// Returns database errors while scanning or rewriting tables.
    pub fn gc(&mut self) -> Result<SiteGcReport, WebError> {
        let mut report = SiteGcReport::default();
        let read_txn = self
            .database
            .begin_read()
            .map_err(|_| WebError::Io("cannot begin site gc read"))?;
        let mut corrupt: Vec<(Vec<u8>, u64)> = Vec::new();
        {
            let manifests = read_txn
                .open_table(MANIFESTS_TABLE)
                .map_err(|_| WebError::Io("cannot open manifest table for gc"))?;
            for entry in manifests
                .iter()
                .map_err(|_| WebError::Io("cannot scan manifest table for gc"))?
            {
                let Ok((key, value)) = entry else {
                    continue;
                };
                let key_bytes = key.value();
                let bytes = value.value();
                let valid = key_bytes.len() == 48
                    && SignedSiteManifest::decode(bytes).is_ok_and(|_decoded| {
                        sha384(bytes).is_ok_and(|digest| digest.as_slice() == key_bytes)
                    });
                if !valid {
                    corrupt.push((key_bytes.to_vec(), u64::try_from(bytes.len()).unwrap_or(0)));
                }
            }
        }
        let dangling: Vec<String> = self
            .aliases
            .iter()
            .filter(|(_, site)| self.manifest_for_site(site).is_none())
            .map(|(name, _)| name.to_string())
            .collect();
        drop(read_txn);
        if !corrupt.is_empty() || !dangling.is_empty() {
            let write_txn = self
                .database
                .begin_write()
                .map_err(|_| WebError::Io("cannot begin site gc write"))?;
            {
                let mut manifests = write_txn
                    .open_table(MANIFESTS_TABLE)
                    .map_err(|_| WebError::Io("cannot open manifest table for gc write"))?;
                for (key, size) in &corrupt {
                    let _removed = manifests
                        .remove(key.as_slice())
                        .map_err(|_| WebError::Io("cannot remove corrupt manifest"))?;
                    if let Ok(digest) = <[u8; 48]>::try_from(key.as_slice()) {
                        let _removed_memory = self.manifests.remove(&digest);
                        if let Some(accounted) = self.sizes.remove(&digest) {
                            self.total_bytes = self.total_bytes.saturating_sub(accounted);
                        }
                    }
                    report.removed_manifests = report.removed_manifests.saturating_add(1);
                    report.reclaimed_bytes = report.reclaimed_bytes.saturating_add(*size);
                }
                self.rebuild_did_index();
                let mut aliases = write_txn
                    .open_table(ALIASES_TABLE)
                    .map_err(|_| WebError::Io("cannot open alias table for gc write"))?;
                for name in &dangling {
                    let _removed = aliases
                        .remove(name.as_bytes())
                        .map_err(|_| WebError::Io("cannot remove dangling alias"))?;
                    let _removed_memory = self.aliases.remove_alias(name);
                    report.removed_aliases = report.removed_aliases.saturating_add(1);
                }
            }
            write_txn
                .commit()
                .map_err(|_| WebError::Io("cannot commit site gc"))?;
        }
        Ok(report)
    }

    /// Persists one alias insert or delete transaction.
    fn persist_alias(&self, name: &str, site: Option<&SiteId>) -> Result<(), WebError> {
        let write_txn = self
            .database
            .begin_write()
            .map_err(|_| WebError::Io("cannot begin alias write"))?;
        {
            let mut table = write_txn
                .open_table(ALIASES_TABLE)
                .map_err(|_| WebError::Io("cannot open alias table for write"))?;
            match site {
                Some(value) => {
                    let identifier = value.identifier();
                    let _previous = table
                        .insert(name.as_bytes(), identifier.as_bytes())
                        .map_err(|_| WebError::Io("cannot insert alias"))?;
                }
                None => {
                    let _removed = table
                        .remove(name.as_bytes())
                        .map_err(|_| WebError::Io("cannot delete alias"))?;
                }
            }
        }
        write_txn
            .commit()
            .map_err(|_| WebError::Io("cannot commit alias write"))?;
        Ok(())
    }
}

impl SiteDirectory for DiskSiteStore {
    fn lookup(&mut self, site: &SiteId) -> Option<SignedSiteManifest> {
        self.manifest_for_site(site)
    }
}
