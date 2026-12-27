// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed compression manifests with zstd seekable framing, brotli text
//! bundles, dictionary hooks, decoder limits, and plaintext Merkle roots.

use core::fmt;
use std::io::{Cursor, Read, Write};
use std::sync::Mutex;

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use net_crypto::hash::sha384;
use net_crypto::{SignatureKeyPair, VerifyingKey, sign, verify};
use serde::de::Error as DeError;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::error::BlobError;
use crate::merkle::root_hash_for_data;

/// Maximum serialized compressed manifest size accepted from untrusted input.
pub const MAX_MANIFEST_JSON_BYTES: usize = 1_048_576;
/// Hard maximum decompressed size allowed by decoder limits (256 MiB).
pub const MAX_DECOMPRESSED_BYTES: u64 = 256 * 1024 * 1024;
/// Default zstd frame size used by the seekable framer (256 KiB).
pub const DEFAULT_FRAME_SIZE: u32 = 256 * 1024;
/// Supported compression codecs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompressionCodec {
    /// Seekable zstd frames with optional dictionary.
    ZstdSeekable,
    /// Brotli stream for text bundles.
    BrotliText,
    /// Identity (no compression) for incompressible frames.
    Uncompressed,
}

impl CompressionCodec {
    /// Returns the manifest name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ZstdSeekable => "zstd_seekable",
            Self::BrotliText => "brotli_text",
            Self::Uncompressed => "uncompressed",
        }
    }
}

impl fmt::Display for CompressionCodec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// One compressed frame in a seekable compressed blob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompressionFrame {
    /// Offset in the compressed byte stream.
    pub offset: u64,
    /// Compressed frame length in bytes.
    pub compressed_len: u32,
    /// Plaintext length produced by this frame.
    pub decompressed_len: u32,
}

/// Manifest declaring codec, codec version, frame size, limits, and dictionary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompressionManifest {
    /// Compression codec.
    pub codec: CompressionCodec,
    /// Codec/framing version (currently 1).
    pub codec_version: u16,
    /// Declared plaintext frame size in bytes.
    pub frame_size: u32,
    /// Total decompressed plaintext length.
    pub decompressed_size: u64,
    /// Merkle root computed over plaintext.
    #[serde(with = "hash_serde")]
    pub plaintext_root: [u8; 48],
    /// SHA-384 dictionary hash when a dictionary hook is used.
    #[serde(with = "option_hash_serde")]
    pub dictionary_hash: Option<[u8; 48]>,
    /// Seekable frame table.
    pub frames: Vec<CompressionFrame>,
}

impl CompressionManifest {
    /// Validates manifest structure, framing, and decoder limits.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::Compression`] or [`BlobError::InvalidEncoding`]
    /// when fields are malformed or limits are exceeded.
    pub fn validate(&self, max_output: u64) -> Result<(), BlobError> {
        if self.codec_version != 1 {
            return Err(BlobError::UnsupportedCodec("unsupported codec version"));
        }
        if self.decompressed_size > max_output || self.decompressed_size > MAX_DECOMPRESSED_BYTES {
            return Err(BlobError::DecompressLimitExceeded);
        }
        let _expected_compressed = self.validate_body()?;
        Ok(())
    }

