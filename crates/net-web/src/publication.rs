// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed site publication records and the `p2p://site/`, `p2p://share/`,
//! and `p2p://contact` link formats.
//!
//! A publication binds a stable site identifier to one revision of a
//! [`SignedSiteManifest`]. The identifier derives from the publisher key and
//! a random nonce, so it survives republication. The sequence number only
//! grows, which lets viewers reject rollback.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    reason = "lengths are bounded by the constants in this module before any arithmetic"
)]

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use net_blobs::MerkleTree;
use net_crypto::hash::sha384;
use net_crypto::{Signature, SignatureKeyPair, VerifyingKey, sign, verify};

use crate::cbor::{CborReader, CborWriter};
use crate::error::WebError;
use crate::hex;
use crate::manifest::{SignedSiteManifest, SiteAsset, SiteManifest};
use crate::url::validate_site_path;

/// Publication record schema version.
pub const PUBLICATION_VERSION: u8 = 1;
/// Maximum records in one signed publication set.
pub const MAX_PUBLICATIONS: usize = 32;
/// Maximum encoded bytes of one publication record body.
pub const MAX_PUBLICATION_BYTES: usize = 4_096;
/// Maximum encoded bytes of a signed publication set.
pub const MAX_PUBLICATION_SET_BYTES: usize = 512 * 1024;
/// Maximum title bytes.
pub const MAX_TITLE_BYTES: usize = 128;
/// Maximum description bytes.
pub const MAX_DESCRIPTION_BYTES: usize = 512;
/// Maximum assets in a published site.
pub const MAX_PUBLISHED_ASSETS: usize = 512;
/// Maximum bytes of one published asset path.
pub const MAX_PUBLISHED_PATH_BYTES: usize = 512;
/// Maximum directory depth of a published asset path.
pub const MAX_PUBLISHED_DEPTH: usize = 16;
/// Maximum bytes of one published asset.
pub const MAX_PUBLISHED_ASSET_BYTES: u64 = 8 * 1024 * 1024;
/// Maximum total bytes of a published site.
pub const MAX_PUBLISHED_SITE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum encoded bytes of a published manifest.
pub const MAX_PUBLISHED_MANIFEST_BYTES: usize = 512 * 1024;
/// Maximum bytes of a link accepted by [`Link::parse`].
pub const MAX_LINK_BYTES: usize = 8_192;
/// Length of a share capability token in bytes.
pub const SHARE_TOKEN_LEN: usize = 32;

const ID_DOMAIN: &[u8] = b"quantlinks.web.publication-id.v1\0";
const SIGN_DOMAIN: &[u8] = b"quantlinks.web.publication.v1\0";
/// Matches the mesh endpoint derivation so a bare link names its publisher.
const ENDPOINT_DOMAIN: &[u8] = b"quantlinks.mesh.endpoint.v1";

fn hash(parts: &[&[u8]]) -> Result<[u8; 48], WebError> {
    let mut input = Vec::new();
    for part in parts {
        input.extend_from_slice(part);
    }
    sha384(&input).map_err(|_| WebError::InvalidEncoding("publication digest failed"))
}

fn fixed<const N: usize>(bytes: &[u8], what: &'static str) -> Result<[u8; N], WebError> {
    bytes
        .try_into()
        .map_err(|_| WebError::InvalidEncoding(what))
}

fn prefix16(digest: &[u8; 48]) -> Result<[u8; 16], WebError> {
    fixed(digest.get(..16).unwrap_or_default(), "short digest")
}

fn strict_hex<const N: usize>(text: &str) -> Result<[u8; N], WebError> {
    if text.len() != N * 2
        || !text
            .bytes()
            .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
    {
        return Err(WebError::InvalidUrl("malformed identifier"));
    }
    fixed(&hex::decode(text)?, "malformed identifier")
}

/// Stable identifier of a published site.
///
/// The first 16 bytes are the publisher's mesh endpoint. The last 16 bytes
/// are a truncated SHA-384 over the publisher key and a random nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PublicationId([u8; 32]);

impl PublicationId {
    /// Derives the identifier from a publisher key and nonce.
    ///
    /// # Errors
    ///
    /// Returns an error when hashing fails.
    pub fn derive(public_key: &[u8], nonce: &[u8; 16]) -> Result<Self, WebError> {
        let endpoint = prefix16(&hash(&[ENDPOINT_DOMAIN, public_key])?)?;
        let unique = prefix16(&hash(&[ID_DOMAIN, nonce, public_key])?)?;
        let mut id = [0_u8; 32];
        for (slot, byte) in id.iter_mut().zip(endpoint.iter().chain(unique.iter())) {
            *slot = *byte;
        }
        Ok(Self(id))
    }

