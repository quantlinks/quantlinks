// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local HTTP/3 + TLS gateway planning and verified asset response serving.

use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::net::IpAddr;
use std::sync::Mutex;

use net_blobs::{
    BlobStore, Hash, MerkleTree, RangeRequest, RangeResponse, build_range_response,
    is_chunk_aligned,
};
use net_crypto::SuiteId;
use net_transport_proto::Plane;

use crate::bundle::{DownloadEstimate, E0BundlePlan, E0ParcelBudget, SiteBundle};
use crate::error::WebError;
use crate::hex;
use crate::manifest::{SignedSiteManifest, SiteAsset};
use crate::resolver::{ResolvedSite, SiteDirectory, SiteResolver};
use crate::url::P2pUrl;

/// Local gateway bind configuration. Only loopback with TLS is permitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayConfig {
    /// Loopback bind address.
    pub bind: IpAddr,
    /// Local UDP/QUIC port (0 selects an ephemeral port).
    pub port: u16,
    /// TLS is mandatory for the local gateway.
    pub require_tls: bool,
}

impl GatewayConfig {
    /// Creates a loopback-only TLS gateway configuration.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] for non-loopback addresses or disabled TLS.
    pub fn new(bind: IpAddr, port: u16, require_tls: bool) -> Result<Self, WebError> {
        let config = Self {
            bind,
            port,
            require_tls,
        };
        config.validate()?;
        Ok(config)
    }

    /// Creates a default IPv4 loopback TLS gateway configuration.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] if the bind address is not loopback.
    pub fn local_loopback(port: u16) -> Result<Self, WebError> {
        Self::new(IpAddr::V4(core::net::Ipv4Addr::LOCALHOST), port, true)
    }

    /// Validates loopback binding and mandatory TLS.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] when invalid.
    pub const fn validate(&self) -> Result<(), WebError> {
        if !self.bind.is_loopback() {
            return Err(WebError::InvalidConfig(
                "gateway must bind to a loopback address",
            ));
        }
        if !self.require_tls {
            return Err(WebError::InvalidConfig("local gateway requires TLS"));
        }
        Ok(())
    }

    /// Returns the HTTP/3 web ALPN identifier.
    #[must_use]
    pub const fn alpn(&self) -> &'static [u8] {
        Plane::Web.alpn()
    }

    /// Returns the required TLS suite.
    #[must_use]
    pub const fn suite(&self) -> SuiteId {
        SuiteId::V1
    }
}

/// Gateway request method.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayMethod {
    /// Full GET request.
    Get,
    /// HEAD request (headers only).
    Head,
}

/// Inclusive-exclusive byte range for a verified asset request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AssetRange {
    /// Chunk-aligned start offset.
    pub offset: u64,
    /// Requested length.
    pub length: u64,
}

impl AssetRange {
    /// Creates a byte range request.
    #[must_use]
    pub const fn new(offset: u64, length: u64) -> Self {
        Self { offset, length }
    }
}

/// Gateway request for a `p2p://` site asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayRequest {
    /// Request method.
    pub method: GatewayMethod,
    /// Parsed `p2p://` URL.
    pub url: P2pUrl,
    /// Optional partial asset range.
    pub range: Option<AssetRange>,
}

impl GatewayRequest {
    /// Creates a full GET request.
    #[must_use]
    pub const fn get(url: P2pUrl) -> Self {
        Self {
            method: GatewayMethod::Get,
            url,
            range: None,
        }
    }

    /// Creates a HEAD request.
    #[must_use]
    pub const fn head(url: P2pUrl) -> Self {
        Self {
            method: GatewayMethod::Head,
            url,
            range: None,
        }
    }

    /// Creates a partial GET request.
    #[must_use]
    pub const fn get_range(url: P2pUrl, offset: u64, length: u64) -> Self {
        Self {
            method: GatewayMethod::Get,
            url,
            range: Some(AssetRange::new(offset, length)),
        }
    }
}

/// HTTP response status emitted by the gateway.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GatewayStatus {
    /// 200 OK.
    Ok,
    /// 206 Partial Content.
    PartialContent,
}

