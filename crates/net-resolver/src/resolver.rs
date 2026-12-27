// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Split-DNS resolver planning: per-peer local zones, per-tunnel scoped
//! resolvers/search domains, explicit clearnet `DoQ` upstreams, and local cache.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_envelope::Envelope;

use crate::blocklist::Blocklist;
use crate::doq::{DoqQueryBackend, DoqUpstream};
use crate::error::ResolverError;
use crate::zone::{DnsRecord, PeerZone, RecordType, canonical_name};

/// Per-tunnel scoped resolver binding a domain suffix to an explicit `DoQ` upstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScopedResolver {
    /// Domain suffix (canonical).
    pub suffix: String,
    /// Tunnel id this resolver applies to.
    pub tunnel_id: u16,
    /// Explicit `DoQ` upstream.
    pub upstream: DoqUpstream,
}

/// Per-tunnel search domain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDomain {
    /// Search domain (canonical).
    pub domain: String,
    /// Tunnel id this search domain applies to.
    pub tunnel_id: u16,
}

/// Resolver configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolverConfig {
    /// Local per-peer zones.
    pub peer_zones: Vec<PeerZone>,
    /// Scoped per-tunnel resolvers.
    pub scoped_resolvers: Vec<ScopedResolver>,
    /// Per-tunnel search domains.
    pub search_domains: Vec<SearchDomain>,
    /// Explicitly configured clearnet `DoQ` upstreams.
    pub clearnet_upstreams: Vec<DoqUpstream>,
    /// Cache TTL in seconds.
    pub cache_ttl_secs: u64,
}

impl Default for ResolverConfig {
    fn default() -> Self {
        Self {
            peer_zones: Vec::new(),
            scoped_resolvers: Vec::new(),
            search_domains: Vec::new(),
            clearnet_upstreams: Vec::new(),
            cache_ttl_secs: 300,
        }
    }
}

impl ResolverConfig {
    /// Creates an empty resolver config with default cache TTL.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a local peer zone.
    pub fn add_peer_zone(&mut self, zone: PeerZone) {
        self.peer_zones.push(zone);
    }

    /// Adds a scoped resolver after canonicalizing its suffix.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid suffix.
    pub fn add_scoped_resolver(
        &mut self,
        suffix: &str,
        tunnel_id: u16,
        upstream: DoqUpstream,
    ) -> Result<(), ResolverError> {
        let canonical_suffix = canonical_name(suffix)?;
        self.scoped_resolvers.push(ScopedResolver {
            suffix: canonical_suffix,
            tunnel_id,
            upstream,
        });
        Ok(())
    }

    /// Adds a per-tunnel search domain.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid domain.
    pub fn add_search_domain(&mut self, domain: &str, tunnel_id: u16) -> Result<(), ResolverError> {
        let canonical_domain = canonical_name(domain)?;
        self.search_domains.push(SearchDomain {
            domain: canonical_domain,
            tunnel_id,
        });
        Ok(())
    }

    /// Sets explicit clearnet `DoQ` upstreams.
    pub fn set_clearnet_upstreams(&mut self, upstreams: Vec<DoqUpstream>) {
        self.clearnet_upstreams = upstreams;
    }

    /// Validates resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid TTL/names or duplicate scoped bindings.
    pub fn validate(&self) -> Result<(), ResolverError> {
        if self.cache_ttl_secs == 0 {
            return Err(ResolverError::InvalidConfig("cache TTL must be non-zero"));
        }
        for resolver in &self.scoped_resolvers {
            drop(canonical_name(&resolver.suffix)?);
            if resolver.upstream.server_name().is_empty() {
                return Err(ResolverError::InvalidConfig(
                    "scoped resolver upstream name empty",
                ));
            }
        }
        for search in &self.search_domains {
            drop(canonical_name(&search.domain)?);
        }
        for upstream in &self.clearnet_upstreams {
            if upstream.server_name().is_empty() {
                return Err(ResolverError::InvalidConfig(
                    "clearnet resolver upstream name empty",
                ));
            }
        }
        Ok(())
    }
}

/// Scoped or clearnet upstream selected after local-zone lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
enum UpstreamPlan {
    /// Resolve via per-tunnel scoped `DoQ` resolver.
    Scoped {
        /// Matching tunnel id.
        tunnel_id: u16,
        /// Matched suffix.
        suffix: String,
        /// Explicit upstream.
        upstream: DoqUpstream,
    },
    /// Resolve via explicit clearnet `DoQ` upstream (never host DNS).
    Clearnet {
        /// Explicit upstream.
        upstream: DoqUpstream,
    },
}

