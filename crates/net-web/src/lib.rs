// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-web`: sans-io local `p2p://` web gateway core.
//!
//! Resolves `did:key` and SHA-384 content-hash site identifiers from a local
//! cache or injected directory without DNS, verifies signed canonical CBOR
//! site manifests and SHA-384 Merkle assets, serves verified full/partial
//! asset ranges, builds signed single-file and E0 parcel bundles, keeps
//! local-only aliases, and gates CRDT dynamic tables with pq-UCAN write
//! policies.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; capability structs are intentional"
)]

extern crate alloc;

pub mod alias;
pub mod bundle;
mod cbor;
pub mod error;
pub mod gateway;
mod h3_noq;
mod hex;
pub mod http3;
pub mod manifest;
pub mod publication;
pub mod resolver;
pub mod store;
pub mod table;
pub mod url;

pub use alias::AliasBook;
pub use bundle::{
    BundlePolicy, DownloadEstimate, E0BundlePlan, E0ParcelBudget, MAX_BUNDLE_COMPRESSED_BYTES,
    MAX_SITE_BUNDLE_BYTES, SiteBundle,
};
pub use error::WebError;
pub use gateway::{
    AssetProvider, AssetRange, E0SitePlan, Gateway, GatewayConfig, GatewayMethod, GatewayRequest,
    GatewayResponse, GatewayStatus, MemoryAssetProvider, VerifiedAsset,
};
pub use http3::{
    Http3Gateway, Http3GatewayClient, HttpGatewayHandler, MAX_HTTP3_INFLIGHT_CONNECTIONS,
    MAX_HTTP3_RESPONSE_BYTES, gateway_http_error, gateway_request_from_parts,
};
pub use manifest::{
    CodecMetadata, MAX_CODECS, MAX_MANIFEST_BYTES, MAX_SITE_ASSETS, MAX_TABLES,
    SITE_MANIFEST_VERSION, SignedSiteManifest, SiteAsset, SiteCodecKind, SiteManifest, TableSpec,
};
pub use resolver::{ResolutionSource, ResolvedSite, SiteCache, SiteDirectory, SiteResolver};
pub use store::{DiskSiteStore, STORE_FILE, SiteGcReport, SiteStoreConfig};
pub use table::{DynamicTable, TableCell, TableOp, WritePolicy, issue_owner_write_delegation};
pub use url::{P2pUrl, SITE_HASH_LEN, SiteId};