    /// Validates manifest body fields independent of the caller output limit.
    ///
    /// Returns the total compressed length declared by the frame table.
    fn validate_body(&self) -> Result<u64, BlobError> {
        if self.frame_size == 0 {
            return Err(BlobError::Compression("frame size must be non-zero"));
        }
        if matches!(self.codec, CompressionCodec::ZstdSeekable) {
            if u64::from(self.frame_size) > MAX_DECOMPRESSED_BYTES {
                return Err(BlobError::Compression("frame size exceeds hard limit"));
            }
        } else if self.frames.len() > 1 {
            return Err(BlobError::Compression(
                "non-seekable codec must have at most one frame",
            ));
        }
        let mut expected_offset = 0_u64;
        let mut total_plain = 0_u64;
        for frame in &self.frames {
            if frame.offset != expected_offset {
                return Err(BlobError::Compression("non-contiguous frame offsets"));
            }
            if frame.compressed_len == 0 && frame.decompressed_len != 0 {
                return Err(BlobError::Compression("empty compressed frame"));
            }
            if matches!(self.codec, CompressionCodec::ZstdSeekable)
                && frame.decompressed_len > self.frame_size
            {
                return Err(BlobError::Compression(
                    "frame decompressed length exceeds frame size",
                ));
            }
            expected_offset = expected_offset
                .checked_add(u64::from(frame.compressed_len))
                .ok_or(BlobError::Compression("frame offset overflow"))?;
            total_plain = total_plain
                .checked_add(u64::from(frame.decompressed_len))
                .ok_or(BlobError::Compression("frame plaintext overflow"))?;
        }
        if total_plain != self.decompressed_size {
            return Err(BlobError::Compression(
                "frame plaintext lengths do not match manifest",
            ));
        }
        Ok(expected_offset)
    }

    /// Validates the frame table against an actual compressed byte stream.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::Compression`] when offsets/lengths do not fit.
    pub fn validate_against_bytes(&self, compressed: &[u8]) -> Result<(), BlobError> {
        let mut expected_offset = 0_u64;
        for frame in &self.frames {
            if frame.offset != expected_offset {
                return Err(BlobError::Compression("non-contiguous frame offsets"));
            }
            let end = frame
                .offset
                .checked_add(u64::from(frame.compressed_len))
                .ok_or(BlobError::Compression("frame end overflow"))?;
            if end > u64::try_from(compressed.len()).unwrap_or(u64::MAX) {
                return Err(BlobError::Compression("frame exceeds compressed input"));
            }
            expected_offset = end;
        }
        if expected_offset != u64::try_from(compressed.len()).unwrap_or(u64::MAX) {
            return Err(BlobError::Compression("trailing compressed bytes"));
        }
        Ok(())
    }
}

/// Cached digest of a verified dictionary paired with its bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CachedDictionary {
    /// Dictionary bytes matched by this cache entry.
    bytes: Vec<u8>,
    /// SHA-384 digest of those bytes.
    hash: [u8; 48],
}

/// Verified signed-manifest and structural frame-table state.
#[derive(Debug)]
struct VerifiedManifest {
    /// Manifest snapshot accepted by signature verification.
    manifest: CompressionManifest,
    /// Signature snapshot accepted by signature verification.
    signature: Vec<u8>,
    /// Verifying key that accepted the signature snapshot.
    key: VerifyingKey,
    /// Cached limit-independent manifest body validation result.
    body_validation: Result<u64, BlobError>,
    /// Last checked dictionary digest cache.
    dictionary_cache: Mutex<Option<CachedDictionary>>,
}

impl VerifiedManifest {
    /// Returns the manifest snapshot that was verified.
    const fn manifest(&self) -> &CompressionManifest {
        &self.manifest
    }

    /// Validates the cached frame table with an output limit.
    fn validate(&self, max_output: u64) -> Result<u64, BlobError> {
        if self.manifest.codec_version != 1 {
            return Err(BlobError::UnsupportedCodec("unsupported codec version"));
        }
        if self.manifest.decompressed_size > max_output
            || self.manifest.decompressed_size > MAX_DECOMPRESSED_BYTES
        {
            return Err(BlobError::DecompressLimitExceeded);
        }
        self.body_validation.clone()
    }

    /// Verifies compressed byte length against the cached frame table.
    fn validate_against_bytes(
        &self,
        compressed: &[u8],
        expected_compressed_len: u64,
    ) -> Result<(), BlobError> {
        if u64::try_from(compressed.len()).ok() == Some(expected_compressed_len) {
            return Ok(());
        }
        self.manifest.validate_against_bytes(compressed)
    }
}

