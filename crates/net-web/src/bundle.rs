// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed single-file bundles and E0 parcel/download estimates.

use alloc::string::String;
use alloc::vec::Vec;

use net_blobs::MerkleTree;
use net_blobs::compression::{
    CompressedBlob, CompressionCodec, CompressionConfig, MAX_DECOMPRESSED_BYTES,
    SignedCompressionManifest,
};
use net_constrained::{E0_MAX_PAYLOAD, E0_PARCEL_OVERHEAD};
use net_crypto::SignatureKeyPair;

use crate::cbor::{CborReader, CborWriter};
use crate::error::WebError;
use crate::manifest::SignedSiteManifest;
use crate::url::{SiteId, validate_site_path};

/// Maximum encoded site bundle bytes accepted from untrusted input.
pub const MAX_SITE_BUNDLE_BYTES: usize = 16 * 1024 * 1024;
/// Maximum compressed payload bytes in a bundle.
pub const MAX_BUNDLE_COMPRESSED_BYTES: usize = 16 * 1024 * 1024;

/// Policy for selecting a signed single-file bundle codec.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BundlePolicy {
    /// Site is expected to be loaded from a cold cache.
    pub cold_cache: bool,
    /// Link is slow enough to justify compression.
    pub slow_link: bool,
}

impl BundlePolicy {
    /// Creates a bundle policy.
    #[must_use]
    pub const fn new(cold_cache: bool, slow_link: bool) -> Self {
        Self {
            cold_cache,
            slow_link,
        }
    }

    /// Selects a bundle codec: brotli for text bundles, zstd for cold/slow
    /// binary assets, and none for warm fast binary assets.
    #[must_use]
    pub fn codec_for(
        &self,
        content_type: &str,
        brotli_preferred: bool,
    ) -> Option<CompressionCodec> {
        let media_type = content_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        let is_text = brotli_preferred
            || media_type.starts_with("text/")
            || matches!(
                media_type.as_str(),
                "application/json" | "application/javascript" | "image/svg+xml"
            );
        if is_text {
            Some(CompressionCodec::BrotliText)
        } else if self.cold_cache || self.slow_link {
            Some(CompressionCodec::ZstdSeekable)
        } else {
            None
        }
    }
}

/// CBOR-encoded signed single-file site bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteBundle {
    /// Site identifier this bundle belongs to.
    pub site: SiteId,
    /// SHA-384 digest of the cached signed site manifest.
    pub manifest_digest: [u8; 48],
    /// Asset path within the site.
    pub path: String,
    /// Asset MIME content type.
    pub content_type: String,
    /// ML-DSA-87-signed compression manifest from `net-blobs`.
    pub compression_manifest: SignedCompressionManifest,
    /// Compressed frame bytes.
    pub compressed_bytes: Vec<u8>,
}

impl SiteBundle {
    /// Builds a signed bundle for an asset when the policy recommends compression.
    ///
    /// # Errors
    ///
    /// Returns verification, Merkle, compression, or signing errors.
    pub fn build(
        site: SiteId,
        cached_manifest: &SignedSiteManifest,
        asset_path: &str,
        plaintext: &[u8],
        signer_key: &SignatureKeyPair,
        policy: BundlePolicy,
    ) -> Result<Option<Self>, WebError> {
        let manifest_digest = cached_manifest.verify_matches_site(&site)?;
        let asset = cached_manifest
            .manifest
            .asset(asset_path)
            .ok_or(WebError::AssetNotFound)?;
        let tree = MerkleTree::from_data(plaintext)?;
        if tree.root_hash() != asset.root_hash {
            return Err(WebError::AssetHashMismatch);
        }
        if u64::try_from(plaintext.len()).map_err(|_| WebError::FrameTooLarge)? != asset.size {
            return Err(WebError::AssetHashMismatch);
        }
        let Some(codec) = policy.codec_for(&asset.content_type, asset.brotli_preferred) else {
            return Ok(None);
        };
        let signer = net_auth::DidKey::from_verifying_key(signer_key.public_key().clone());
        if signer != cached_manifest.manifest.site {
            return Err(WebError::BundleInvalid(
                "bundle signer does not match manifest site",
            ));
        }
        let config = CompressionConfig {
            codec,
            max_decompressed_size: MAX_DECOMPRESSED_BYTES,
            ..CompressionConfig::default()
        };
        let compressed = CompressedBlob::compress(plaintext, &config, signer_key)?;
        Ok(Some(Self {
            site,
            manifest_digest,
            path: String::from(asset_path),
            content_type: asset.content_type.clone(),
            compression_manifest: compressed.signed_manifest,
            compressed_bytes: compressed.bytes,
        }))
    }