impl GatewayStatus {
    /// Returns the numeric HTTP status code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::Ok => 200,
            Self::PartialContent => 206,
        }
    }
}

/// Gateway response built only after manifest/asset verification succeeds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GatewayResponse {
    /// Response status.
    pub status: GatewayStatus,
    /// Response headers.
    pub headers: BTreeMap<String, String>,
    /// Response body bytes (empty for HEAD).
    pub body: Vec<u8>,
}

impl GatewayResponse {
    /// Returns a response header value.
    #[must_use]
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// A full plaintext asset whose size and Merkle root have been verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedAsset {
    /// Verified plaintext asset bytes.
    pub data: Vec<u8>,
    /// Merkle tree built while verifying, when available.
    pub tree: Option<MerkleTree>,
}

/// Source of verified asset data or encoded range responses.
pub trait AssetProvider {
    /// Loads full plaintext asset bytes for an asset, if available.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error.
    fn load_full_asset(&mut self, asset: &SiteAsset) -> Result<Option<Vec<u8>>, WebError>;

    /// Loads an encoded `net-blobs` range response for a request, if available.
    ///
    /// # Errors
    ///
    /// Returns a provider-specific error.
    fn load_range_response(
        &mut self,
        asset: &SiteAsset,
        request: &RangeRequest,
    ) -> Result<Option<Vec<u8>>, WebError>;

    /// Returns whether `load_full_asset` bytes are already verified against
    /// the requested content root by the provider implementation.
    fn full_assets_are_preverified(&self) -> bool {
        false
    }
}

/// In-memory asset provider used by tests and small local caches.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemoryAssetProvider {
    /// Full plaintext assets keyed by Merkle root.
    full_assets: BTreeMap<Hash, Vec<u8>>,
    /// Encoded range responses keyed by `(root, offset, length)`.
    range_responses: BTreeMap<(Hash, u64, u64), Vec<u8>>,
}

impl MemoryAssetProvider {
    /// Creates an empty in-memory provider.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            full_assets: BTreeMap::new(),
            range_responses: BTreeMap::new(),
        }
    }

    /// Stores full plaintext bytes for an asset root.
    pub fn insert_full_asset(&mut self, asset: &SiteAsset, data: Vec<u8>) {
        let _previous = self.full_assets.insert(asset.root_hash, data);
    }

    /// Stores an encoded range response for `(root, offset, length)`.
    pub fn insert_range_response(
        &mut self,
        root_hash: Hash,
        offset: u64,
        length: u64,
        encoded: Vec<u8>,
    ) {
        let _previous = self
            .range_responses
            .insert((root_hash, offset, length), encoded);
    }
}

impl AssetProvider for MemoryAssetProvider {
    fn load_full_asset(&mut self, asset: &SiteAsset) -> Result<Option<Vec<u8>>, WebError> {
        Ok(self.full_assets.get(&asset.root_hash).cloned())
    }

    fn load_range_response(
        &mut self,
        asset: &SiteAsset,
        request: &RangeRequest,
    ) -> Result<Option<Vec<u8>>, WebError> {
        Ok(self
            .range_responses
            .get(&(asset.root_hash, request.offset, request.length))
            .cloned())
    }
}

impl AssetProvider for BlobStore {
    fn load_full_asset(&mut self, asset: &SiteAsset) -> Result<Option<Vec<u8>>, WebError> {
        match self.read(&asset.root_hash) {
            Ok(data) => Ok(Some(data)),
            Err(net_blobs::BlobError::BlobNotFound) => Ok(None),
            Err(error) => Err(WebError::Blob(error)),
        }
    }

    fn load_range_response(
        &mut self,
        asset: &SiteAsset,
        request: &RangeRequest,
    ) -> Result<Option<Vec<u8>>, WebError> {
        match self.read_range(&asset.root_hash, request.offset, request.length) {
            Ok(data) => {
                let proof = self.range_proof(&asset.root_hash, request.offset, request.length)?;
                let response = RangeResponse { proof, data };
                Ok(Some(response.encode()?))
            }
            Err(net_blobs::BlobError::BlobNotFound) => Ok(None),
            Err(error) => Err(WebError::Blob(error)),
        }
    }