/// ML-DSA-87-signed compression manifest.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedCompressionManifest {
    /// Signed manifest payload.
    pub manifest: CompressionManifest,
    /// ML-DSA-87 signature over canonical manifest JSON bytes.
    pub signature: Vec<u8>,
    /// Cached signature and body verification state.
    #[serde(skip)]
    verified: Mutex<Option<Arc<VerifiedManifest>>>,
}

impl Clone for SignedCompressionManifest {
    fn clone(&self) -> Self {
        let cached = self
            .verified
            .lock()
            .ok()
            .and_then(|guard| guard.as_ref().cloned());
        Self {
            manifest: self.manifest.clone(),
            signature: self.signature.clone(),
            verified: Mutex::new(cached),
        }
    }
}

impl PartialEq for SignedCompressionManifest {
    fn eq(&self, other: &Self) -> bool {
        self.manifest == other.manifest && self.signature == other.signature
    }
}

impl Eq for SignedCompressionManifest {}

impl SignedCompressionManifest {
    /// Signs a manifest with an ML-DSA-87 signing key.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::Backend`] if signing fails.
    pub fn sign(manifest: CompressionManifest, key: &SignatureKeyPair) -> Result<Self, BlobError> {
        let bytes = manifest_json_bytes(&manifest)?;
        let signature = sign(key.secret_key(), &bytes)
            .map_err(|_| BlobError::Backend("manifest signing failed"))?;
        Ok(Self {
            manifest,
            signature: signature.as_bytes().to_vec(),
            verified: Mutex::new(None),
        })
    }

    /// Verifies the manifest signature.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::ManifestSignatureInvalid`] on invalid signatures.
    pub fn verify(&self, key: &VerifyingKey) -> Result<(), BlobError> {
        let _verified = self.verified_state(key)?;
        Ok(())
    }

    /// Returns cached verified state, recomputing when inputs changed.
    fn verified_state(&self, key: &VerifyingKey) -> Result<Arc<VerifiedManifest>, BlobError> {
        let cached = self.verified.lock().ok().and_then(|guard| {
            guard
                .as_ref()
                .filter(|state| {
                    state.key.as_bytes() == key.as_bytes()
                        && state.manifest == self.manifest
                        && state.signature == self.signature
                })
                .cloned()
        });
        if let Some(state) = cached {
            return Ok(state);
        }
        let bytes = manifest_json_bytes(&self.manifest)?;
        let signature = net_crypto::Signature::from_bytes(&self.signature)
            .map_err(|_| BlobError::ManifestSignatureInvalid)?;
        verify(key, &bytes, &signature).map_err(|_| BlobError::ManifestSignatureInvalid)?;
        let state = Arc::new(VerifiedManifest {
            manifest: self.manifest.clone(),
            signature: self.signature.clone(),
            key: key.clone(),
            body_validation: self.manifest.validate_body(),
            dictionary_cache: Mutex::new(None),
        });
        if let Ok(mut guard) = self.verified.lock() {
            *guard = Some(Arc::clone(&state));
        }
        Ok(state)
    }

    /// Encodes the signed manifest as JSON bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if JSON serialization fails.
    pub fn encode(&self) -> Result<Vec<u8>, BlobError> {
        let bytes = serde_json::to_vec(self)
            .map_err(|_| BlobError::InvalidEncoding("manifest serialization failed"))?;
        if bytes.len() > MAX_MANIFEST_JSON_BYTES {
            return Err(BlobError::InvalidEncoding("manifest exceeds size limit"));
        }
        Ok(bytes)
    }

    /// Decodes a signed manifest from untrusted JSON bytes.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] for malformed or oversized input.
    pub fn decode(bytes: &[u8]) -> Result<Self, BlobError> {
        if bytes.len() > MAX_MANIFEST_JSON_BYTES {
            return Err(BlobError::InvalidEncoding("manifest exceeds size limit"));
        }
        serde_json::from_slice(bytes)
            .map_err(|_| BlobError::InvalidEncoding("invalid manifest json"))
    }
}