    /// Verifies this bundle against a ceremony-cached signed manifest and
    /// returns the decompressed plaintext.
    ///
    /// # Errors
    ///
    /// Returns signature, digest, schema, compression, or root mismatch errors.
    pub fn verify_with_manifest(
        &self,
        cached_manifest: &SignedSiteManifest,
        max_output: u64,
    ) -> Result<Vec<u8>, WebError> {
        let manifest_digest = cached_manifest.verify_matches_site(&self.site)?;
        if self.manifest_digest != manifest_digest {
            return Err(WebError::BundleInvalid(
                "bundle manifest digest does not match cached manifest",
            ));
        }
        let asset = cached_manifest
            .manifest
            .asset(&self.path)
            .ok_or(WebError::AssetNotFound)?;
        if asset.content_type != self.content_type {
            return Err(WebError::BundleInvalid(
                "bundle content type differs from manifest asset",
            ));
        }
        if self.compression_manifest.manifest.plaintext_root != asset.root_hash
            || self.compression_manifest.manifest.decompressed_size != asset.size
        {
            return Err(WebError::BundleInvalid(
                "bundle plaintext root or size differs from manifest asset",
            ));
        }
        let blob = CompressedBlob {
            signed_manifest: self.compression_manifest.clone(),
            bytes: self.compressed_bytes.clone(),
        };
        let plaintext = blob
            .decompress(
                cached_manifest.manifest.site.verifying_key(),
                None,
                max_output,
            )
            .map_err(|_| WebError::BundleInvalid("bundle decompression failed"))?;
        if u64::try_from(plaintext.len()).map_err(|_| WebError::FrameTooLarge)? != asset.size {
            return Err(WebError::AssetHashMismatch);
        }
        Ok(plaintext)
    }

    /// Estimates E0 parcel count, wire bytes, and download time before fetching.
    ///
    /// # Errors
    ///
    /// Returns encoding, budget, or rate configuration errors.
    pub fn estimate_e0_download(
        &self,
        link_rate_bps: u64,
        budget: E0ParcelBudget,
    ) -> Result<DownloadEstimate, WebError> {
        if link_rate_bps == 0 {
            return Err(WebError::InvalidConfig("E0 link rate must be non-zero"));
        }
        let encoded = self.encode()?;
        let payload_bytes = u64::try_from(encoded.len())
            .map_err(|_| WebError::InvalidConfig("bundle length overflow"))?;
        let max_payload = u64::try_from(E0_MAX_PAYLOAD)
            .map_err(|_| WebError::InvalidConfig("E0 payload limit overflow"))?;
        let parcel_count_u64 = payload_bytes.div_ceil(max_payload);
        let parcel_count =
            usize::try_from(parcel_count_u64).map_err(|_| WebError::FrameTooLarge)?;
        if parcel_count > budget.max_parcels {
            return Err(WebError::FrameTooLarge);
        }
        let overhead_bytes = parcel_count_u64
            .checked_mul(
                u64::try_from(E0_PARCEL_OVERHEAD)
                    .map_err(|_| WebError::InvalidConfig("E0 overhead overflow"))?,
            )
            .ok_or(WebError::FrameTooLarge)?;
        let total_wire_bytes = payload_bytes
            .checked_add(overhead_bytes)
            .ok_or(WebError::FrameTooLarge)?;
        if total_wire_bytes > budget.max_total_bytes {
            return Err(WebError::FrameTooLarge);
        }
        let bits = u128::from(total_wire_bytes)
            .checked_mul(8)
            .and_then(|value| value.checked_mul(1_000))
            .ok_or(WebError::InvalidConfig("E0 estimate overflow"))?;
        let rate = u128::from(link_rate_bps);
        let estimated_ms_u128 = bits.div_ceil(rate);
        let estimated_ms = u64::try_from(estimated_ms_u128).unwrap_or(u64::MAX);
        Ok(DownloadEstimate {
            bundle_bytes: payload_bytes,
            parcel_count,
            overhead_bytes,
            total_wire_bytes,
            link_rate_bps,
            estimated_ms,
        })
    }

    /// Plans E0 parcel chunks for the encoded bundle.
    ///
    /// # Errors
    ///
    /// Returns encoding, budget, or rate configuration errors.
    pub fn plan_e0_parcels(
        &self,
        link_rate_bps: u64,
        budget: E0ParcelBudget,
    ) -> Result<E0BundlePlan, WebError> {
        let estimate = self.estimate_e0_download(link_rate_bps, budget)?;
        let encoded = self.encode()?;
        let mut chunks = Vec::with_capacity(estimate.parcel_count);
        for chunk in encoded.chunks(E0_MAX_PAYLOAD) {
            chunks.push(chunk.to_vec());
        }
        Ok(E0BundlePlan {
            encoded_bundle: encoded,
            estimate,
            chunks,
        })
    }