/// Local cache population source.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CacheSource {
    /// Off-air trust ceremony.
    Ceremony,
    /// E1+ link exchange.
    E1Plus,
    /// E0 air (forbidden).
    E0Air,
}

/// Scope under which a cache entry was produced.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
enum CacheScope {
    /// Explicitly populated ceremony/E1+ entry visible to all scopes.
    #[default]
    Global,
    /// Answer produced by a per-tunnel scoped resolver.
    Scoped {
        /// Tunnel identifier selected for the lookup.
        tunnel_id: u16,
        /// Explicit upstream server name.
        upstream: String,
    },
    /// Answer produced by a clearnet upstream.
    Clearnet {
        /// Explicit upstream server name.
        upstream: String,
    },
}

/// One cache entry.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CacheEntry {
    /// Cached record.
    record: DnsRecord,
    /// Expiry virtual time in seconds.
    expires_at_secs: u64,
}

/// Local resolver cache populated only at ceremony/E1+.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ResolverCache {
    /// Entries keyed by scope, canonical name, and record type.
    entries: BTreeMap<(CacheScope, String, RecordType), CacheEntry>,
}

impl ResolverCache {
    /// Creates an empty cache.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            entries: BTreeMap::new(),
        }
    }

    /// Inserts a record from an allowed source, rejecting E0 air.
    ///
    /// # Errors
    ///
    /// Returns [`ResolverError::E0AirForbidden`] for E0 air population or
    /// config errors for invalid names/TTL.
    pub fn insert(
        &mut self,
        name: &str,
        record: DnsRecord,
        ttl_secs: u64,
        now_secs: u64,
        source: CacheSource,
    ) -> Result<(), ResolverError> {
        self.insert_scoped(name, record, ttl_secs, now_secs, source, CacheScope::Global)
    }

    /// Inserts a record under a resolver scope, rejecting E0 air.
    fn insert_scoped(
        &mut self,
        name: &str,
        record: DnsRecord,
        ttl_secs: u64,
        now_secs: u64,
        source: CacheSource,
        scope: CacheScope,
    ) -> Result<(), ResolverError> {
        if source == CacheSource::E0Air {
            return Err(ResolverError::E0AirForbidden);
        }
        if ttl_secs == 0 {
            return Err(ResolverError::InvalidConfig("cache TTL must be non-zero"));
        }
        let canonical = canonical_name(name)?;
        let expires_at_secs = now_secs
            .checked_add(ttl_secs)
            .ok_or(ResolverError::InvalidConfig("cache expiry overflow"))?;
        self.prune_expired(now_secs);
        let _previous = self.entries.insert(
            (scope, canonical, record.record_type()),
            CacheEntry {
                record,
                expires_at_secs,
            },
        );
        Ok(())
    }

    /// Peeks a non-expired cached record in the global (ceremony/E1+) scope.
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid names.
    pub fn peek(
        &self,
        name: &str,
        record_type: RecordType,
        now_secs: u64,
    ) -> Result<Option<DnsRecord>, ResolverError> {
        self.peek_scoped(name, record_type, now_secs, &CacheScope::Global)
    }

    /// Peeks a non-expired cached record in `scope`.
    fn peek_scoped(
        &self,
        name: &str,
        record_type: RecordType,
        now_secs: u64,
        scope: &CacheScope,
    ) -> Result<Option<DnsRecord>, ResolverError> {
        let canonical = canonical_name(name)?;
        Ok(self
            .entries
            .get(&(scope.clone(), canonical, record_type))
            .filter(|entry| entry.expires_at_secs > now_secs)
            .map(|entry| entry.record.clone()))
    }

    /// Returns the number of cache entries (including expired entries not yet pruned).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the cache is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Drops entries whose TTL has elapsed at `now_secs`.
    fn prune_expired(&mut self, now_secs: u64) {
        self.entries
            .retain(|_, entry| entry.expires_at_secs > now_secs);
    }
}

/// Query plan selected for a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryPlan {
    /// Resolve from local per-peer zone.
    LocalZone {
        /// Peer identity owning the record.
        peer: DidKey,
        /// Resolved record.
        record: DnsRecord,
    },
    /// Resolve via per-tunnel scoped `DoQ` resolver.
    ScopedDoq {
        /// Matching tunnel id.
        tunnel_id: u16,
        /// Matched suffix.
        suffix: String,
        /// Explicit upstream.
        upstream: DoqUpstream,
    },
    /// Resolve via explicit clearnet `DoQ` upstream (never host DNS).
    ClearnetDoq {
        /// Explicit upstream.
        upstream: DoqUpstream,
    },
}