/// Configuration for compressing a blob into a signed compression container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressionConfig {
    /// Compression codec.
    pub codec: CompressionCodec,
    /// Codec version (must be 1).
    pub codec_version: u16,
    /// Plaintext frame size for seekable zstd.
    pub frame_size: u32,
    /// Maximum permitted decompressed size.
    pub max_decompressed_size: u64,
    /// Optional dictionary bytes for zstd frames.
    pub dictionary: Option<Vec<u8>>,
    /// Zstd compression level.
    pub level: i32,
}

impl Default for CompressionConfig {
    fn default() -> Self {
        Self {
            codec: CompressionCodec::ZstdSeekable,
            codec_version: 1,
            frame_size: DEFAULT_FRAME_SIZE,
            max_decompressed_size: 64 * 1024 * 1024,
            dictionary: None,
            level: 3,
        }
    }
}

impl CompressionConfig {
    /// Validates config limits.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidConfig`] for invalid frame size or limits.
    pub const fn validate(&self) -> Result<(), BlobError> {
        if self.codec_version != 1 {
            return Err(BlobError::UnsupportedCodec("unsupported codec version"));
        }
        if self.frame_size == 0 || self.max_decompressed_size == 0 {
            return Err(BlobError::InvalidConfig(
                "compression frame size and limit must be non-zero",
            ));
        }
        if self.max_decompressed_size > MAX_DECOMPRESSED_BYTES {
            return Err(BlobError::DecompressLimitExceeded);
        }
        if self.dictionary.is_some() && !matches!(self.codec, CompressionCodec::ZstdSeekable) {
            return Err(BlobError::UnsupportedCodec(
                "dictionary hooks are supported for zstd_seekable frames",
            ));
        }
        Ok(())
    }
}

/// A signed compressed blob payload and manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressedBlob {
    /// Signed manifest.
    pub signed_manifest: SignedCompressionManifest,
    /// Compressed frame bytes.
    pub bytes: Vec<u8>,
}

impl CompressedBlob {
    /// Compresses `plaintext` and signs the resulting manifest.
    ///
    /// # Errors
    ///
    /// Returns config, compression, limit, or signing errors.
    pub fn compress(
        plaintext: &[u8],
        config: &CompressionConfig,
        key: &SignatureKeyPair,
    ) -> Result<Self, BlobError> {
        config.validate()?;
        let plaintext_len = u64::try_from(plaintext.len())
            .map_err(|_| BlobError::InvalidConfig("plaintext length overflow"))?;
        if plaintext_len > config.max_decompressed_size {
            return Err(BlobError::DecompressLimitExceeded);
        }
        let plaintext_root = root_hash_for_data(plaintext)?;
        let dictionary_hash = match config.dictionary.as_deref() {
            Some(dict) => {
                Some(sha384(dict).map_err(|_| BlobError::Backend("dictionary hash failed"))?)
            }
            None => None,
        };
        let mut bytes = Vec::new();
        let mut frames = Vec::new();
        match config.codec {
            CompressionCodec::ZstdSeekable => {
                let frame_size = usize::try_from(config.frame_size)
                    .map_err(|_| BlobError::InvalidConfig("frame size overflow"))?;
                for chunk in plaintext.chunks(frame_size) {
                    let offset = u64::try_from(bytes.len())
                        .map_err(|_| BlobError::Compression("compressed size overflow"))?;
                    let compressed =
                        zstd_compress_frame(chunk, config.level, config.dictionary.as_deref())?;
                    let compressed_len = u32::try_from(compressed.len())
                        .map_err(|_| BlobError::Compression("zstd frame exceeds u32"))?;
                    let decompressed_len = u32::try_from(chunk.len())
                        .map_err(|_| BlobError::Compression("plaintext frame exceeds u32"))?;
                    bytes.extend_from_slice(&compressed);
                    frames.push(CompressionFrame {
                        offset,
                        compressed_len,
                        decompressed_len,
                    });
                }
            }
            CompressionCodec::BrotliText => {
                if !plaintext.is_empty() {
                    let compressed = brotli_compress(plaintext)?;
                    let compressed_len = u32::try_from(compressed.len())
                        .map_err(|_| BlobError::Compression("brotli frame exceeds u32"))?;
                    let decompressed_len = u32::try_from(plaintext.len())
                        .map_err(|_| BlobError::Compression("plaintext exceeds u32"))?;
                    bytes.extend_from_slice(&compressed);
                    frames.push(CompressionFrame {
                        offset: 0,
                        compressed_len,
                        decompressed_len,
                    });
                }
            }
            CompressionCodec::Uncompressed => {
                if !plaintext.is_empty() {
                    let compressed_len = u32::try_from(plaintext.len())
                        .map_err(|_| BlobError::Compression("plaintext exceeds u32"))?;
                    bytes.extend_from_slice(plaintext);
                    frames.push(CompressionFrame {
                        offset: 0,
                        compressed_len,
                        decompressed_len: compressed_len,
                    });
                }
            }
        }
        let manifest = CompressionManifest {
            codec: config.codec,
            codec_version: config.codec_version,
            frame_size: config.frame_size,
            decompressed_size: plaintext_len,
            plaintext_root,
            dictionary_hash,
            frames,
        };
        manifest.validate(config.max_decompressed_size)?;
        manifest.validate_against_bytes(&bytes)?;
        let signed_manifest = SignedCompressionManifest::sign(manifest, key)?;
        Ok(Self {
            signed_manifest,
            bytes,
        })
    }

