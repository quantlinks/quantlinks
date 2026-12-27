// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed CBOR site manifests with SHA-384 Merkle asset references.

use alloc::collections::BTreeSet;
use alloc::string::String;
use alloc::vec::Vec;
use std::sync::{Mutex, OnceLock};

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};

use crate::cbor::{CborReader, CborWriter};
use crate::error::WebError;
use crate::url::{SiteId, validate_site_path};

/// Manifest schema version.
pub const SITE_MANIFEST_VERSION: u8 = 1;
/// Maximum canonical manifest bytes accepted from untrusted input.
pub const MAX_MANIFEST_BYTES: usize = 1_048_576;
/// Maximum assets in one site manifest.
pub const MAX_SITE_ASSETS: usize = 4_096;
/// Maximum codec metadata entries in one site manifest.
pub const MAX_CODECS: usize = 256;
/// Maximum dynamic table declarations in one site manifest.
pub const MAX_TABLES: usize = 256;
/// Domain separator for manifest signatures.
const MANIFEST_DOMAIN: &[u8] = b"quantlinks.web.manifest.v1";
/// Maximum verified manifest digests retained in the process cache.
const VERIFIED_CACHE_CAPACITY: usize = 1024;
/// Content-addressed cache of manifests whose ML-DSA signature verified.
static VERIFIED_MANIFESTS: OnceLock<Mutex<BTreeSet<[u8; 48]>>> = OnceLock::new();

/// Returns whether an exact canonical manifest encoding was already verified.
fn verified_cache_contains(digest: &[u8; 48]) -> bool {
    VERIFIED_MANIFESTS
        .get()
        .and_then(|cache| cache.lock().ok().map(|guard| guard.contains(digest)))
        .unwrap_or(false)
}

/// Records a successfully verified canonical manifest digest.
fn verified_cache_insert(digest: [u8; 48]) {
    let cache = VERIFIED_MANIFESTS.get_or_init(|| Mutex::new(BTreeSet::new()));
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= VERIFIED_CACHE_CAPACITY {
            guard.clear();
        }
        let _inserted = guard.insert(digest);
    }
}

/// Codec metadata kind.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteCodecKind {
    /// Audio codec.
    Audio,
    /// Video codec.
    Video,
    /// Text/script codec.
    Text,
}

impl SiteCodecKind {
    /// Returns the CBOR text tag.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Audio => "audio",
            Self::Video => "video",
            Self::Text => "text",
        }
    }

    /// Parses a CBOR text tag strictly.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for unknown tags.
    pub fn parse(text: &str) -> Result<Self, WebError> {
        match text {
            "audio" => Ok(Self::Audio),
            "video" => Ok(Self::Video),
            "text" => Ok(Self::Text),
            _ => Err(WebError::ManifestInvalid("unknown codec kind")),
        }
    }
}

/// SHA-384 Merkle asset reference in a site manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteAsset {
    /// Absolute site path beginning with `/`.
    pub path: String,
    /// SHA-384 Merkle root of the plaintext asset.
    pub root_hash: [u8; 48],
    /// Plaintext asset size in bytes.
    pub size: u64,
    /// MIME content type.
    pub content_type: String,
    /// Whether the publisher prefers a brotli text bundle.
    pub brotli_preferred: bool,
}

impl SiteAsset {
    /// Creates a validated asset reference.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for invalid paths/content types.
    pub fn new(
        path: &str,
        root_hash: [u8; 48],
        size: u64,
        content_type: &str,
        brotli_preferred: bool,
    ) -> Result<Self, WebError> {
        let asset = Self {
            path: String::from(path),
            root_hash,
            size,
            content_type: String::from(content_type),
            brotli_preferred,
        };
        asset.validate()?;
        Ok(asset)
    }