/// Route used by a resolved query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveRoute {
    /// Local peer zone.
    LocalZone {
        /// Peer identity.
        peer: DidKey,
    },
    /// Local cache hit.
    CacheHit,
    /// Per-tunnel scoped `DoQ` upstream.
    ScopedDoq {
        /// Tunnel id.
        tunnel_id: u16,
        /// Upstream server name.
        upstream: String,
    },
    /// Explicit clearnet `DoQ` upstream.
    ClearnetDoq {
        /// Upstream server name.
        upstream: String,
    },
}

/// Resolved record and route.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedRecord {
    /// Resolved DNS record.
    pub record: DnsRecord,
    /// Route used.
    pub route: ResolveRoute,
}

/// Resolver counters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResolverStats {
    /// Local peer-zone hits.
    pub local_hits: u64,
    /// Cache hits.
    pub cache_hits: u64,
    /// Scoped `DoQ` queries.
    pub scoped_queries: u64,
    /// Clearnet `DoQ` queries.
    pub clearnet_queries: u64,
    /// Refused queries.
    pub refused: u64,
}

/// Split-DNS resolver with per-peer zones and per-tunnel scoped resolvers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SplitDnsResolver {
    /// Resolver configuration.
    config: ResolverConfig,
    /// Name/type index of local peer-zone records (first-zone wins).
    peer_zone_index: BTreeMap<String, BTreeMap<RecordType, (usize, DnsRecord)>>,
    /// Local cache.
    cache: ResolverCache,
    /// Stats.
    stats: ResolverStats,
    /// Local blocklist with allowlist precedence.
    blocklist: Blocklist,
}

impl SplitDnsResolver {
    /// Creates a resolver from validated configuration.
    ///
    /// # Errors
    ///
    /// Returns config validation errors.
    pub fn new(config: ResolverConfig) -> Result<Self, ResolverError> {
        config.validate()?;
        let mut peer_zone_index: BTreeMap<String, BTreeMap<RecordType, (usize, DnsRecord)>> =
            BTreeMap::new();
        for (zone_index, zone) in config.peer_zones.iter().enumerate() {
            for ((name, record_type), record) in zone.entries() {
                let by_type = peer_zone_index.entry(name.clone()).or_default();
                let _previous = by_type
                    .entry(*record_type)
                    .or_insert_with(|| (zone_index, record.clone()));
            }
        }
        Ok(Self {
            config,
            peer_zone_index,
            cache: ResolverCache::new(),
            stats: ResolverStats::default(),
            blocklist: Blocklist::new(),
        })
    }

    /// Looks up a local peer-zone record using the prebuilt name/type index.
    fn local_record(
        &self,
        canonical: &str,
        record_type: RecordType,
    ) -> Option<(&DnsRecord, usize)> {
        let (zone_index, record) = self.peer_zone_index.get(canonical)?.get(&record_type)?;
        Some((record, *zone_index))
    }

    /// Returns the configuration.
    #[must_use]
    pub const fn config(&self) -> &ResolverConfig {
        &self.config
    }

    /// Returns resolver stats.
    #[must_use]
    pub const fn stats(&self) -> ResolverStats {
        self.stats
    }

    /// Replaces the local blocklist used for clearnet resolution.
    pub fn set_blocklist(&mut self, blocklist: Blocklist) {
        self.blocklist = blocklist;
    }

    /// Returns the configured blocklist.
    #[must_use]
    pub const fn blocklist(&self) -> &Blocklist {
        &self.blocklist
    }

    /// Returns the local cache.
    #[must_use]
    pub const fn cache(&self) -> &ResolverCache {
        &self.cache
    }

    /// Populates the cache from an off-air ceremony (allowed).
    ///
    /// # Errors
    ///
    /// Returns cache insertion errors.
    pub fn populate_cache_from_ceremony(
        &mut self,
        name: &str,
        record: DnsRecord,
        ttl_secs: u64,
        now_secs: u64,
    ) -> Result<(), ResolverError> {
        self.cache
            .insert(name, record, ttl_secs, now_secs, CacheSource::Ceremony)
    }