    fn full_assets_are_preverified(&self) -> bool {
        true
    }
}

/// E0 page bundle plan verified against a ceremony-cached manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct E0SitePlan {
    /// Site identifier from the bundle.
    pub site: crate::url::SiteId,
    /// Cached manifest digest.
    pub manifest_digest: [u8; 48],
    /// Verified/decompressed single-page bundle bytes.
    pub plaintext: Vec<u8>,
    /// Download-time estimate surfaced before the first byte.
    pub estimate: DownloadEstimate,
    /// Planned E0 parcel chunks.
    pub plan: E0BundlePlan,
}

/// Maximum full verified assets retained in the gateway cache.
const MAX_CACHED_FULL_ASSETS: usize = 32;
/// Maximum verified range response payloads retained in the gateway cache.
const MAX_CACHED_RANGE_RESPONSES: usize = 128;
/// Maximum total bytes retained across cached verified full assets.
const MAX_CACHED_ASSET_BYTES: usize = 64 * 1024 * 1024;

/// Cached verified full asset bytes and optional Merkle tree.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedFullAsset {
    /// Verified plaintext bytes.
    data: Vec<u8>,
    /// Merkle tree metadata when previously built.
    tree: Option<MerkleTree>,
}

/// Cached verified encoded range response and its decoded plaintext range.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedRangeResponse {
    /// Canonical encoded range response bytes.
    encoded: Vec<u8>,
    /// Verified plaintext range data.
    data: Vec<u8>,
}

/// Bounded verified asset and range-response cache keyed by content hashes.
#[derive(Debug, Clone, Default)]
struct AssetCache {
    /// Verified full assets keyed by Merkle root.
    full: BTreeMap<Hash, CachedFullAsset>,
    /// Total bytes retained in `full`.
    total_full_bytes: usize,
    /// Verified range responses keyed by `(root, offset, length)`.
    ranges: BTreeMap<(Hash, u64, u64), CachedRangeResponse>,
}

impl AssetCache {
    /// Creates an empty verified asset cache.
    const fn new() -> Self {
        Self {
            full: BTreeMap::new(),
            total_full_bytes: 0,
            ranges: BTreeMap::new(),
        }
    }
}

/// Sans-io local gateway planner and verified response builder.
#[derive(Debug)]
pub struct Gateway {
    /// Offline/online site resolver.
    resolver: SiteResolver,
    /// Immutable verified asset cache keyed by content root hash.
    asset_cache: Mutex<AssetCache>,
}

impl Default for Gateway {
    fn default() -> Self {
        Self::new(SiteResolver::default())
    }
}

impl Clone for Gateway {
    fn clone(&self) -> Self {
        let cache = self
            .asset_cache
            .lock()
            .map_or_else(|_| AssetCache::new(), |guard| guard.clone());
        Self {
            resolver: self.resolver.clone(),
            asset_cache: Mutex::new(cache),
        }
    }
}

impl Gateway {
    /// Creates a gateway with a resolver.
    #[must_use]
    pub const fn new(resolver: SiteResolver) -> Self {
        Self {
            resolver,
            asset_cache: Mutex::new(AssetCache::new()),
        }
    }

    /// Returns the resolver.
    #[must_use]
    pub const fn resolver(&self) -> &SiteResolver {
        &self.resolver
    }

    /// Returns a mutable resolver for cache management.
    #[must_use]
    pub const fn resolver_mut(&mut self) -> &mut SiteResolver {
        &mut self.resolver
    }

    /// Resolves and serves a request, verifying manifests and asset proofs
    /// before constructing a response body.
    ///
    /// # Errors
    ///
    /// Returns resolution, authorization, range, or hash verification errors.
    pub fn serve(
        &mut self,
        request: &GatewayRequest,
        directory: Option<&mut dyn SiteDirectory>,
        provider: &mut dyn AssetProvider,
    ) -> Result<GatewayResponse, WebError> {
        let (resolved, digest) = self
            .resolver
            .resolve_url_with_digest(&request.url, directory)?;
        let asset = resolved.asset.clone().ok_or(WebError::AssetNotFound)?;
        self.serve_resolved_verified(&resolved, &asset, request, provider, digest)
    }