    /// Parses 64 lowercase hex characters.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::InvalidUrl`] for malformed input.
    pub fn parse(text: &str) -> Result<Self, WebError> {
        strict_hex::<32>(text).map(Self)
    }

    /// Returns the publisher endpoint as 32 lowercase hex characters.
    #[must_use]
    pub fn publisher(&self) -> String {
        hex::encode(self.0.get(..16).unwrap_or_default())
    }

    /// Returns the canonical `p2p://site/<id>/` address.
    #[must_use]
    pub fn address(&self) -> String {
        format!("p2p://site/{self}/")
    }
}

impl fmt::Display for PublicationId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&hex::encode(&self.0))
    }
}

/// Validates a path inside a published site.
///
/// Stricter than generic manifest paths: bounded length and depth, no empty
/// segments, and no `#`.
///
/// # Errors
///
/// Returns [`WebError::InvalidUrl`] for rejected paths.
pub fn validate_published_path(path: &str) -> Result<(), WebError> {
    validate_site_path(path)?;
    if path.len() > MAX_PUBLISHED_PATH_BYTES {
        return Err(WebError::InvalidUrl("path exceeds length limit"));
    }
    if path.contains('#') {
        return Err(WebError::InvalidUrl("path contains forbidden character"));
    }
    let rest = path.get(1..).unwrap_or_default();
    if rest.is_empty() {
        return Ok(());
    }
    let trimmed = rest.strip_suffix('/').unwrap_or(rest);
    let mut depth = 0_usize;
    for segment in trimmed.split('/') {
        depth += 1;
        if segment.is_empty() {
            return Err(WebError::InvalidUrl("path has an empty segment"));
        }
        if depth > MAX_PUBLISHED_DEPTH {
            return Err(WebError::InvalidUrl("path is nested too deeply"));
        }
    }
    Ok(())
}

/// Computes the SHA-384 Merkle root used for published assets.
///
/// # Errors
///
/// Returns a blob error when hashing fails.
pub fn asset_root(data: &[u8]) -> Result<[u8; 48], WebError> {
    Ok(MerkleTree::from_data(data)?.root_hash())
}

/// Verifies full asset bytes against a manifest entry.
///
/// # Errors
///
/// Returns [`WebError::AssetHashMismatch`] on any difference.
pub fn verify_asset(asset: &SiteAsset, data: &[u8]) -> Result<(), WebError> {
    if u64::try_from(data.len()).ok() != Some(asset.size) || asset_root(data)? != asset.root_hash {
        return Err(WebError::AssetHashMismatch);
    }
    Ok(())
}

/// Checks that a manifest fits the publication limits and returns its total
/// asset bytes.
///
/// # Errors
///
/// Returns [`WebError::ManifestInvalid`] when a limit is exceeded.
pub fn check_published_manifest(manifest: &SiteManifest) -> Result<u64, WebError> {
    if manifest.assets.len() > MAX_PUBLISHED_ASSETS {
        return Err(WebError::ManifestInvalid("too many assets"));
    }
    if !manifest.tables.is_empty() || !manifest.codecs.is_empty() {
        return Err(WebError::ManifestInvalid(
            "published sites carry static assets only",
        ));
    }
    let mut total = 0_u64;
    for asset in &manifest.assets {
        validate_published_path(&asset.path)
            .map_err(|_| WebError::ManifestInvalid("asset path is invalid"))?;
        if asset.path.ends_with('/') {
            return Err(WebError::ManifestInvalid("asset path names a directory"));
        }
        if !asset.content_type.is_ascii() {
            return Err(WebError::ManifestInvalid("asset content type is invalid"));
        }
        if asset.size > MAX_PUBLISHED_ASSET_BYTES {
            return Err(WebError::ManifestInvalid("asset exceeds size limit"));
        }
        total += asset.size;
        if total > MAX_PUBLISHED_SITE_BYTES {
            return Err(WebError::ManifestInvalid("site exceeds size limit"));
        }
    }
    Ok(total)
}