    /// Verifies the signature, decompresses with limits, and checks plaintext
    /// Merkle root.
    ///
    /// # Errors
    ///
    /// Returns signature, dictionary, limit, codec, or root mismatch errors.
    pub fn decompress(
        &self,
        key: &VerifyingKey,
        dictionary: Option<&[u8]>,
        max_output: u64,
    ) -> Result<Vec<u8>, BlobError> {
        let verified = self.signed_manifest.verified_state(key)?;
        decompress_verified(&verified, &self.bytes, dictionary, max_output)
    }

    /// Reads and decompresses one seekable zstd frame without decoding the
    /// whole blob (used for random frame seeks).
    ///
    /// # Errors
    ///
    /// Returns verification, index, codec, or decompression errors.
    pub fn read_seekable_frame(
        &self,
        key: &VerifyingKey,
        frame_index: usize,
        dictionary: Option<&[u8]>,
        max_output: u64,
    ) -> Result<Vec<u8>, BlobError> {
        let verified = self.signed_manifest.verified_state(key)?;
        let manifest = verified.manifest();
        let expected_compressed = verified.validate(max_output)?;
        if manifest.codec != CompressionCodec::ZstdSeekable {
            return Err(BlobError::UnsupportedCodec("blob is not zstd_seekable"));
        }
        verify_dictionary_verified(&verified, dictionary)?;
        verified.validate_against_bytes(&self.bytes, expected_compressed)?;
        let frame = manifest
            .frames
            .get(frame_index)
            .ok_or(BlobError::RangeOutOfBounds)?;
        decompress_zstd_frame(
            frame_slice(&self.bytes, frame)?,
            frame.decompressed_len,
            dictionary,
        )
    }
}

/// Returns canonical JSON bytes used for manifest signatures.
fn manifest_json_bytes(manifest: &CompressionManifest) -> Result<Vec<u8>, BlobError> {
    serde_json::to_vec(manifest)
        .map_err(|_| BlobError::InvalidEncoding("manifest serialization failed"))
}

/// Returns the compressed bytes covered by one frame.
fn frame_slice<'a>(bytes: &'a [u8], frame: &CompressionFrame) -> Result<&'a [u8], BlobError> {
    let start = usize::try_from(frame.offset)
        .map_err(|_| BlobError::Compression("frame offset overflow"))?;
    let len = usize::try_from(frame.compressed_len)
        .map_err(|_| BlobError::Compression("frame length overflow"))?;
    bytes
        .get(start..start.saturating_add(len))
        .ok_or(BlobError::Compression("frame outside compressed bytes"))
}