    /// Serves an already-resolved site asset after verification.
    ///
    /// # Errors
    ///
    /// Returns range or hash verification errors before producing a body.
    pub fn serve_resolved(
        &self,
        resolved: &ResolvedSite,
        asset: &SiteAsset,
        request: &GatewayRequest,
        provider: &mut dyn AssetProvider,
    ) -> Result<GatewayResponse, WebError> {
        let digest = resolved
            .manifest
            .verify_matches_site(&resolved.requested_site)?;
        self.serve_resolved_verified(resolved, asset, request, provider, digest)
    }

    /// Serves a resolved asset whose manifest was already verified by the
    /// resolver path, using its precomputed digest.
    fn serve_resolved_verified(
        &self,
        resolved: &ResolvedSite,
        asset: &SiteAsset,
        request: &GatewayRequest,
        provider: &mut dyn AssetProvider,
        digest: [u8; 48],
    ) -> Result<GatewayResponse, WebError> {
        if let Some(range) = request.range {
            let range_request = validate_asset_range(asset, range)?;
            if let Some(encoded) = provider.load_range_response(asset, &range_request)? {
                let data = self.verified_range_data(asset, &range_request, &encoded)?;
                return build_partial_response(
                    resolved,
                    asset,
                    &range_request,
                    data,
                    request.method,
                    digest,
                );
            }
            let verified = self
                .load_verified_full(asset, provider)?
                .ok_or(WebError::AssetNotFound)?;
            let tree = match verified.tree {
                Some(tree) if tree.root_hash() == asset.root_hash => tree,
                Some(_tree) => return Err(WebError::AssetHashMismatch),
                None => verify_full_asset(asset, &verified.data)?,
            };
            let response = build_range_response(&tree, &verified.data, &range_request)?;
            verify_range_response_binding(asset, &range_request, &response)?;
            return build_partial_response(
                resolved,
                asset,
                &range_request,
                response.data,
                request.method,
                digest,
            );
        }
        let verified = self
            .load_verified_full(asset, provider)?
            .ok_or(WebError::AssetNotFound)?;
        let mut headers = base_headers(resolved, asset, digest);
        let _previous = headers.insert(String::from("content-length"), asset.size.to_string());
        let body = if request.method == GatewayMethod::Head {
            Vec::new()
        } else {
            verified.data
        };
        Ok(GatewayResponse {
            status: GatewayStatus::Ok,
            headers,
            body,
        })
    }

    /// Loads a full asset through the provider and caches verified bytes and
    /// tree metadata keyed by content hash, rejecting conflicting bytes.
    fn load_verified_full(
        &self,
        asset: &SiteAsset,
        provider: &mut dyn AssetProvider,
    ) -> Result<Option<VerifiedAsset>, WebError> {
        let preverified = provider.full_assets_are_preverified();
        let Some(data) = provider.load_full_asset(asset)? else {
            return Ok(None);
        };
        let loaded_len = u64::try_from(data.len()).map_err(|_| WebError::FrameTooLarge)?;
        if loaded_len != asset.size {
            return Err(WebError::AssetHashMismatch);
        }
        let Ok(mut cache) = self.asset_cache.lock() else {
            if preverified {
                return Ok(Some(VerifiedAsset { data, tree: None }));
            }
            let tree = verify_full_asset(asset, &data)?;
            return Ok(Some(VerifiedAsset {
                data,
                tree: Some(tree),
            }));
        };
        if let Some(cached) = cache.full.get(&asset.root_hash) {
            if cached.data != data {
                return Err(WebError::AssetHashMismatch);
            }
            let tree = cached.tree.clone();
            return Ok(Some(VerifiedAsset { data, tree }));
        }
        let tree = if preverified {
            None
        } else {
            Some(verify_full_asset(asset, &data)?)
        };
        if data.len() <= MAX_CACHED_ASSET_BYTES {
            if cache.full.len() >= MAX_CACHED_FULL_ASSETS
                || cache.total_full_bytes.saturating_add(data.len()) > MAX_CACHED_ASSET_BYTES
            {
                cache.full.clear();
                cache.total_full_bytes = 0;
            }
            if cache.full.len() < MAX_CACHED_FULL_ASSETS {
                let size = data.len();
                cache.total_full_bytes = cache.total_full_bytes.saturating_add(size);
                let _previous = cache.full.insert(
                    asset.root_hash,
                    CachedFullAsset {
                        data: data.clone(),
                        tree: tree.clone(),
                    },
                );
            }
        }
        Ok(Some(VerifiedAsset { data, tree }))
    }