    /// Validates asset path, content type, and hash shape.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for malformed fields.
    pub fn validate(&self) -> Result<(), WebError> {
        validate_site_path(&self.path)
            .map_err(|_| WebError::ManifestInvalid("asset path is invalid"))?;
        if self.content_type.is_empty() || self.content_type.len() > 255 {
            return Err(WebError::ManifestInvalid(
                "asset content type must be 1-255 bytes",
            ));
        }
        if self
            .content_type
            .chars()
            .any(|ch| ch.is_control() || ch == '\r' || ch == '\n')
        {
            return Err(WebError::ManifestInvalid(
                "asset content type contains control characters",
            ));
        }
        Ok(())
    }

    /// Writes this asset as a canonical CBOR map.
    fn encode(&self, writer: &mut CborWriter) -> Result<(), WebError> {
        writer.map(5)?;
        writer.text("brotli_preferred")?;
        writer.bool(self.brotli_preferred);
        writer.text("content_type")?;
        writer.text(&self.content_type)?;
        writer.text("path")?;
        writer.text(&self.path)?;
        writer.text("root_hash")?;
        writer.bytes(&self.root_hash)?;
        writer.text("size")?;
        writer.uint(self.size);
        Ok(())
    }

    /// Reads an asset from a canonical CBOR map.
    fn decode(reader: &mut CborReader<'_>) -> Result<Self, WebError> {
        if reader.map()? != 5 {
            return Err(WebError::ManifestInvalid("asset map must have 5 fields"));
        }
        reader.expect_key("brotli_preferred")?;
        let brotli_preferred = reader.bool()?;
        reader.expect_key("content_type")?;
        let content_type = reader.text()?;
        reader.expect_key("path")?;
        let path = reader.text()?;
        reader.expect_key("root_hash")?;
        let root_bytes = reader.bytes()?;
        let root_hash: [u8; 48] = root_bytes
            .try_into()
            .map_err(|_| WebError::ManifestInvalid("asset root hash must be 48 bytes"))?;
        reader.expect_key("size")?;
        let size = reader.uint()?;
        reader.leave_container();
        Self::new(&path, root_hash, size, &content_type, brotli_preferred)
    }
}

/// Codec metadata entry in a site manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodecMetadata {
    /// Codec identifier (for example `opus`, `av1`, `vp9`).
    pub name: String,
    /// MIME type or codec media type.
    pub mime_type: String,
    /// Audio/video/text kind.
    pub kind: SiteCodecKind,
}

impl CodecMetadata {
    /// Creates validated codec metadata.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for empty fields.
    pub fn new(name: &str, mime_type: &str, kind: SiteCodecKind) -> Result<Self, WebError> {
        let metadata = Self {
            name: String::from(name),
            mime_type: String::from(mime_type),
            kind,
        };
        metadata.validate()?;
        Ok(metadata)
    }

    /// Validates codec metadata fields.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for empty/oversized fields.
    pub const fn validate(&self) -> Result<(), WebError> {
        if self.name.is_empty() || self.name.len() > 64 {
            return Err(WebError::ManifestInvalid("codec name length invalid"));
        }
        if self.mime_type.is_empty() || self.mime_type.len() > 255 {
            return Err(WebError::ManifestInvalid("codec mime type length invalid"));
        }
        Ok(())
    }

    /// Writes codec metadata as a canonical CBOR map.
    fn encode(&self, writer: &mut CborWriter) -> Result<(), WebError> {
        writer.map(3)?;
        writer.text("kind")?;
        writer.text(self.kind.as_str())?;
        writer.text("mime_type")?;
        writer.text(&self.mime_type)?;
        writer.text("name")?;
        writer.text(&self.name)?;
        Ok(())
    }

    /// Reads codec metadata from a canonical CBOR map.
    fn decode(reader: &mut CborReader<'_>) -> Result<Self, WebError> {
        if reader.map()? != 3 {
            return Err(WebError::ManifestInvalid("codec map must have 3 fields"));
        }
        reader.expect_key("kind")?;
        let kind_text = reader.text()?;
        let kind = SiteCodecKind::parse(&kind_text)?;
        reader.expect_key("mime_type")?;
        let mime_type = reader.text()?;
        reader.expect_key("name")?;
        let name = reader.text()?;
        reader.leave_container();
        Self::new(&name, &mime_type, kind)
    }
}