/// One revision of a published site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Publication {
    /// Random nonce chosen at first publication.
    pub nonce: [u8; 16],
    /// Revision counter, starting at 1.
    pub sequence: u64,
    /// Time of this revision in milliseconds.
    pub published_at_ms: u64,
    /// Whether this revision withdraws the site.
    pub withdrawn: bool,
    /// Display title.
    pub title: String,
    /// Short description.
    pub description: String,
    /// Path of the entry document.
    pub entry: String,
    /// SHA-384 digest of the encoded signed manifest.
    pub manifest: [u8; 48],
    /// Number of assets in the manifest.
    pub asset_count: u64,
    /// Total asset bytes in the manifest.
    pub total_bytes: u64,
}

fn check_text(text: &str, max: usize, required: bool) -> Result<(), WebError> {
    if (required && text.trim().is_empty())
        || text.len() > max
        || text.chars().any(char::is_control)
    {
        return Err(WebError::ManifestInvalid("publication text is invalid"));
    }
    Ok(())
}

impl Publication {
    /// Validates field bounds.
    ///
    /// # Errors
    ///
    /// Returns [`WebError::ManifestInvalid`] for invalid fields.
    pub fn validate(&self) -> Result<(), WebError> {
        if self.sequence == 0 {
            return Err(WebError::ManifestInvalid("publication sequence is zero"));
        }
        check_text(&self.title, MAX_TITLE_BYTES, true)?;
        check_text(&self.description, MAX_DESCRIPTION_BYTES, false)?;
        validate_published_path(&self.entry)
            .map_err(|_| WebError::ManifestInvalid("entry path is invalid"))?;
        if self.entry.ends_with('/') {
            return Err(WebError::ManifestInvalid("entry path names a directory"));
        }
        let max_assets = u64::try_from(MAX_PUBLISHED_ASSETS).unwrap_or(u64::MAX);
        if self.asset_count == 0
            || self.asset_count > max_assets
            || self.total_bytes > MAX_PUBLISHED_SITE_BYTES
        {
            return Err(WebError::ManifestInvalid("publication size is invalid"));
        }
        Ok(())
    }

    /// Encodes the record as canonical CBOR.
    ///
    /// # Errors
    ///
    /// Returns validation or encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, WebError> {
        self.validate()?;
        let mut writer = CborWriter::new();
        writer.map(11)?;
        writer.text("asset_count")?;
        writer.uint(self.asset_count);
        writer.text("description")?;
        writer.text(&self.description)?;
        writer.text("entry")?;
        writer.text(&self.entry)?;
        writer.text("manifest")?;
        writer.bytes(&self.manifest)?;
        writer.text("nonce")?;
        writer.bytes(&self.nonce)?;
        writer.text("published_at_ms")?;
        writer.uint(self.published_at_ms);
        writer.text("sequence")?;
        writer.uint(self.sequence);
        writer.text("title")?;
        writer.text(&self.title)?;
        writer.text("total_bytes")?;
        writer.uint(self.total_bytes);
        writer.text("version")?;
        writer.uint(u64::from(PUBLICATION_VERSION));
        writer.text("withdrawn")?;
        writer.bool(self.withdrawn);
        Ok(writer.finish())
    }

    /// Decodes a canonical record strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or validation errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, WebError> {
        if bytes.len() > MAX_PUBLICATION_BYTES {
            return Err(WebError::ManifestInvalid("publication record too large"));
        }
        let mut reader = CborReader::new(bytes);
        if reader.map()? != 11 {
            return Err(WebError::ManifestInvalid("publication map size"));
        }
        reader.expect_key("asset_count")?;
        let asset_count = reader.uint()?;
        reader.expect_key("description")?;
        let description = reader.text()?;
        reader.expect_key("entry")?;
        let entry = reader.text()?;
        reader.expect_key("manifest")?;
        let manifest = fixed(&reader.bytes()?, "manifest digest length")?;
        reader.expect_key("nonce")?;
        let nonce = fixed(&reader.bytes()?, "nonce length")?;
        reader.expect_key("published_at_ms")?;
        let published_at_ms = reader.uint()?;
        reader.expect_key("sequence")?;
        let sequence = reader.uint()?;
        reader.expect_key("title")?;
        let title = reader.text()?;
        reader.expect_key("total_bytes")?;
        let total_bytes = reader.uint()?;
        reader.expect_key("version")?;
        if reader.uint()? != u64::from(PUBLICATION_VERSION) {
            return Err(WebError::ManifestInvalid("unsupported publication version"));
        }
        reader.expect_key("withdrawn")?;
        let withdrawn = reader.bool()?;
        reader.leave_container();
        reader.finish()?;
        let record = Self {
            nonce,
            sequence,
            published_at_ms,
            withdrawn,
            title,
            description,
            entry,
            manifest,
            asset_count,
            total_bytes,
        };
        if record.encode()? != bytes {
            return Err(WebError::InvalidEncoding(
                "publication CBOR is not canonical",
            ));
        }
        Ok(record)
    }
}