    /// Populates the cache from E1+ exchange (allowed).
    ///
    /// # Errors
    ///
    /// Returns cache insertion errors.
    pub fn populate_cache_from_e1plus(
        &mut self,
        name: &str,
        record: DnsRecord,
        ttl_secs: u64,
        now_secs: u64,
    ) -> Result<(), ResolverError> {
        self.cache
            .insert(name, record, ttl_secs, now_secs, CacheSource::E1Plus)
    }

    /// Attempts E0-air cache population (always refused).
    ///
    /// # Errors
    ///
    /// Always returns [`ResolverError::E0AirForbidden`].
    pub fn populate_cache_from_e0_air(
        &mut self,
        name: &str,
        record: DnsRecord,
        ttl_secs: u64,
        now_secs: u64,
    ) -> Result<(), ResolverError> {
        self.cache
            .insert(name, record, ttl_secs, now_secs, CacheSource::E0Air)
    }

    /// Returns per-tunnel search candidates (original name plus suffixed names).
    ///
    /// # Errors
    ///
    /// Returns config errors for invalid names.
    pub fn search_candidates(
        &self,
        name: &str,
        tunnel_id: Option<u16>,
    ) -> Result<Vec<String>, ResolverError> {
        let canonical = canonical_name(name)?;
        let mut candidates = Vec::new();
        candidates.push(canonical.clone());
        if let Some(id) = tunnel_id {
            for search in &self.config.search_domains {
                if search.tunnel_id == id {
                    candidates.push(alloc::format!("{canonical}.{}", search.domain));
                }
            }
        }
        Ok(candidates)
    }

    /// Plans a query without executing network I/O; tunnel/clearnet scoping
    /// never selects host DNS.
    ///
    /// # Errors
    ///
    /// Returns [`ResolverError::E0AirForbidden`] on E0, [`ResolverError::Blocked`]
    /// when the canonical name is blocklisted, [`ResolverError::NoUpstream`]
    /// when no explicit upstream is configured, or config/name errors.
    pub fn plan_query(
        &self,
        name: &str,
        record_type: RecordType,
        tunnel_id: Option<u16>,
        envelope: Envelope,
        _now_secs: u64,
    ) -> Result<QueryPlan, ResolverError> {
        if envelope == Envelope::E0 {
            return Err(ResolverError::E0AirForbidden);
        }
        let canonical = canonical_name(name)?;
        if let Some((record, zone_index)) = self.local_record(&canonical, record_type) {
            let peer = self
                .config
                .peer_zones
                .get(zone_index)
                .map(|zone| zone.peer().clone())
                .ok_or(ResolverError::InvalidConfig("local peer zone missing"))?;
            return Ok(QueryPlan::LocalZone {
                peer,
                record: record.clone(),
            });
        }
        if self.blocklist.is_blocked(&canonical) {
            return Err(ResolverError::Blocked);
        }
        match self.plan_upstream(&canonical, tunnel_id)? {
            UpstreamPlan::Scoped {
                tunnel_id: scoped_tunnel_id,
                suffix,
                upstream,
            } => Ok(QueryPlan::ScopedDoq {
                tunnel_id: scoped_tunnel_id,
                suffix,
                upstream,
            }),
            UpstreamPlan::Clearnet { upstream } => Ok(QueryPlan::ClearnetDoq { upstream }),
        }
    }

    /// Plans scoped or clearnet `DoQ` after local zones have already been considered.
    ///
    /// # Errors
    ///
    /// Returns [`ResolverError::NoUpstream`] when no explicit upstream is configured.
    fn plan_upstream(
        &self,
        canonical: &str,
        tunnel_id: Option<u16>,
    ) -> Result<UpstreamPlan, ResolverError> {
        if let Some(id) = tunnel_id {
            let mut best: Option<&ScopedResolver> = None;
            for resolver in &self.config.scoped_resolvers {
                if resolver.tunnel_id != id {
                    continue;
                }
                let matches = canonical
                    .strip_suffix(&resolver.suffix)
                    .is_some_and(|prefix| prefix.is_empty() || prefix.ends_with('.'));
                if matches
                    && best.is_none_or(|current| resolver.suffix.len() > current.suffix.len())
                {
                    best = Some(resolver);
                }
            }
            if let Some(resolver) = best {
                return Ok(UpstreamPlan::Scoped {
                    tunnel_id: id,
                    suffix: resolver.suffix.clone(),
                    upstream: resolver.upstream.clone(),
                });
            }
        }
        let upstream = self
            .config
            .clearnet_upstreams
            .first()
            .cloned()
            .ok_or(ResolverError::NoUpstream)?;
        Ok(UpstreamPlan::Clearnet { upstream })
    }