/// Dynamic table declaration gated by UCAN write policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSpec {
    /// Table name.
    pub name: String,
    /// Site path prefix for table writes (for example `/tables/guestbook`).
    pub path: String,
    /// Ordered column names.
    pub columns: Vec<String>,
}

impl TableSpec {
    /// Creates a validated dynamic table declaration.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for malformed names, paths, or columns.
    pub fn new(name: &str, path: &str, columns: Vec<String>) -> Result<Self, WebError> {
        let spec = Self {
            name: String::from(name),
            path: String::from(path),
            columns,
        };
        spec.validate()?;
        Ok(spec)
    }

    /// Validates table name, path, and columns.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for malformed fields.
    pub fn validate(&self) -> Result<(), WebError> {
        if self.name.is_empty() || self.name.len() > 64 {
            return Err(WebError::ManifestInvalid("table name length invalid"));
        }
        validate_site_path(&self.path)
            .map_err(|_| WebError::ManifestInvalid("table path is invalid"))?;
        if self.columns.is_empty() || self.columns.len() > 64 {
            return Err(WebError::ManifestInvalid("table column count must be 1-64"));
        }
        let mut seen = BTreeSet::new();
        for column in &self.columns {
            if column.is_empty() || column.len() > 64 {
                return Err(WebError::ManifestInvalid("table column length invalid"));
            }
            if !seen.insert(column.as_str()) {
                return Err(WebError::ManifestInvalid("duplicate table column"));
            }
        }
        Ok(())
    }

    /// Writes table spec as a canonical CBOR map.
    fn encode(&self, writer: &mut CborWriter) -> Result<(), WebError> {
        writer.map(3)?;
        writer.text("columns")?;
        writer.array(self.columns.len())?;
        for column in &self.columns {
            writer.text(column)?;
        }
        writer.text("name")?;
        writer.text(&self.name)?;
        writer.text("path")?;
        writer.text(&self.path)?;
        Ok(())
    }

    /// Reads table spec from a canonical CBOR map.
    fn decode(reader: &mut CborReader<'_>) -> Result<Self, WebError> {
        if reader.map()? != 3 {
            return Err(WebError::ManifestInvalid("table map must have 3 fields"));
        }
        reader.expect_key("columns")?;
        let count = reader.array()?;
        if count > 64 {
            return Err(WebError::ManifestInvalid("too many table columns"));
        }
        let mut columns = Vec::with_capacity(count);
        for _ in 0..count {
            columns.push(reader.text()?);
        }
        reader.leave_container();
        reader.expect_key("name")?;
        let name = reader.text()?;
        reader.expect_key("path")?;
        let path = reader.text()?;
        reader.leave_container();
        Self::new(&name, &path, columns)
    }
}

/// Signed site manifest payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteManifest {
    /// Schema version (must be 1).
    pub version: u8,
    /// Site publisher/signing principal.
    pub site: DidKey,
    /// Resource owner for write-path UCAN delegations (`sub = owner`).
    pub owner: DidKey,
    /// SHA-384 Merkle asset references.
    pub assets: Vec<SiteAsset>,
    /// Codec metadata entries.
    pub codecs: Vec<CodecMetadata>,
    /// Dynamic table declarations.
    pub tables: Vec<TableSpec>,
}

impl SiteManifest {
    /// Creates a validated v1 site manifest.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for invalid fields or duplicates.
    pub fn new(
        site: DidKey,
        owner: DidKey,
        assets: Vec<SiteAsset>,
        codecs: Vec<CodecMetadata>,
        tables: Vec<TableSpec>,
    ) -> Result<Self, WebError> {
        let manifest = Self {
            version: SITE_MANIFEST_VERSION,
            site,
            owner,
            assets,
            codecs,
            tables,
        };
        manifest.validate()?;
        Ok(manifest)
    }