fn signing_input(body: &[u8]) -> Vec<u8> {
    let mut input = Vec::with_capacity(SIGN_DOMAIN.len() + body.len());
    input.extend_from_slice(SIGN_DOMAIN);
    input.extend_from_slice(body);
    input
}

/// A verified publication record with its signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedPublication {
    id: PublicationId,
    record: Publication,
    body: Vec<u8>,
    digest: [u8; 48],
    signature: Vec<u8>,
}

/// Outcome of comparing a record with the newest one already seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// The record is newer.
    Newer,
    /// The record is the same revision.
    Same,
    /// The record is older, or conflicts with the same sequence number.
    Rollback,
}

impl SignedPublication {
    /// Signs a record with the publisher key.
    ///
    /// # Errors
    ///
    /// Returns validation or signing errors.
    pub fn sign(record: Publication, key: &SignatureKeyPair) -> Result<Self, WebError> {
        let body = record.encode()?;
        let signature = sign(key.secret_key(), &signing_input(&body))
            .map_err(|_| WebError::ManifestSignatureInvalid)?;
        Ok(Self {
            id: PublicationId::derive(key.public_key().as_bytes(), &record.nonce)?,
            digest: hash(&[&body])?,
            record,
            body,
            signature: signature.as_bytes().to_vec(),
        })
    }

    fn verified(key: &VerifyingKey, body: Vec<u8>, signature: Vec<u8>) -> Result<Self, WebError> {
        let record = Publication::decode(&body)?;
        let parsed =
            Signature::from_bytes(&signature).map_err(|_| WebError::ManifestSignatureInvalid)?;
        verify(key, &signing_input(&body), &parsed)
            .map_err(|_| WebError::ManifestSignatureInvalid)?;
        Ok(Self {
            id: PublicationId::derive(key.as_bytes(), &record.nonce)?,
            digest: hash(&[&body])?,
            record,
            body,
            signature,
        })
    }

    /// Returns the derived site identifier.
    #[must_use]
    pub const fn id(&self) -> PublicationId {
        self.id
    }

    /// Returns the signed record.
    #[must_use]
    pub const fn record(&self) -> &Publication {
        &self.record
    }

    /// Returns the digest of the signed body, used to detect equivocation.
    #[must_use]
    pub const fn digest(&self) -> [u8; 48] {
        self.digest
    }

    /// Compares this record with the newest revision already accepted.
    #[must_use]
    pub fn freshness(&self, seen_sequence: u64, seen_digest: &[u8]) -> Freshness {
        if self.record.sequence > seen_sequence {
            Freshness::Newer
        } else if self.record.sequence == seen_sequence && seen_digest == self.digest {
            Freshness::Same
        } else {
            Freshness::Rollback
        }
    }
}

/// Several publication records signed by one publisher key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicationSet {
    key: VerifyingKey,
    records: Vec<SignedPublication>,
}

impl PublicationSet {
    /// Groups records signed by `key`.
    ///
    /// # Errors
    ///
    /// Returns an error for too many, duplicate, or foreign records.
    pub fn new(key: &VerifyingKey, records: Vec<SignedPublication>) -> Result<Self, WebError> {
        check_set(&records)?;
        for record in &records {
            if PublicationId::derive(key.as_bytes(), &record.record.nonce)? != record.id {
                return Err(WebError::ManifestMismatch("record has another publisher"));
            }
        }
        Ok(Self {
            key: key.clone(),
            records,
        })
    }

    /// Returns the publisher key.
    #[must_use]
    pub const fn key(&self) -> &VerifyingKey {
        &self.key
    }

    /// Returns the verified records.
    #[must_use]
    pub fn records(&self) -> &[SignedPublication] {
        &self.records
    }