/// Verifies optional dictionary bytes against the manifest's dictionary hash.
fn verify_dictionary(
    manifest: &CompressionManifest,
    dictionary: Option<&[u8]>,
) -> Result<(), BlobError> {
    match (manifest.dictionary_hash, dictionary) {
        (None, _) => Ok(()),
        (Some(expected), Some(dict)) => {
            let actual = sha384(dict).map_err(|_| BlobError::Backend("dictionary hash failed"))?;
            if actual == expected {
                Ok(())
            } else {
                Err(BlobError::HashMismatch)
            }
        }
        (Some(_), None) => Err(BlobError::Compression("missing zstd dictionary")),
    }
}

/// Verifies optional dictionary bytes using the verified manifest cache.
fn verify_dictionary_verified(
    verified: &VerifiedManifest,
    dictionary: Option<&[u8]>,
) -> Result<(), BlobError> {
    let manifest = verified.manifest();
    match (manifest.dictionary_hash, dictionary) {
        (None, _) => Ok(()),
        (Some(expected), Some(dict)) => {
            let cached_ok = verified.dictionary_cache.lock().ok().and_then(|guard| {
                guard.as_ref().and_then(|cached| {
                    (cached.bytes.as_slice() == dict).then(|| cached.hash == expected)
                })
            });
            if let Some(matches) = cached_ok {
                return if matches {
                    Ok(())
                } else {
                    Err(BlobError::HashMismatch)
                };
            }
            let actual = sha384(dict).map_err(|_| BlobError::Backend("dictionary hash failed"))?;
            if let Ok(mut guard) = verified.dictionary_cache.lock() {
                *guard = Some(CachedDictionary {
                    bytes: dict.to_vec(),
                    hash: actual,
                });
            }
            if actual == expected {
                Ok(())
            } else {
                Err(BlobError::HashMismatch)
            }
        }
        (Some(_), None) => Err(BlobError::Compression("missing zstd dictionary")),
    }
}

/// Decompresses verified frames into plaintext bytes.
fn decompress_manifest_payload(
    manifest: &CompressionManifest,
    compressed_bytes: &[u8],
    dictionary: Option<&[u8]>,
) -> Result<Vec<u8>, BlobError> {
    match manifest.codec {
        CompressionCodec::ZstdSeekable => {
            let mut output = Vec::with_capacity(
                usize::try_from(manifest.decompressed_size).unwrap_or(usize::MAX),
            );
            for frame in &manifest.frames {
                let frame_text = decompress_zstd_frame(
                    frame_slice(compressed_bytes, frame)?,
                    frame.decompressed_len,
                    dictionary,
                )?;
                output.extend_from_slice(&frame_text);
            }
            Ok(output)
        }
        CompressionCodec::BrotliText | CompressionCodec::Uncompressed => {
            match manifest.frames.first() {
                Some(frame) => {
                    let compressed = frame_slice(compressed_bytes, frame)?;
                    if manifest.codec == CompressionCodec::BrotliText {
                        decompress_brotli(compressed, frame.decompressed_len)
                    } else {
                        if u64::try_from(compressed.len()).unwrap_or(u64::MAX)
                            != u64::from(frame.decompressed_len)
                        {
                            return Err(BlobError::Compression(
                                "uncompressed frame length mismatch",
                            ));
                        }
                        Ok(compressed.to_vec())
                    }
                }
                None => {
                    if manifest.decompressed_size == 0 {
                        Ok(Vec::new())
                    } else {
                        Err(BlobError::Compression("missing compressed frame"))
                    }
                }
            }
        }
    }
}