    /// Validates schema version, uniqueness, and field bounds.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] when invalid.
    pub fn validate(&self) -> Result<(), WebError> {
        if self.version != SITE_MANIFEST_VERSION {
            return Err(WebError::ManifestInvalid("unsupported manifest version"));
        }
        if self.assets.is_empty() || self.assets.len() > MAX_SITE_ASSETS {
            return Err(WebError::ManifestInvalid(
                "manifest must contain 1-4096 assets",
            ));
        }
        if self.codecs.len() > MAX_CODECS {
            return Err(WebError::ManifestInvalid("too many codec entries"));
        }
        if self.tables.len() > MAX_TABLES {
            return Err(WebError::ManifestInvalid("too many dynamic tables"));
        }
        let mut asset_paths = BTreeSet::new();
        for asset in &self.assets {
            asset.validate()?;
            if !asset_paths.insert(asset.path.as_str()) {
                return Err(WebError::ManifestInvalid("duplicate asset path"));
            }
        }
        let mut codec_names = BTreeSet::new();
        for codec in &self.codecs {
            codec.validate()?;
            if !codec_names.insert(codec.name.as_str()) {
                return Err(WebError::ManifestInvalid("duplicate codec name"));
            }
        }
        let mut table_names = BTreeSet::new();
        let mut table_paths = BTreeSet::new();
        for table in &self.tables {
            table.validate()?;
            if !table_names.insert(table.name.as_str()) {
                return Err(WebError::ManifestInvalid("duplicate table name"));
            }
            if !table_paths.insert(table.path.as_str()) {
                return Err(WebError::ManifestInvalid("duplicate table path"));
            }
        }
        Ok(())
    }

    /// Encodes this manifest canonically as CBOR.
    ///
    /// # Errors
    ///
    /// Returns an encoding error if a field exceeds limits.
    pub fn encode_canonical(&self) -> Result<Vec<u8>, WebError> {
        self.validate()?;
        self.encode_canonical_validated()
    }

