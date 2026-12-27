// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-resolver`: split-DNS resolver with local per-peer zones, per-tunnel
//! scoped resolvers/search domains, explicit clearnet `DoQ` upstreams, local
//! cache populated only at ceremony/E1+, and `/etc/resolv.conf` (or platform
//! equivalent) ownership with restore/repair hooks.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod blocklist;
pub mod doq;
pub mod error;
pub mod resolv_conf;
pub mod resolver;
pub mod wire;
pub mod zone;

pub use blocklist::{
    Blocklist, MAX_BLOCKLIST_BYTES, MAX_BLOCKLIST_ENTRIES, MAX_BLOCKLIST_LINE_BYTES,
};
pub use doq::{DoqQueryBackend, DoqUpstream, MockDoqBackend};
pub use error::ResolverError;
pub use resolv_conf::{
    InMemoryResolvConfBackend, ResolvConfBackend, ResolvConfManager, ResolvConfTarget,
    render_resolv_conf,
};
pub use resolver::{
    CacheSource, QueryPlan, ResolveRoute, ResolvedRecord, ResolverCache, ResolverConfig,
    ResolverStats, ScopedResolver, SearchDomain, SplitDnsResolver,
};
pub use wire::{MAX_DNS_WIRE_BYTES, decode_response, encode_query, is_supported_type};
pub use zone::{DnsRecord, PeerZone, RecordType, canonical_name};