/// Verifies decompressed length and plaintext Merkle root against a manifest.
fn verify_plaintext(manifest: &CompressionManifest, plaintext: &[u8]) -> Result<(), BlobError> {
    if u64::try_from(plaintext.len()).unwrap_or(u64::MAX) != manifest.decompressed_size {
        return Err(BlobError::Compression(
            "decompressed length does not match manifest",
        ));
    }
    let root = root_hash_for_data(plaintext)?;
    if root != manifest.plaintext_root {
        return Err(BlobError::HashMismatch);
    }
    Ok(())
}

/// Decompresses a payload after cached signature and frame-table validation.
fn decompress_verified(
    verified: &VerifiedManifest,
    compressed_bytes: &[u8],
    dictionary: Option<&[u8]>,
    max_output: u64,
) -> Result<Vec<u8>, BlobError> {
    let expected_compressed = verified.validate(max_output)?;
    verified.validate_against_bytes(compressed_bytes, expected_compressed)?;
    verify_dictionary_verified(verified, dictionary)?;
    let manifest = verified.manifest();
    let plaintext = decompress_manifest_payload(manifest, compressed_bytes, dictionary)?;
    verify_plaintext(manifest, &plaintext)?;
    Ok(plaintext)
}

/// Compresses one zstd frame with optional dictionary.
fn zstd_compress_frame(
    input: &[u8],
    level: i32,
    dictionary: Option<&[u8]>,
) -> Result<Vec<u8>, BlobError> {
    let mut out = Vec::new();
    let dict = dictionary.unwrap_or(&[]);
    let mut encoder = zstd::stream::write::Encoder::with_dictionary(&mut out, level, dict)
        .map_err(|_| BlobError::Compression("zstd encoder init failed"))?;
    encoder
        .write_all(input)
        .map_err(|_| BlobError::Compression("zstd write failed"))?;
    encoder
        .finish()
        .map_err(|_| BlobError::Compression("zstd finish failed"))?;
    Ok(out)
}

/// Decompresses one zstd frame with strict output-limit enforcement.
fn decompress_zstd_frame(
    compressed: &[u8],
    expected_len: u32,
    dictionary: Option<&[u8]>,
) -> Result<Vec<u8>, BlobError> {
    let dict = dictionary.unwrap_or(&[]);
    let decoder = zstd::stream::read::Decoder::with_dictionary(Cursor::new(compressed), dict)
        .map_err(|_| BlobError::Compression("zstd decoder init failed"))?;
    let mut limited = decoder.take(u64::from(expected_len).saturating_add(1));
    let mut output = Vec::with_capacity(usize::try_from(expected_len).unwrap_or(0));
    limited
        .read_to_end(&mut output)
        .map_err(|_| BlobError::Compression("zstd decode failed"))?;
    if output.len() != usize::try_from(expected_len).unwrap_or(usize::MAX) {
        return Err(BlobError::DecompressLimitExceeded);
    }
    Ok(output)
}

/// Compresses a brotli text bundle.
fn brotli_compress(input: &[u8]) -> Result<Vec<u8>, BlobError> {
    let mut out = Vec::new();
    {
        let mut writer = brotli::CompressorWriter::new(&mut out, 4096, 5, 22);
        writer
            .write_all(input)
            .map_err(|_| BlobError::Compression("brotli write failed"))?;
    }
    Ok(out)
}

/// Decompresses brotli with strict output-limit enforcement.
fn decompress_brotli(compressed: &[u8], expected_len: u32) -> Result<Vec<u8>, BlobError> {
    let decoder = brotli::Decompressor::new(Cursor::new(compressed), 4096);
    let mut limited = decoder.take(u64::from(expected_len).saturating_add(1));
    let mut output = Vec::with_capacity(usize::try_from(expected_len).unwrap_or(0));
    limited
        .read_to_end(&mut output)
        .map_err(|_| BlobError::Compression("brotli decode failed"))?;
    if output.len() != usize::try_from(expected_len).unwrap_or(usize::MAX) {
        return Err(BlobError::DecompressLimitExceeded);
    }
    Ok(output)
}