    /// Encodes an already-validated manifest canonically as CBOR.
    fn encode_canonical_validated(&self) -> Result<Vec<u8>, WebError> {
        let mut writer = CborWriter::new();
        writer.map(6)?;
        writer.text("assets")?;
        writer.array(self.assets.len())?;
        for asset in &self.assets {
            asset.encode(&mut writer)?;
        }
        writer.text("codecs")?;
        writer.array(self.codecs.len())?;
        for codec in &self.codecs {
            codec.encode(&mut writer)?;
        }
        writer.text("owner")?;
        writer.text(&self.owner.to_did_string())?;
        writer.text("site")?;
        writer.text(&self.site.to_did_string())?;
        writer.text("tables")?;
        writer.array(self.tables.len())?;
        for table in &self.tables {
            table.encode(&mut writer)?;
        }
        writer.text("version")?;
        writer.uint(u64::from(self.version));
        let bytes = writer.finish();
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(WebError::ManifestInvalid("manifest exceeds size limit"));
        }
        Ok(bytes)
    }

    /// Decodes a canonical CBOR manifest strictly.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] or [`WebError::InvalidEncoding`].
    pub fn decode_canonical(bytes: &[u8]) -> Result<Self, WebError> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(WebError::ManifestInvalid("manifest exceeds size limit"));
        }
        let mut reader = CborReader::new(bytes);
        if reader.map()? != 6 {
            return Err(WebError::ManifestInvalid("manifest map must have 6 fields"));
        }
        reader.expect_key("assets")?;
        let asset_count = reader.array()?;
        if asset_count == 0 || asset_count > MAX_SITE_ASSETS {
            return Err(WebError::ManifestInvalid("asset count out of bounds"));
        }
        let mut assets = Vec::with_capacity(asset_count);
        for _ in 0..asset_count {
            assets.push(SiteAsset::decode(&mut reader)?);
        }
        reader.leave_container();
        reader.expect_key("codecs")?;
        let codec_count = reader.array()?;
        if codec_count > MAX_CODECS {
            return Err(WebError::ManifestInvalid("codec count out of bounds"));
        }
        let mut codecs = Vec::with_capacity(codec_count);
        for _ in 0..codec_count {
            codecs.push(CodecMetadata::decode(&mut reader)?);
        }
        reader.leave_container();
        reader.expect_key("owner")?;
        let owner_text = reader.text()?;
        let owner = DidKey::parse(&owner_text)
            .map_err(|_| WebError::ManifestInvalid("invalid owner did:key"))?;
        reader.expect_key("site")?;
        let site_text = reader.text()?;
        let site = DidKey::parse(&site_text)
            .map_err(|_| WebError::ManifestInvalid("invalid site did:key"))?;
        reader.expect_key("tables")?;
        let table_count = reader.array()?;
        if table_count > MAX_TABLES {
            return Err(WebError::ManifestInvalid("table count out of bounds"));
        }
        let mut tables = Vec::with_capacity(table_count);
        for _ in 0..table_count {
            tables.push(TableSpec::decode(&mut reader)?);
        }
        reader.leave_container();
        reader.expect_key("version")?;
        let version = u8::try_from(reader.uint()?)
            .map_err(|_| WebError::ManifestInvalid("manifest version overflow"))?;
        reader.leave_container();
        reader.finish()?;
        if version != SITE_MANIFEST_VERSION {
            return Err(WebError::ManifestInvalid("unsupported manifest version"));
        }
        let manifest = Self {
            version,
            site,
            owner,
            assets,
            codecs,
            tables,
        };
        manifest.validate()?;
        if manifest.encode_canonical_validated()? != bytes {
            return Err(WebError::InvalidEncoding("manifest CBOR is not canonical"));
        }
        Ok(manifest)
    }

    /// Finds an asset by exact path.
    #[must_use]
    pub fn asset(&self, path: &str) -> Option<&SiteAsset> {
        self.assets.iter().find(|asset| asset.path == path)
    }

    /// Finds a dynamic table declaration by name.
    #[must_use]
    pub fn table(&self, name: &str) -> Option<&TableSpec> {
        self.tables.iter().find(|table| table.name == name)
    }

    /// Builds the domain-separated signing payload from canonical bytes.
    fn signing_payload_from_canonical(manifest_bytes: &[u8]) -> Vec<u8> {
        let mut payload =
            Vec::with_capacity(MANIFEST_DOMAIN.len().saturating_add(manifest_bytes.len()));
        payload.extend_from_slice(MANIFEST_DOMAIN);
        payload.extend_from_slice(manifest_bytes);
        payload
    }
}

/// ML-DSA-87-signed CBOR site manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedSiteManifest {
    /// Signed manifest payload.
    pub manifest: SiteManifest,
    /// ML-DSA-87 signature over domain || canonical manifest CBOR.
    pub signature: Vec<u8>,
}

