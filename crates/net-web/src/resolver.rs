// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local identifier cache and injected directory resolution for `p2p://` sites.
//! Resolution never performs DNS lookups.

use alloc::collections::BTreeMap;

use crate::error::WebError;
use crate::manifest::{SignedSiteManifest, SiteAsset};
use crate::url::{P2pUrl, SiteId};

/// Where a resolved manifest came from.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionSource {
    /// Local identifier/manifest cache.
    LocalCache,
    /// Injected local cache or DHT directory.
    Directory,
}

/// A resolved site and requested asset reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedSite {
    /// Requested site identifier.
    pub requested_site: SiteId,
    /// Verified signed manifest.
    pub manifest: SignedSiteManifest,
    /// Resolution source.
    pub source: ResolutionSource,
    /// Requested asset if the path exists in the manifest.
    pub asset: Option<SiteAsset>,
}

/// Verified cached manifest plus its precomputed canonical digest.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedManifest {
    /// Verified signed manifest.
    manifest: SignedSiteManifest,
    /// Canonical manifest digest.
    digest: [u8; 48],
}

/// Local manifest cache keyed by site DID and signed-manifest digest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteCache {
    /// Cached signed manifests.
    manifests: BTreeMap<SiteId, CachedManifest>,
}

impl SiteCache {
    /// Creates an empty local cache.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            manifests: BTreeMap::new(),
        }
    }

    /// Verifies and stores a signed manifest under its DID and digest keys.
    ///
    /// # Errors
    ///
    /// Returns signature, schema, or digest errors.
    pub fn insert(&mut self, manifest: SignedSiteManifest) -> Result<SiteId, WebError> {
        let digest = manifest.verify_and_digest()?;
        let hash_id = SiteId::Hash(digest);
        let did_id = SiteId::Did(manifest.manifest.site.clone());
        let previous_did = self.manifests.insert(
            did_id,
            CachedManifest {
                manifest: manifest.clone(),
                digest,
            },
        );
        let previous_hash = self
            .manifests
            .insert(hash_id.clone(), CachedManifest { manifest, digest });
        drop(previous_did);
        drop(previous_hash);
        Ok(hash_id)
    }

    /// Stores an already verified manifest and digest without re-verifying.
    fn insert_verified(&mut self, manifest: SignedSiteManifest, digest: [u8; 48]) -> SiteId {
        let hash_id = SiteId::Hash(digest);
        let did_id = SiteId::Did(manifest.manifest.site.clone());
        let previous_did = self.manifests.insert(
            did_id,
            CachedManifest {
                manifest: manifest.clone(),
                digest,
            },
        );
        let previous_hash = self
            .manifests
            .insert(hash_id.clone(), CachedManifest { manifest, digest });
        drop(previous_did);
        drop(previous_hash);
        hash_id
    }

    /// Returns a cached manifest for a site identifier.
    #[must_use]
    pub fn get(&self, site: &SiteId) -> Option<&SignedSiteManifest> {
        self.manifests.get(site).map(|cached| &cached.manifest)
    }

    /// Returns a cached manifest and its precomputed digest.
    fn get_with_digest(&self, site: &SiteId) -> Option<(&SignedSiteManifest, [u8; 48])> {
        self.manifests
            .get(site)
            .map(|cached| (&cached.manifest, cached.digest))
    }

    /// Returns the number of cached manifests.
    #[must_use]
    pub fn len(&self) -> usize {
        self.manifests.len()
    }

    /// Returns whether the cache is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.manifests.is_empty()
    }
}

/// Injected local cache/DHT directory source. This trait is intentionally
/// network-agnostic and has no DNS methods.
pub trait SiteDirectory {
    /// Looks up a signed manifest for a site identifier.
    fn lookup(&mut self, site: &SiteId) -> Option<SignedSiteManifest>;
}

/// Offline/online site resolver backed only by local cache and an injected directory.
#[derive(Debug, Clone, Default)]
pub struct SiteResolver {
    /// Local manifest cache.
    cache: SiteCache,
    /// Whether external directory lookups are disabled.
    offline: bool,
}

impl SiteResolver {
    /// Creates a resolver with an empty cache.
    #[must_use]
    pub const fn new(offline: bool) -> Self {
        Self {
            cache: SiteCache::new(),
            offline,
        }
    }

    /// Returns whether the resolver is offline.
    #[must_use]
    pub const fn is_offline(&self) -> bool {
        self.offline
    }

    /// Returns a reference to the local cache.
    #[must_use]
    pub const fn cache(&self) -> &SiteCache {
        &self.cache
    }

    /// Inserts a signed manifest into the local cache.
    ///
    /// # Errors
    ///
    /// Returns verification or digest errors.
    pub fn cache_manifest(&mut self, manifest: SignedSiteManifest) -> Result<SiteId, WebError> {
        self.cache.insert(manifest)
    }

    /// Resolves a `p2p://` URL using local cache and an optional injected directory.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::OfflineMiss`] when offline and uncached,
    /// [`WebError::SiteNotFound`] when directory lookup misses, or manifest
    /// verification errors when a cached/directory manifest is invalid.
    pub fn resolve_url(
        &mut self,
        url: &P2pUrl,
        directory: Option<&mut dyn SiteDirectory>,
    ) -> Result<ResolvedSite, WebError> {
        self.resolve_url_with_digest(url, directory)
            .map(|(resolved, _digest)| resolved)
    }

    /// Resolves a URL and returns the verified manifest's precomputed digest.
    ///
    /// # Errors
    ///
    /// Returns resolution or manifest verification errors.
    pub(crate) fn resolve_url_with_digest(
        &mut self,
        url: &P2pUrl,
        directory: Option<&mut dyn SiteDirectory>,
    ) -> Result<(ResolvedSite, [u8; 48]), WebError> {
        let site = url.site();
        let (manifest, digest, source) =
            if let Some((cached, digest)) = self.cache.get_with_digest(site) {
                (cached.clone(), digest, ResolutionSource::LocalCache)
            } else {
                if self.offline {
                    return Err(WebError::OfflineMiss);
                }
                let lookup = directory.ok_or(WebError::SiteNotFound)?;
                let fetched = lookup.lookup(site).ok_or(WebError::SiteNotFound)?;
                let digest = fetched.verify_matches_site(site)?;
                let _hash_id = self.cache.insert_verified(fetched.clone(), digest);
                (fetched, digest, ResolutionSource::Directory)
            };
        let asset = manifest.manifest.asset(url.path()).cloned();
        Ok((
            ResolvedSite {
                requested_site: site.clone(),
                manifest,
                source,
                asset,
            },
            digest,
        ))
    }
}