    /// Encodes the set as canonical CBOR.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, WebError> {
        let mut writer = CborWriter::new();
        writer.map(2)?;
        writer.text("key")?;
        writer.bytes(self.key.as_bytes())?;
        writer.text("records")?;
        writer.array(self.records.len())?;
        for record in &self.records {
            writer.map(2)?;
            writer.text("body")?;
            writer.bytes(&record.body)?;
            writer.text("signature")?;
            writer.bytes(&record.signature)?;
        }
        Ok(writer.finish())
    }

    /// Decodes a set and verifies every signature.
    ///
    /// # Errors
    ///
    /// Returns encoding, validation, or signature errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, WebError> {
        if bytes.len() > MAX_PUBLICATION_SET_BYTES {
            return Err(WebError::ManifestInvalid("publication set too large"));
        }
        let mut reader = CborReader::new(bytes);
        if reader.map()? != 2 {
            return Err(WebError::ManifestInvalid("publication set map size"));
        }
        reader.expect_key("key")?;
        let key = VerifyingKey::from_bytes(&reader.bytes()?)
            .map_err(|_| WebError::ManifestSignatureInvalid)?;
        reader.expect_key("records")?;
        let count = reader.array()?;
        if count > MAX_PUBLICATIONS {
            return Err(WebError::ManifestInvalid("too many publications"));
        }
        let mut records = Vec::with_capacity(count);
        for _ in 0..count {
            if reader.map()? != 2 {
                return Err(WebError::ManifestInvalid("publication entry map size"));
            }
            reader.expect_key("body")?;
            let body = reader.bytes()?;
            reader.expect_key("signature")?;
            let signature = reader.bytes()?;
            reader.leave_container();
            records.push(SignedPublication::verified(&key, body, signature)?);
        }
        reader.leave_container();
        reader.leave_container();
        reader.finish()?;
        check_set(&records)?;
        let set = Self { key, records };
        if set.encode()? != bytes {
            return Err(WebError::InvalidEncoding(
                "publication set CBOR is not canonical",
            ));
        }
        Ok(set)
    }

    /// Verifies that `manifest` is exactly the manifest this set's only
    /// record names, signed by the same publisher.
    ///
    /// # Errors
    ///
    /// Returns decoding, signature, limit, or mismatch errors.
    pub fn open_manifest(&self, manifest: &[u8]) -> Result<SignedSiteManifest, WebError> {
        let [record] = self.records.as_slice() else {
            return Err(WebError::ManifestMismatch("expected one publication"));
        };
        let body = &record.record;
        if body.withdrawn {
            return Err(WebError::ManifestMismatch("publication is withdrawn"));
        }
        if manifest.len() > MAX_PUBLISHED_MANIFEST_BYTES {
            return Err(WebError::ManifestInvalid("manifest exceeds size limit"));
        }
        if hash(&[manifest])? != body.manifest {
            return Err(WebError::ManifestMismatch("manifest digest differs"));
        }
        let signed = SignedSiteManifest::decode(manifest)?;
        if signed.manifest.site.verifying_key().as_bytes() != self.key.as_bytes()
            || signed.manifest.owner.verifying_key().as_bytes() != self.key.as_bytes()
        {
            return Err(WebError::ManifestMismatch("manifest has another signer"));
        }
        let total = check_published_manifest(&signed.manifest)?;
        if total != body.total_bytes
            || u64::try_from(signed.manifest.assets.len()).ok() != Some(body.asset_count)
            || signed.manifest.asset(&body.entry).is_none()
        {
            return Err(WebError::ManifestMismatch(
                "manifest does not match its publication",
            ));
        }
        Ok(signed)
    }
}

fn check_set(records: &[SignedPublication]) -> Result<(), WebError> {
    if records.len() > MAX_PUBLICATIONS {
        return Err(WebError::ManifestInvalid("too many publications"));
    }
    let mut seen = BTreeSet::new();
    if records.iter().all(|record| seen.insert(record.id)) {
        Ok(())
    } else {
        Err(WebError::ManifestInvalid("duplicate publication"))
    }
}

/// A parsed `p2p://` link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// `p2p://site/<id>/<path>`.
    Site {
        /// Site identifier.
        id: PublicationId,
        /// Decoded absolute path.
        path: String,
    },
    /// `p2p://share/<endpoint>/<token>`.
    Share {
        /// Publisher endpoint as hex.
        endpoint: String,
        /// Capability token as hex.
        token: String,
    },
    /// `p2p://share/share-N`, meaningful only on the node that created it.
    LegacyShare(String),
    /// `p2p://contact...`, interpreted by the contacts service.
    Contact(String),
}