impl SignedSiteManifest {
    /// Signs a site manifest with the site publisher key.
    ///
    /// # Errors
    ///
    /// Returns an error when the key does not match `manifest.site` or signing fails.
    pub fn sign(manifest: SiteManifest, key: &SignatureKeyPair) -> Result<Self, WebError> {
        manifest.validate()?;
        let signer = DidKey::from_verifying_key(key.public_key().clone());
        if signer != manifest.site {
            return Err(WebError::ManifestInvalid(
                "manifest signing key does not match site did:key",
            ));
        }
        let manifest_bytes = manifest.encode_canonical_validated()?;
        let payload = SiteManifest::signing_payload_from_canonical(&manifest_bytes);
        let signature =
            sign(key.secret_key(), &payload).map_err(|_| WebError::ManifestSignatureInvalid)?;
        Ok(Self {
            manifest,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Encodes the signed envelope and returns its canonical manifest bytes.
    fn encode_parts_unchecked(&self) -> Result<(Vec<u8>, Vec<u8>), WebError> {
        let manifest_bytes = self.manifest.encode_canonical_validated()?;
        let mut header = CborWriter::new();
        header.map(2)?;
        header.text("manifest")?;
        let mut out = header.finish();
        out.extend_from_slice(&manifest_bytes);
        let mut suffix = CborWriter::new();
        suffix.text("signature")?;
        suffix.bytes(&self.signature)?;
        out.extend_from_slice(&suffix.finish());
        if out.len() > MAX_MANIFEST_BYTES.saturating_add(16_384) {
            return Err(WebError::ManifestInvalid(
                "signed manifest exceeds size limit",
            ));
        }
        Ok((out, manifest_bytes))
    }

    /// Verifies the ML-DSA-87 signature over the canonical manifest bytes.
    fn verify_manifest_bytes(&self, manifest_bytes: &[u8]) -> Result<(), WebError> {
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| WebError::ManifestSignatureInvalid)?;
        let payload = SiteManifest::signing_payload_from_canonical(manifest_bytes);
        verify(self.manifest.site.verifying_key(), &payload, &signature)
            .map_err(|_| WebError::ManifestSignatureInvalid)
    }

    /// Verifies schema and signature, returning canonical encoded bytes and digest.
    ///
    /// # Errors
    ///
    /// Returns schema, encoding, or signature verification errors.
    pub fn verify_and_encode(&self) -> Result<(Vec<u8>, [u8; 48]), WebError> {
        self.manifest.validate()?;
        let (encoded, manifest_bytes) = self.encode_parts_unchecked()?;
        let digest =
            sha384(&encoded).map_err(|_| WebError::InvalidEncoding("manifest digest failed"))?;
        if !verified_cache_contains(&digest) {
            self.verify_manifest_bytes(&manifest_bytes)?;
            verified_cache_insert(digest);
        }
        Ok((encoded, digest))
    }

    /// Verifies schema and signature, returning the canonical manifest digest.
    ///
    /// # Errors
    ///
    /// Returns schema, encoding, or signature verification errors.
    pub fn verify_and_digest(&self) -> Result<[u8; 48], WebError> {
        let (_encoded, digest) = self.verify_and_encode()?;
        Ok(digest)
    }

    /// Verifies the manifest schema and ML-DSA-87 signature.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestSignatureInvalid`] on signature failure.
    pub fn verify(&self) -> Result<(), WebError> {
        let _digest = self.verify_and_digest()?;
        Ok(())
    }

    /// Encodes the signed manifest canonically as CBOR.
    ///
    /// # Errors
    ///
    /// Returns an encoding error when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, WebError> {
        self.manifest.validate()?;
        let (encoded, _manifest_bytes) = self.encode_parts_unchecked()?;
        Ok(encoded)
    }

    /// Decodes and verifies a canonical CBOR signed manifest.
    ///
    /// # Errors
    ///
    /// Returns encoding, schema, or signature errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, WebError> {
        if bytes.len() > MAX_MANIFEST_BYTES.saturating_add(16_384) {
            return Err(WebError::ManifestInvalid("signed manifest too large"));
        }
        let mut reader = CborReader::new(bytes);
        if reader.map()? != 2 {
            return Err(WebError::ManifestInvalid(
                "signed manifest map must have 2 fields",
            ));
        }
        reader.expect_key("manifest")?;
        let manifest = SiteManifest::decode_canonical_from_reader(&mut reader)?;
        reader.expect_key("signature")?;
        let signature = reader.bytes()?;
        reader.leave_container();
        reader.finish()?;
        let signed = Self {
            manifest,
            signature,
        };
        let (encoded, manifest_bytes) = signed.encode_parts_unchecked()?;
        signed.verify_manifest_bytes(&manifest_bytes)?;
        if encoded != bytes {
            return Err(WebError::InvalidEncoding(
                "signed manifest CBOR is not canonical",
            ));
        }
        if let Ok(digest) = sha384(bytes) {
            verified_cache_insert(digest);
        }
        Ok(signed)
    }

