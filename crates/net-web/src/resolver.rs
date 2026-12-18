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

/// Local manifest cache keyed by site DID and signed-manifest digest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteCache {
    /// Cached signed manifests.
    manifests: BTreeMap<SiteId, SignedSiteManifest>,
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
        manifest.verify()?;
        let digest = manifest.digest()?;
        let hash_id = SiteId::Hash(digest);
        let did_id = SiteId::Did(manifest.manifest.site.clone());
        let previous_did = self.manifests.insert(did_id, manifest.clone());
        let previous_hash = self.manifests.insert(hash_id.clone(), manifest);
        drop(previous_did);
        drop(previous_hash);
        Ok(hash_id)
    }

    /// Returns a cached manifest for a site identifier.
    #[must_use]
    pub fn get(&self, site: &SiteId) -> Option<&SignedSiteManifest> {
        self.manifests.get(site)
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
        let site = url.site();
        let (manifest, source) = if let Some(cached) = self.cache.get(site) {
            (cached.clone(), ResolutionSource::LocalCache)
        } else {
            if self.offline {
                return Err(WebError::OfflineMiss);
            }
            let lookup = directory.ok_or(WebError::SiteNotFound)?;
            let fetched = lookup.lookup(site).ok_or(WebError::SiteNotFound)?;
            fetched.verify()?;
            fetched.matches_site(site)?;
            self.cache.insert(fetched.clone())?;
            (fetched, ResolutionSource::Directory)
        };
        manifest.verify()?;
        manifest.matches_site(site)?;
        let asset = manifest.manifest.asset(url.path()).cloned();
        Ok(ResolvedSite {
            requested_site: site.clone(),
            manifest,
            source,
            asset,
        })
    }
}