/// Why a link could not be parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkError {
    /// The text is not a well-formed `p2p://` link.
    Invalid,
    /// The link names a kind this node does not handle.
    Unsupported,
}

/// Formats a share link.
#[must_use]
pub fn share_link(endpoint: &str, token: &str) -> String {
    format!("p2p://share/{endpoint}/{token}")
}

/// Percent-decodes a URL path.
///
/// # Errors
///
/// Returns [`WebError::InvalidUrl`] for bad escapes or invalid UTF-8.
pub fn decode_path(text: &str) -> Result<String, WebError> {
    let mut out = Vec::with_capacity(text.len());
    let mut parts = text.split('%');
    out.extend_from_slice(parts.next().unwrap_or_default().as_bytes());
    for part in parts {
        let escape = part
            .get(..2)
            .ok_or(WebError::InvalidUrl("bad percent escape"))?;
        out.extend(hex::decode(escape).map_err(|_| WebError::InvalidUrl("bad percent escape"))?);
        out.extend_from_slice(part.get(2..).unwrap_or_default().as_bytes());
    }
    String::from_utf8(out).map_err(|_| WebError::InvalidUrl("path is not UTF-8"))
}

/// Percent-encodes a path for use in a URL.
#[must_use]
pub fn encode_path(path: &str) -> String {
    let mut out = String::with_capacity(path.len());
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(char::from(byte));
        } else {
            out.push('%');
            out.push_str(&hex::encode(&[byte]).to_ascii_uppercase());
        }
    }
    out
}

impl Link {
    /// Parses a link.
    ///
    /// # Errors
    ///
    /// Returns [`LinkError`] for malformed or unsupported links.
    pub fn parse(text: &str) -> Result<Self, LinkError> {
        let text = text.trim();
        if text.len() > MAX_LINK_BYTES
            || text
                .chars()
                .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
        {
            return Err(LinkError::Invalid);
        }
        let scheme = text.get(..6).ok_or(LinkError::Invalid)?;
        if !scheme.eq_ignore_ascii_case("p2p://") {
            return Err(LinkError::Invalid);
        }
        let rest = text.get(6..).unwrap_or_default();
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let kind = rest.get(..end).unwrap_or_default().to_ascii_lowercase();
        let tail = rest.get(end..).unwrap_or_default();
        match kind.as_str() {
            "" => Err(LinkError::Invalid),
            "contact" => Ok(Self::Contact(String::from(text))),
            "site" => Self::parse_site(tail).map_err(|_| LinkError::Invalid),
            "share" => Self::parse_share(tail).map_err(|_| LinkError::Invalid),
            _ => Err(LinkError::Unsupported),
        }
    }

    fn parse_site(tail: &str) -> Result<Self, WebError> {
        let tail = tail
            .strip_prefix('/')
            .ok_or(WebError::InvalidUrl("missing site identifier"))?;
        // Static sites ignore query and fragment components.
        let end = tail.find(['?', '#']).unwrap_or(tail.len());
        let tail = tail.get(..end).unwrap_or_default();
        let (id, path) = tail.split_once('/').unwrap_or((tail, ""));
        let id = PublicationId::parse(&id.to_ascii_lowercase())?;
        let path = decode_path(&format!("/{path}"))?;
        validate_published_path(&path)?;
        Ok(Self::Site { id, path })
    }

    fn parse_share(tail: &str) -> Result<Self, WebError> {
        let tail = tail
            .strip_prefix('/')
            .ok_or(WebError::InvalidUrl("missing share identifier"))?;
        let tail = tail.strip_suffix('/').unwrap_or(tail);
        if let Some((endpoint, token)) = tail.split_once('/') {
            let endpoint = endpoint.to_ascii_lowercase();
            let token = token.to_ascii_lowercase();
            strict_hex::<16>(&endpoint)?;
            strict_hex::<SHARE_TOKEN_LEN>(&token)?;
            return Ok(Self::Share { endpoint, token });
        }
        let number = tail
            .strip_prefix("share-")
            .ok_or(WebError::InvalidUrl("malformed share link"))?;
        if number.is_empty() || number.len() > 20 || !number.bytes().all(|b| b.is_ascii_digit()) {
            return Err(WebError::InvalidUrl("malformed share link"));
        }
        Ok(Self::LegacyShare(String::from(tail)))
    }
}