    /// Decodes and verifies an encoded range response, reusing cached results
    /// only when the provider returns identical encoded bytes.
    fn verified_range_data(
        &self,
        asset: &SiteAsset,
        request: &RangeRequest,
        encoded: &[u8],
    ) -> Result<Vec<u8>, WebError> {
        let key = (asset.root_hash, request.offset, request.length);
        if let Ok(cache) = self.asset_cache.lock()
            && let Some(cached) = cache.ranges.get(&key)
            && cached.encoded == encoded
        {
            return Ok(cached.data.clone());
        }
        let response = RangeResponse::decode(encoded)
            .map_err(|_| WebError::RangeRejected("malformed range response"))?;
        verify_range_response_binding(asset, request, &response)?;
        if let Ok(mut cache) = self.asset_cache.lock() {
            if cache.ranges.len() >= MAX_CACHED_RANGE_RESPONSES {
                cache.ranges.clear();
            }
            let _previous = cache.ranges.insert(
                key,
                CachedRangeResponse {
                    encoded: encoded.to_vec(),
                    data: response.data.clone(),
                },
            );
        }
        Ok(response.data)
    }

    /// Verifies an encoded `net-blobs` range response and builds a 206 response.
    ///
    /// # Errors
    ///
    /// Returns range, encoding, or hash errors before any body is returned.
    pub fn serve_range_response(
        resolved: &ResolvedSite,
        asset: &SiteAsset,
        range: AssetRange,
        encoded: &[u8],
    ) -> Result<GatewayResponse, WebError> {
        let range_request = validate_asset_range(asset, range)?;
        let digest = resolved.manifest.digest()?;
        serve_encoded_range(
            resolved,
            asset,
            &range_request,
            encoded,
            GatewayMethod::Get,
            digest,
        )
    }

    /// Plans and verifies an E0 single-page bundle against a ceremony-cached manifest.
    ///
    /// # Errors
    ///
    /// Returns manifest signature, bundle, decompression, budget, or rate errors.
    pub fn plan_e0_site_bundle(
        &self,
        cached_manifest: &SignedSiteManifest,
        bundle: &SiteBundle,
        link_rate_bps: u64,
        budget: E0ParcelBudget,
        max_output: u64,
    ) -> Result<E0SitePlan, WebError> {
        let plaintext = bundle.verify_with_manifest(cached_manifest, max_output)?;
        let estimate = bundle.estimate_e0_download(link_rate_bps, budget)?;
        let plan = bundle.plan_e0_parcels(link_rate_bps, budget)?;
        Ok(E0SitePlan {
            site: bundle.site.clone(),
            manifest_digest: cached_manifest.digest()?,
            plaintext,
            estimate,
            plan,
        })
    }
}

/// Verifies an encoded range response and builds a body only after proof verification.
fn serve_encoded_range(
    resolved: &ResolvedSite,
    asset: &SiteAsset,
    range_request: &RangeRequest,
    encoded: &[u8],
    method: GatewayMethod,
    digest: [u8; 48],
) -> Result<GatewayResponse, WebError> {
    let response = RangeResponse::decode(encoded)
        .map_err(|_| WebError::RangeRejected("malformed range response"))?;
    verify_range_response_binding(asset, range_request, &response)?;
    build_partial_response(
        resolved,
        asset,
        range_request,
        response.data,
        method,
        digest,
    )
}