    /// Computes the SHA-384 digest of the canonical signed manifest bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding or hashing errors.
    pub fn digest(&self) -> Result<[u8; 48], WebError> {
        self.manifest.validate()?;
        let (encoded, _manifest_bytes) = self.encode_parts_unchecked()?;
        sha384(&encoded).map_err(|_| WebError::InvalidEncoding("manifest digest failed"))
    }

    /// Verifies the manifest and checks it matches a site identifier,
    /// returning the canonical manifest digest.
    ///
    /// # Errors
    ///
    /// Returns signature, schema, encoding, or [`WebError::ManifestMismatch`] errors.
    pub fn verify_matches_site(&self, site: &SiteId) -> Result<[u8; 48], WebError> {
        let digest = self.verify_and_digest()?;
        match site {
            SiteId::Did(did) => {
                if &self.manifest.site == did {
                    Ok(digest)
                } else {
                    Err(WebError::ManifestMismatch("site did:key differs"))
                }
            }
            SiteId::Hash(hash) => {
                if digest == *hash {
                    Ok(digest)
                } else {
                    Err(WebError::ManifestMismatch("site content hash differs"))
                }
            }
        }
    }

    /// Verifies that this manifest matches a requested site identifier.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestMismatch`] when the DID or content hash differs.
    pub fn matches_site(&self, site: &SiteId) -> Result<(), WebError> {
        let _digest = self.verify_matches_site(site)?;
        Ok(())
    }
}

impl SiteManifest {
    /// Decodes a manifest map from an already-open reader (used inside the signed envelope).
    fn decode_canonical_from_reader(reader: &mut CborReader<'_>) -> Result<Self, WebError> {
        if reader.map()? != 6 {
            return Err(WebError::ManifestInvalid("manifest map must have 6 fields"));
        }
        reader.expect_key("assets")?;
        let asset_count = reader.array()?;
        if asset_count == 0 || asset_count > MAX_SITE_ASSETS {
            return Err(WebError::ManifestInvalid("asset count out of bounds"));
        }
        let mut assets = Vec::with_capacity(asset_count);
        for _ in 0..asset_count {
            assets.push(SiteAsset::decode(reader)?);
        }
        reader.leave_container();
        reader.expect_key("codecs")?;
        let codec_count = reader.array()?;
        if codec_count > MAX_CODECS {
            return Err(WebError::ManifestInvalid("codec count out of bounds"));
        }
        let mut codecs = Vec::with_capacity(codec_count);
        for _ in 0..codec_count {
            codecs.push(CodecMetadata::decode(reader)?);
        }
        reader.leave_container();
        reader.expect_key("owner")?;
        let owner_text = reader.text()?;
        let owner = DidKey::parse(&owner_text)
            .map_err(|_| WebError::ManifestInvalid("invalid owner did:key"))?;
        reader.expect_key("site")?;
        let site_text = reader.text()?;
        let site = DidKey::parse(&site_text)
            .map_err(|_| WebError::ManifestInvalid("invalid site did:key"))?;
        reader.expect_key("tables")?;
        let table_count = reader.array()?;
        if table_count > MAX_TABLES {
            return Err(WebError::ManifestInvalid("table count out of bounds"));
        }
        let mut tables = Vec::with_capacity(table_count);
        for _ in 0..table_count {
            tables.push(TableSpec::decode(reader)?);
        }
        reader.leave_container();
        reader.expect_key("version")?;
        let version = u8::try_from(reader.uint()?)
            .map_err(|_| WebError::ManifestInvalid("manifest version overflow"))?;
        reader.leave_container();
        if version != SITE_MANIFEST_VERSION {
            return Err(WebError::ManifestInvalid("unsupported manifest version"));
        }
        let manifest = Self {
            version,
            site,
            owner,
            assets,
            codecs,
            tables,
        };
        manifest.validate()?;
        Ok(manifest)
    }
}