    /// Encodes the bundle canonically as CBOR.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, WebError> {
        if self.compressed_bytes.len() > MAX_BUNDLE_COMPRESSED_BYTES {
            return Err(WebError::InvalidEncoding("bundle payload too large"));
        }
        validate_site_path(&self.path)
            .map_err(|_| WebError::InvalidEncoding("bundle path invalid"))?;
        let manifest_json = self
            .compression_manifest
            .encode()
            .map_err(|_| WebError::InvalidEncoding("compression manifest encode failed"))?;
        let mut writer = CborWriter::new();
        writer.map(6)?;
        writer.text("compressed_bytes")?;
        writer.bytes(&self.compressed_bytes)?;
        writer.text("content_type")?;
        writer.text(&self.content_type)?;
        writer.text("manifest_digest")?;
        writer.bytes(&self.manifest_digest)?;
        writer.text("path")?;
        writer.text(&self.path)?;
        writer.text("signed_compression_manifest")?;
        writer.bytes(&manifest_json)?;
        writer.text("site")?;
        writer.text(&self.site.identifier())?;
        let bytes = writer.finish();
        if bytes.len() > MAX_SITE_BUNDLE_BYTES {
            return Err(WebError::InvalidEncoding("site bundle too large"));
        }
        Ok(bytes)
    }

    /// Decodes a canonical CBOR site bundle strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or schema errors for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, WebError> {
        if bytes.len() > MAX_SITE_BUNDLE_BYTES {
            return Err(WebError::InvalidEncoding("site bundle too large"));
        }
        let mut reader = CborReader::new(bytes);
        if reader.map()? != 6 {
            return Err(WebError::InvalidEncoding(
                "site bundle map must have 6 fields",
            ));
        }
        reader.expect_key("compressed_bytes")?;
        let compressed_bytes = reader.bytes()?;
        if compressed_bytes.len() > MAX_BUNDLE_COMPRESSED_BYTES {
            return Err(WebError::InvalidEncoding("bundle payload too large"));
        }
        reader.expect_key("content_type")?;
        let content_type = reader.text()?;
        if content_type.is_empty() || content_type.len() > 255 {
            return Err(WebError::InvalidEncoding(
                "bundle content type length invalid",
            ));
        }
        reader.expect_key("manifest_digest")?;
        let digest_bytes = reader.bytes()?;
        let manifest_digest: [u8; 48] = digest_bytes
            .try_into()
            .map_err(|_| WebError::InvalidEncoding("bundle manifest digest must be 48 bytes"))?;
        reader.expect_key("path")?;
        let path = reader.text()?;
        validate_site_path(&path).map_err(|_| WebError::InvalidEncoding("bundle path invalid"))?;
        reader.expect_key("signed_compression_manifest")?;
        let manifest_json = reader.bytes()?;
        let compression_manifest = SignedCompressionManifest::decode(&manifest_json)
            .map_err(|_| WebError::InvalidEncoding("compression manifest invalid"))?;
        reader.expect_key("site")?;
        let site_text = reader.text()?;
        let site = SiteId::parse(&site_text)
            .map_err(|_| WebError::InvalidEncoding("bundle site identifier invalid"))?;
        reader.leave_container();
        reader.finish()?;
        let bundle = Self {
            site,
            manifest_digest,
            path,
            content_type,
            compression_manifest,
            compressed_bytes,
        };
        if bundle.encode()? != bytes {
            return Err(WebError::InvalidEncoding(
                "site bundle CBOR is not canonical",
            ));
        }
        Ok(bundle)
    }
}

/// E0 parcel planning budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct E0ParcelBudget {
    /// Maximum parcels allowed for one page bundle.
    pub max_parcels: usize,
    /// Maximum total wire bytes (payload + parcel overhead).
    pub max_total_bytes: u64,
}

impl E0ParcelBudget {
    /// Creates a validated E0 parcel budget.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidConfig`] for zero limits.
    pub const fn new(max_parcels: usize, max_total_bytes: u64) -> Result<Self, WebError> {
        if max_parcels == 0 || max_total_bytes == 0 {
            return Err(WebError::InvalidConfig(
                "E0 parcel budget limits must be non-zero",
            ));
        }
        Ok(Self {
            max_parcels,
            max_total_bytes,
        })
    }
}

/// Download-time estimate surfaced before the first byte is fetched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DownloadEstimate {
    /// Canonical encoded bundle payload bytes.
    pub bundle_bytes: u64,
    /// Number of E0 parcels required.
    pub parcel_count: usize,
    /// Total E0 parcel overhead bytes.
    pub overhead_bytes: u64,
    /// Total wire bytes (payload + overhead).
    pub total_wire_bytes: u64,
    /// Link rate used for the estimate.
    pub link_rate_bps: u64,
    /// Estimated download time in milliseconds.
    pub estimated_ms: u64,
}

/// Planned E0 parcel chunks for one site bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct E0BundlePlan {
    /// Canonical encoded bundle bytes.
    pub encoded_bundle: Vec<u8>,
    /// Download-time estimate.
    pub estimate: DownloadEstimate,
    /// Parcel payload chunks, each at most `E0_MAX_PAYLOAD`.
    pub chunks: Vec<Vec<u8>>,
}