/// Builds headers and body for a verified partial-content response.
fn build_partial_response(
    resolved: &ResolvedSite,
    asset: &SiteAsset,
    range_request: &RangeRequest,
    data: Vec<u8>,
    method: GatewayMethod,
    digest: [u8; 48],
) -> Result<GatewayResponse, WebError> {
    let mut headers = base_headers(resolved, asset, digest);
    let end = range_request
        .offset
        .checked_add(range_request.length)
        .ok_or(WebError::RangeRejected("range end overflow"))?;
    insert_header(
        &mut headers,
        "content-range",
        alloc::format!(
            "bytes {}-{}/{}",
            range_request.offset,
            end.saturating_sub(1),
            asset.size
        ),
    );
    insert_header(
        &mut headers,
        "content-length",
        range_request.length.to_string(),
    );
    let body = if method == GatewayMethod::Head {
        Vec::new()
    } else {
        data
    };
    Ok(GatewayResponse {
        status: GatewayStatus::PartialContent,
        headers,
        body,
    })
}

/// Validates and converts a gateway asset range into a `net-blobs` request.
fn validate_asset_range(asset: &SiteAsset, range: AssetRange) -> Result<RangeRequest, WebError> {
    if range.length == 0 {
        return Err(WebError::RangeRejected("range length must be non-zero"));
    }
    let end = range
        .offset
        .checked_add(range.length)
        .ok_or(WebError::RangeRejected("range end overflow"))?;
    if range.offset >= asset.size || end > asset.size {
        return Err(WebError::RangeRejected("range is out of asset bounds"));
    }
    if !is_chunk_aligned(range.offset) {
        return Err(WebError::RangeRejected(
            "range offset must be 16 KiB aligned",
        ));
    }
    if !is_chunk_aligned(range.length) && end != asset.size {
        return Err(WebError::RangeRejected(
            "range length must be 16 KiB aligned unless it reaches asset end",
        ));
    }
    Ok(RangeRequest {
        root_hash: asset.root_hash,
        offset: range.offset,
        length: range.length,
    })
}

/// Builds and verifies a Merkle tree over full asset bytes.
fn verify_full_asset(asset: &SiteAsset, data: &[u8]) -> Result<MerkleTree, WebError> {
    if u64::try_from(data.len()).map_err(|_| WebError::FrameTooLarge)? != asset.size {
        return Err(WebError::AssetHashMismatch);
    }
    let tree = MerkleTree::from_data(data)?;
    if tree.root_hash() != asset.root_hash {
        return Err(WebError::AssetHashMismatch);
    }
    Ok(tree)
}

/// Verifies that a range response matches the requested asset/range and proof.
fn verify_range_response_binding(
    asset: &SiteAsset,
    request: &RangeRequest,
    response: &RangeResponse,
) -> Result<(), WebError> {
    if response.proof.root != asset.root_hash
        || response.proof.total_len != asset.size
        || response.proof.offset != request.offset
        || response.proof.length != request.length
    {
        return Err(WebError::AssetHashMismatch);
    }
    response
        .verify(asset.root_hash)
        .map_err(|_| WebError::AssetHashMismatch)?;
    if u64::try_from(response.data.len()).map_err(|_| WebError::FrameTooLarge)? != request.length {
        return Err(WebError::AssetHashMismatch);
    }
    Ok(())
}

/// Builds common response headers after verification.
fn base_headers(
    resolved: &ResolvedSite,
    asset: &SiteAsset,
    digest: [u8; 48],
) -> BTreeMap<String, String> {
    let mut headers = BTreeMap::new();
    insert_header(&mut headers, "content-type", asset.content_type.clone());
    insert_header(
        &mut headers,
        "x-quantlinks-site",
        resolved.requested_site.identifier(),
    );
    insert_header(
        &mut headers,
        "x-quantlinks-root",
        hex::encode(&asset.root_hash),
    );
    insert_header(
        &mut headers,
        "x-quantlinks-manifest-digest",
        hex::encode(&digest),
    );
    insert_header(
        &mut headers,
        "x-quantlinks-verified",
        String::from("sha384-merkle"),
    );
    headers
}

/// Inserts a response header, replacing any previous value.
fn insert_header(headers: &mut BTreeMap<String, String>, name: &str, value: String) {
    let _previous = headers.insert(String::from(name), value);
}