    /// Resolves a name using local zones, cache, scoped `DoQ`, or explicit clearnet `DoQ`.
    ///
    /// # Errors
    ///
    /// Returns scoping/upstream/backend/not-found errors.
    #[allow(
        clippy::too_many_lines,
        reason = "resolve keeps local-zone, scoped/clearnet cache, query, and stats flow together"
    )]
    pub fn resolve(
        &mut self,
        name: &str,
        record_type: RecordType,
        tunnel_id: Option<u16>,
        envelope: Envelope,
        now_secs: u64,
        backend: &mut impl DoqQueryBackend,
    ) -> Result<ResolvedRecord, ResolverError> {
        if envelope == Envelope::E0 {
            self.stats.refused = self.stats.refused.saturating_add(1);
            return Err(ResolverError::E0AirForbidden);
        }
        let canonical = canonical_name(name)?;
        if let Some((found, zone_index)) = self.local_record(&canonical, record_type) {
            let peer = self
                .config
                .peer_zones
                .get(zone_index)
                .map(|zone| zone.peer().clone())
                .ok_or(ResolverError::InvalidConfig("local peer zone missing"))?;
            let record = found.clone();
            self.stats.local_hits = self.stats.local_hits.saturating_add(1);
            return Ok(ResolvedRecord {
                record,
                route: ResolveRoute::LocalZone { peer },
            });
        }
        if self.blocklist.is_blocked(&canonical) {
            self.stats.refused = self.stats.refused.saturating_add(1);
            return Err(ResolverError::Blocked);
        }
        if let Some(record) = self.cache.peek(&canonical, record_type, now_secs)? {
            self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
            return Ok(ResolvedRecord {
                record,
                route: ResolveRoute::CacheHit,
            });
        }
        let plan = match self.plan_upstream(&canonical, tunnel_id) {
            Ok(plan) => plan,
            Err(error) => {
                self.stats.refused = self.stats.refused.saturating_add(1);
                return Err(error);
            }
        };
        let scope = match &plan {
            UpstreamPlan::Scoped {
                tunnel_id: plan_tunnel_id,
                upstream,
                ..
            } => CacheScope::Scoped {
                tunnel_id: *plan_tunnel_id,
                upstream: String::from(upstream.server_name()),
            },
            UpstreamPlan::Clearnet { upstream } => CacheScope::Clearnet {
                upstream: String::from(upstream.server_name()),
            },
        };
        if let Some(record) = self
            .cache
            .peek_scoped(&canonical, record_type, now_secs, &scope)?
        {
            self.stats.cache_hits = self.stats.cache_hits.saturating_add(1);
            return Ok(ResolvedRecord {
                record,
                route: ResolveRoute::CacheHit,
            });
        }
        match plan {
            UpstreamPlan::Scoped {
                tunnel_id: plan_tunnel_id,
                upstream,
                ..
            } => {
                self.stats.scoped_queries = self.stats.scoped_queries.saturating_add(1);
                let record = backend
                    .query(&upstream, &canonical, record_type)?
                    .ok_or(ResolverError::NotFound)?;
                self.cache.insert_scoped(
                    &canonical,
                    record.clone(),
                    self.config.cache_ttl_secs,
                    now_secs,
                    CacheSource::E1Plus,
                    scope,
                )?;
                Ok(ResolvedRecord {
                    record,
                    route: ResolveRoute::ScopedDoq {
                        tunnel_id: plan_tunnel_id,
                        upstream: String::from(upstream.server_name()),
                    },
                })
            }
            UpstreamPlan::Clearnet { upstream } => {
                self.stats.clearnet_queries = self.stats.clearnet_queries.saturating_add(1);
                let record = backend
                    .query(&upstream, &canonical, record_type)?
                    .ok_or(ResolverError::NotFound)?;
                self.cache.insert_scoped(
                    &canonical,
                    record.clone(),
                    self.config.cache_ttl_secs,
                    now_secs,
                    CacheSource::E1Plus,
                    scope,
                )?;
                Ok(ResolvedRecord {
                    record,
                    route: ResolveRoute::ClearnetDoq {
                        upstream: String::from(upstream.server_name()),
                    },
                })
            }
        }
    }
}