/// Hex serialization for 48-byte hashes in manifests.
mod hash_serde {
    use super::{DeError, Deserialize, Deserializer, Serializer, decode_hex_hash, encode_hex_hash};
    use alloc::string::String;

    /// Serializes a 48-byte hash as lowercase hex.
    ///
    /// # Errors
    ///
    /// Returns serializer errors.
    pub(super) fn serialize<S>(value: &[u8; 48], serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&encode_hex_hash(value))
    }

    /// Deserializes a lowercase hex hash.
    ///
    /// # Errors
    ///
    /// Returns a custom error for invalid hex or length.
    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<[u8; 48], D::Error>
    where
        D: Deserializer<'de>,
    {
        let text = Option::<String>::deserialize(deserializer)?
            .ok_or_else(|| D::Error::custom("missing hash"))?;
        decode_hex_hash(&text).ok_or_else(|| D::Error::custom("invalid hash hex"))
    }
}

/// Hex serialization for optional 48-byte hashes in manifests.
mod option_hash_serde {
    use super::{DeError, Deserialize, Deserializer, Serializer, decode_hex_hash, encode_hex_hash};
    use alloc::string::String;

    /// Serializes an optional hash as lowercase hex or null.
    ///
    /// # Errors
    ///
    /// Returns serializer errors.
    #[allow(
        clippy::ref_option,
        reason = "serde with-module signature requires a reference to the optional field"
    )]
    pub(super) fn serialize<S>(value: &Option<[u8; 48]>, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        match value {
            Some(hash) => serializer.serialize_some(&encode_hex_hash(hash)),
            None => serializer.serialize_none(),
        }
    }

    /// Deserializes an optional lowercase hex hash.
    ///
    /// # Errors
    ///
    /// Returns a custom error for invalid hex or length.
    pub(super) fn deserialize<'de, D>(deserializer: D) -> Result<Option<[u8; 48]>, D::Error>
    where
        D: Deserializer<'de>,
    {
        let optional_text = Option::<String>::deserialize(deserializer)?;
        optional_text.map_or_else(
            || Ok(None),
            |text| {
                decode_hex_hash(&text)
                    .map(Some)
                    .ok_or_else(|| D::Error::custom("invalid optional hash hex"))
            },
        )
    }
}

/// Encodes a 48-byte hash as lowercase hex.
fn encode_hex_hash(hash: &[u8; 48]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(96);
    for byte in hash {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes a 96-character lowercase hex hash strictly.
fn decode_hex_hash(text: &str) -> Option<[u8; 48]> {
    if text.len() != 96 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = [0_u8; 48];
    for (index, byte) in out.iter_mut().enumerate() {
        let high = hex_nibble(*bytes.get(index.saturating_mul(2))?)?;
        let low = hex_nibble(*bytes.get(index.saturating_mul(2).saturating_add(1))?)?;
        *byte = (high << 4) | low;
    }
    Some(out)
}

/// Converts one ASCII hex digit into a nibble.
const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Some(byte.saturating_sub(b'a').saturating_add(10)),
        _ => None,
    }
}

/// Decompresses a compressed payload after validating manifest limits, framing,
/// dictionary hash, and plaintext Merkle root.
///
/// Callers must verify the manifest signature first (`CompressedBlob::decompress`
/// does this). Exposed separately for fuzzing and untrusted decoder checks.
///
/// # Errors
///
/// Returns limit, framing, codec, dictionary, or root mismatch errors.
pub fn decompress_payload(
    manifest: &CompressionManifest,
    compressed_bytes: &[u8],
    dictionary: Option<&[u8]>,
    max_output: u64,
) -> Result<Vec<u8>, BlobError> {
    manifest.validate(max_output)?;
    manifest.validate_against_bytes(compressed_bytes)?;
    verify_dictionary(manifest, dictionary)?;
    let plaintext = decompress_manifest_payload(manifest, compressed_bytes, dictionary)?;
    verify_plaintext(manifest, &plaintext)?;
    Ok(plaintext)
}
