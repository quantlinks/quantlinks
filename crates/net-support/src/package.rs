// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! End-to-end encrypted support bundle packages.
//!
//! A package contains a signed manifest, an ML-KEM-1024 wrapped random content
//! key, and per-chunk AES-256-GCM encrypted bundle bytes. Relays and inbox
//! storage see ciphertext only; opening requires the recipient's ML-KEM secret
//! key. Bundle contents remain opaque untrusted bytes.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::multiple_crate_versions,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    reason = "support package codecs use explicit bounded wire offsets and fixed cryptographic transcript layouts"
)]

use alloc::vec::Vec;
use core::fmt;
use core::ops::Range;

use net_crypto::hash::{hkdf_sha384, sha384};
use net_crypto::provider::{
    AeadKey, AwsLcProvider, KemCiphertext, KemPublicKey, KemSecretKey, Nonce, Provider, Signature,
    SignatureKeyPair, VerifyingKey,
};
use net_crypto::{Suite, open_record, random_array, seal_record, sign, verify};

use crate::{ID_BYTES, MAX_SUPPORT_BUNDLE_BYTES, SupportId};

/// Current support package wire version.
pub const SUPPORT_PACKAGE_VERSION: u8 = 1;
/// Plaintext bytes per support package chunk.
pub const SUPPORT_PACKAGE_CHUNK_BYTES: usize = 16 * 1024;
/// Maximum accepted encoded package bytes.
pub const MAX_SUPPORT_PACKAGE_BYTES: usize = 72 * 1024 * 1024;
/// Maximum chunks accepted in one package.
pub const MAX_SUPPORT_PACKAGE_CHUNKS: usize = 4_096;

const PACKAGE_MAGIC: &[u8; 4] = b"QLSP";
const PACKAGE_SIGN_DOMAIN: &[u8] = b"quantlinks.support.package.sign.v1";
const PACKAGE_WRAP_DOMAIN: &[u8] = b"quantlinks.support.package.wrap.v1";
const PACKAGE_CHUNK_DOMAIN: &[u8] = b"quantlinks.support.package.chunk.v1";
const PACKAGE_CHUNK_CONTEXT: &[u8] = b"quantlinks.support.package.nonce.v1";
/// Fixed manifest fields excluding the sender identity key and its length prefix.
const MANIFEST_FIXED_LEN: usize = 1 + 4 * ID_BYTES + 8 + 8 + 4 + 4 + 8;
/// Length of wrap-key HKDF info.
const WRAP_INFO_LEN: usize = PACKAGE_WRAP_DOMAIN.len() + 4 * ID_BYTES + 8 + 8;
/// Length of per-chunk nonce hash input.
const CHUNK_NONCE_INPUT_LEN: usize = PACKAGE_CHUNK_CONTEXT.len() + ID_BYTES + 8;
/// Length of per-chunk AAD.
const CHUNK_AAD_LEN: usize = PACKAGE_CHUNK_DOMAIN.len() + 4 * ID_BYTES + 4 + 8;

/// Support package cryptography, validation, or expiry error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportCryptoError {
    /// Wire bytes were truncated, malformed, or had trailing data.
    InvalidEncoding(&'static str),
    /// Package or manifest bounds were exceeded.
    LimitExceeded(&'static str),
    /// A cryptographic backend operation failed.
    Crypto,
    /// Signature or AEAD authentication failed.
    AuthenticationFailed,
    /// Recipient, sender, or expiry validation failed.
    Policy(&'static str),
}

impl fmt::Display for SupportCryptoError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => {
                write!(formatter, "invalid support package encoding: {reason}")
            }
            Self::LimitExceeded(field) => {
                write!(formatter, "support package {field} exceeds limit")
            }
            Self::Crypto => write!(formatter, "support package cryptographic operation failed"),
            Self::AuthenticationFailed => {
                write!(formatter, "support package authentication failed")
            }
            Self::Policy(reason) => write!(formatter, "support package rejected: {reason}"),
        }
    }
}

impl core::error::Error for SupportCryptoError {}

/// Public metadata carried in a support package and signed by the sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportPackageManifest {
    /// Wire version.
    pub version: u8,
    /// Bundle identifier.
    pub bundle_id: SupportId,
    /// Target inbox identifier.
    pub inbox: SupportId,
    /// Sender identifier.
    pub sender: SupportId,
    /// Recipient reader identifier.
    pub recipient: SupportId,
    /// Creation timestamp in milliseconds.
    pub created_at_ms: u64,
    /// Expiry timestamp in milliseconds.
    pub expires_at_ms: u64,
    /// Plaintext chunk size used when sealing.
    pub chunk_size: u32,
    /// Number of encrypted chunks.
    pub chunk_count: u32,
    /// Plaintext byte length before encryption.
    pub plaintext_len: u64,
    /// Sender ML-DSA-87 public key used to verify the package signature.
    pub sender_identity_key: Vec<u8>,
}

/// Encrypted support package with manifest, wrapped content key, chunks, and signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportPackage {
    /// Signed manifest.
    pub manifest: SupportPackageManifest,
    /// ML-KEM-1024 ciphertext wrapping the content key to the recipient key.
    pub kem_ciphertext: Vec<u8>,
    /// AES-256-GCM sealed random content key.
    pub wrapped_key: Vec<u8>,
    /// Per-chunk AES-256-GCM sealed plaintext chunks.
    pub chunks: Vec<Vec<u8>>,
    /// Sender ML-DSA-87 signature over the canonical unsigned package body.
    pub signature: Vec<u8>,
}

/// Package opened by the recipient; plaintext is untrusted bundle content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OpenedSupportPackage {
    /// Verified manifest.
    pub manifest: SupportPackageManifest,
    /// Decrypted opaque bundle bytes.
    pub plaintext: Vec<u8>,
}

/// Domain-prefixed signed package body and the range of its encoded manifest.
struct SignedPackageBytes {
    /// Signed message bytes (`PACKAGE_SIGN_DOMAIN || body`).
    bytes: Vec<u8>,
    /// Byte range of the encoded manifest within `bytes`.
    manifest_range: Range<usize>,
}

impl SignedPackageBytes {
    /// Borrows the signed message bytes.
    fn as_slice(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// Borrows the encoded manifest bytes.
    fn manifest_bytes(&self) -> Result<&[u8], SupportCryptoError> {
        self.bytes
            .get(self.manifest_range.clone())
            .ok_or(SupportCryptoError::Crypto)
    }
}

impl SupportPackage {
    /// Seals a bundle into an end-to-end encrypted, signed support package.
    pub fn seal(
        sender_identity: &SignatureKeyPair,
        bundle_id: SupportId,
        inbox: SupportId,
        sender: SupportId,
        recipient: SupportId,
        recipient_kem_public_key: &[u8],
        created_at_ms: u64,
        expires_at_ms: u64,
        plaintext: &[u8],
    ) -> Result<Self, SupportCryptoError> {
        if expires_at_ms <= created_at_ms {
            return Err(SupportCryptoError::Policy("invalid package expiry"));
        }
        if plaintext.len() as u64 > MAX_SUPPORT_BUNDLE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("bundle"));
        }
        let sender_identity_key = sender_identity.public_key().as_bytes().to_vec();
        let chunk_count = if plaintext.is_empty() {
            0_usize
        } else {
            plaintext.len().div_ceil(SUPPORT_PACKAGE_CHUNK_BYTES)
        };
        if chunk_count > MAX_SUPPORT_PACKAGE_CHUNKS {
            return Err(SupportCryptoError::LimitExceeded("chunk count"));
        }
        let manifest = SupportPackageManifest {
            version: SUPPORT_PACKAGE_VERSION,
            bundle_id,
            inbox,
            sender,
            recipient,
            created_at_ms,
            expires_at_ms,
            chunk_size: u32::try_from(SUPPORT_PACKAGE_CHUNK_BYTES)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk size"))?,
            chunk_count: u32::try_from(chunk_count)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?,
            plaintext_len: u64::try_from(plaintext.len())
                .map_err(|_| SupportCryptoError::LimitExceeded("plaintext length"))?,
            sender_identity_key,
        };
        let manifest_bytes = manifest.encode()?;
        let provider = AwsLcProvider::new();
        let recipient_key = KemPublicKey::from_bytes(recipient_kem_public_key)
            .map_err(|_| SupportCryptoError::InvalidEncoding("recipient kem key"))?;
        let (kem_ciphertext, shared) = provider
            .kem_encapsulate(&Suite::V1, &recipient_key)
            .map_err(|_| SupportCryptoError::Crypto)?;
        let wrap_key = derive_wrap_key(shared.as_bytes(), &manifest)?;
        let wrap_aad = wrap_aad(&manifest_bytes);
        let content_key_bytes = random_array::<32>().map_err(|_| SupportCryptoError::Crypto)?;
        let content_key =
            AeadKey::from_bytes(&content_key_bytes).map_err(|_| SupportCryptoError::Crypto)?;
        let wrap_nonce_bytes = random_array::<12>().map_err(|_| SupportCryptoError::Crypto)?;
        let wrap_nonce =
            Nonce::from_bytes(&wrap_nonce_bytes).map_err(|_| SupportCryptoError::Crypto)?;
        let wrapped_key = seal_record(
            &provider,
            &Suite::V1,
            &wrap_key,
            &wrap_nonce,
            &wrap_aad,
            content_key.as_bytes(),
        )
        .map_err(|_| SupportCryptoError::Crypto)?;
        let mut chunks = Vec::with_capacity(chunk_count);
        let mut nonce_input = build_chunk_input_prefix(&manifest)?;
        let mut chunk_aad = build_chunk_aad_prefix(&manifest)?;
        for (index, chunk) in plaintext.chunks(SUPPORT_PACKAGE_CHUNK_BYTES).enumerate() {
            let sequence = u64::try_from(index)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk index"))?;
            write_sequence_tail(&mut nonce_input, sequence)?;
            write_sequence_tail(&mut chunk_aad, sequence)?;
            let nonce = chunk_nonce(&nonce_input)?;
            let sealed = seal_record(
                &provider,
                &Suite::V1,
                &content_key,
                &nonce,
                &chunk_aad,
                chunk,
            )
            .map_err(|_| SupportCryptoError::Crypto)?;
            chunks.push(sealed);
        }
        let mut package = Self {
            manifest,
            kem_ciphertext: kem_ciphertext.as_bytes().to_vec(),
            wrapped_key,
            chunks,
            signature: Vec::new(),
        };
        let body_len = {
            let signed_message = package.encode_signed_message()?;
            let signature = sign(sender_identity.secret_key(), signed_message.as_slice())
                .map_err(|_| SupportCryptoError::Crypto)?;
            package.signature = signature.as_bytes().to_vec();
            signed_message
                .as_slice()
                .len()
                .checked_sub(PACKAGE_SIGN_DOMAIN.len())
                .ok_or(SupportCryptoError::Crypto)?
        };
        let _total_len = package.validated_encoded_len(body_len)?;
        Ok(package)
    }

    /// Computes the exact encoded body length without allocating.
    fn encoded_body_len(&self) -> Result<usize, SupportCryptoError> {
        let manifest_len = self.manifest.encoded_len()?;
        let _kem_len = u16::try_from(self.kem_ciphertext.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("kem ciphertext"))?;
        let _wrapped_len = u16::try_from(self.wrapped_key.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("wrapped key"))?;
        let _chunk_count = u32::try_from(self.chunks.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?;
        let manifest_chunk_count = usize::try_from(self.manifest.chunk_count)
            .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?;
        if self.chunks.len() != manifest_chunk_count {
            return Err(SupportCryptoError::InvalidEncoding("chunk count mismatch"));
        }
        let mut len = PACKAGE_MAGIC
            .len()
            .checked_add(4)
            .and_then(|value| value.checked_add(manifest_len))
            .and_then(|value| value.checked_add(2))
            .and_then(|value| value.checked_add(self.kem_ciphertext.len()))
            .and_then(|value| value.checked_add(2))
            .and_then(|value| value.checked_add(self.wrapped_key.len()))
            .and_then(|value| value.checked_add(4))
            .ok_or(SupportCryptoError::LimitExceeded("package"))?;
        for chunk in &self.chunks {
            len = len
                .checked_add(4)
                .and_then(|value| value.checked_add(chunk.len()))
                .ok_or(SupportCryptoError::LimitExceeded("package"))?;
        }
        if len > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
        Ok(len)
    }

    /// Appends the canonical unsigned package body to `out`.
    fn encode_body_into(&self, out: &mut Vec<u8>) -> Result<(), SupportCryptoError> {
        let start = out.len();
        let manifest_len = self.manifest.encoded_len()?;
        let kem_len = u16::try_from(self.kem_ciphertext.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("kem ciphertext"))?;
        let wrapped_len = u16::try_from(self.wrapped_key.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("wrapped key"))?;
        let chunk_count = u32::try_from(self.chunks.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?;
        let manifest_chunk_count = usize::try_from(self.manifest.chunk_count)
            .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?;
        if self.chunks.len() != manifest_chunk_count {
            return Err(SupportCryptoError::InvalidEncoding("chunk count mismatch"));
        }
        let manifest_len_u32 =
            u32::try_from(manifest_len).map_err(|_| SupportCryptoError::LimitExceeded("field"))?;
        out.extend_from_slice(PACKAGE_MAGIC);
        out.extend_from_slice(&manifest_len_u32.to_be_bytes());
        self.manifest.encode_into(out)?;
        out.extend_from_slice(&kem_len.to_be_bytes());
        out.extend_from_slice(&self.kem_ciphertext);
        out.extend_from_slice(&wrapped_len.to_be_bytes());
        out.extend_from_slice(&self.wrapped_key);
        out.extend_from_slice(&chunk_count.to_be_bytes());
        for chunk in &self.chunks {
            write_bytes_u32(out, chunk)?;
        }
        let body_len = out
            .len()
            .checked_sub(start)
            .ok_or(SupportCryptoError::Crypto)?;
        if body_len > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
        Ok(())
    }

    /// Builds the domain-prefixed signed message, and locates its manifest bytes.
    fn encode_signed_message(&self) -> Result<SignedPackageBytes, SupportCryptoError> {
        let manifest_len = self.manifest.encoded_len()?;
        let body_len = self.encoded_body_len()?;
        let capacity = PACKAGE_SIGN_DOMAIN
            .len()
            .checked_add(body_len)
            .ok_or(SupportCryptoError::LimitExceeded("package"))?;
        let mut bytes = Vec::with_capacity(capacity);
        bytes.extend_from_slice(PACKAGE_SIGN_DOMAIN);
        self.encode_body_into(&mut bytes)?;
        let manifest_start = PACKAGE_SIGN_DOMAIN
            .len()
            .checked_add(PACKAGE_MAGIC.len())
            .and_then(|value| value.checked_add(4))
            .ok_or(SupportCryptoError::Crypto)?;
        let manifest_end = manifest_start
            .checked_add(manifest_len)
            .ok_or(SupportCryptoError::Crypto)?;
        if manifest_end > bytes.len() {
            return Err(SupportCryptoError::Crypto);
        }
        Ok(SignedPackageBytes {
            bytes,
            manifest_range: manifest_start..manifest_end,
        })
    }

    /// Validates the final encoded package length for a body of `body_len` bytes.
    fn validated_encoded_len(&self, body_len: usize) -> Result<usize, SupportCryptoError> {
        let _signature_len = u16::try_from(self.signature.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("field"))?;
        let total_len = body_len
            .checked_add(2)
            .and_then(|value| value.checked_add(self.signature.len()))
            .ok_or(SupportCryptoError::LimitExceeded("package"))?;
        if total_len > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
        Ok(total_len)
    }

    /// Encodes the package canonically.
    pub fn encode(&self) -> Result<Vec<u8>, SupportCryptoError> {
        let body_len = self.encoded_body_len()?;
        let total_len = self.validated_encoded_len(body_len)?;
        let mut out = Vec::with_capacity(total_len);
        self.encode_body_into(&mut out)?;
        write_bytes_u16(&mut out, &self.signature)?;
        Ok(out)
    }

    /// Decodes a package strictly without opening encrypted content.
    pub fn decode(bytes: &[u8]) -> Result<Self, SupportCryptoError> {
        if bytes.len() > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
        let mut cursor = Cursor::new(bytes);
        if cursor.read_exact(4)? != PACKAGE_MAGIC {
            return Err(SupportCryptoError::InvalidEncoding("bad package magic"));
        }
        let manifest_bytes = cursor.read_bytes_u32()?;
        let mut manifest_cursor = Cursor::new(manifest_bytes);
        let manifest = SupportPackageManifest::decode_from(&mut manifest_cursor)?;
        if !manifest_cursor.is_empty() {
            return Err(SupportCryptoError::InvalidEncoding(
                "trailing manifest bytes",
            ));
        }
        let kem_ciphertext = cursor.read_bytes_u16()?.to_vec();
        let wrapped_key = cursor.read_bytes_u16()?.to_vec();
        let chunk_count = u32::from_be_bytes(cursor.read_array::<4>()?) as usize;
        if chunk_count > MAX_SUPPORT_PACKAGE_CHUNKS || chunk_count != manifest.chunk_count as usize
        {
            return Err(SupportCryptoError::InvalidEncoding("chunk count mismatch"));
        }
        let mut chunks = Vec::with_capacity(chunk_count);
        for _ in 0..chunk_count {
            chunks.push(cursor.read_bytes_u32()?.to_vec());
        }
        let signature = cursor.read_bytes_u16()?.to_vec();
        if !cursor.is_empty() {
            return Err(SupportCryptoError::InvalidEncoding(
                "trailing package bytes",
            ));
        }
        Ok(Self {
            manifest,
            kem_ciphertext,
            wrapped_key,
            chunks,
            signature,
        })
    }

    /// Verifies the sender signature and returns the encoded signed message.
    fn verified_signed_message(&self) -> Result<SignedPackageBytes, SupportCryptoError> {
        let verifying = VerifyingKey::from_bytes(&self.manifest.sender_identity_key)
            .map_err(|_| SupportCryptoError::InvalidEncoding("sender identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SupportCryptoError::InvalidEncoding("package signature"))?;
        let signed_message = self.encode_signed_message()?;
        verify(&verifying, signed_message.as_slice(), &signature)
            .map_err(|_| SupportCryptoError::AuthenticationFailed)?;
        Ok(signed_message)
    }

    /// Verifies the sender signature over the canonical unsigned body.
    pub fn verify_signature(&self) -> Result<(), SupportCryptoError> {
        let _signed_message = self.verified_signed_message()?;
        Ok(())
    }

    /// Verifies signature/recipient/expiry, unwraps the content key, and
    /// decrypts the opaque bundle bytes.
    pub fn open(
        &self,
        recipient_kem_secret_key: &KemSecretKey,
        expected_recipient: SupportId,
        expected_sender: Option<SupportId>,
        now_ms: u64,
    ) -> Result<OpenedSupportPackage, SupportCryptoError> {
        if self.manifest.version != SUPPORT_PACKAGE_VERSION {
            return Err(SupportCryptoError::InvalidEncoding(
                "unsupported package version",
            ));
        }
        if self.manifest.recipient != expected_recipient {
            return Err(SupportCryptoError::Policy("recipient mismatch"));
        }
        if expected_sender.is_some_and(|sender| sender != self.manifest.sender) {
            return Err(SupportCryptoError::Policy("sender mismatch"));
        }
        if now_ms >= self.manifest.expires_at_ms {
            return Err(SupportCryptoError::Policy("package expired"));
        }
        let wrap_aad = {
            let signed_message = self.verified_signed_message()?;
            wrap_aad(signed_message.manifest_bytes()?)
        };
        let provider = AwsLcProvider::new();
        let ciphertext = KemCiphertext::from_bytes(&self.kem_ciphertext)
            .map_err(|_| SupportCryptoError::InvalidEncoding("kem ciphertext"))?;
        let shared = provider
            .kem_decapsulate(&Suite::V1, recipient_kem_secret_key, &ciphertext)
            .map_err(|_| SupportCryptoError::Crypto)?;
        let wrap_key = derive_wrap_key(shared.as_bytes(), &self.manifest)?;
        let content_key_bytes = open_record(
            &provider,
            &Suite::V1,
            &wrap_key,
            &wrap_aad,
            &self.wrapped_key,
        )
        .map_err(|_| SupportCryptoError::AuthenticationFailed)?;
        let content_key = AeadKey::from_bytes(content_key_bytes.as_slice())
            .map_err(|_| SupportCryptoError::AuthenticationFailed)?;
        let max_bundle_bytes = usize::try_from(MAX_SUPPORT_BUNDLE_BYTES)
            .map_err(|_| SupportCryptoError::LimitExceeded("bundle"))?;
        let sealed_upper_bound = self
            .chunks
            .iter()
            .fold(0_usize, |total, chunk| total.saturating_add(chunk.len()));
        let requested_len = usize::try_from(self.manifest.plaintext_len).unwrap_or(usize::MAX);
        let capacity = requested_len.min(sealed_upper_bound).min(max_bundle_bytes);
        let mut plaintext = Vec::with_capacity(capacity);
        let mut chunk_aad = build_chunk_aad_prefix(&self.manifest)?;
        for (index, chunk) in self.chunks.iter().enumerate() {
            let sequence = u64::try_from(index)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk index"))?;
            write_sequence_tail(&mut chunk_aad, sequence)?;
            let opened = open_record(&provider, &Suite::V1, &content_key, &chunk_aad, chunk)
                .map_err(|_| SupportCryptoError::AuthenticationFailed)?;
            plaintext.extend_from_slice(opened.as_slice());
            let plaintext_len = u64::try_from(plaintext.len())
                .map_err(|_| SupportCryptoError::LimitExceeded("bundle"))?;
            if plaintext_len > MAX_SUPPORT_BUNDLE_BYTES {
                return Err(SupportCryptoError::LimitExceeded("bundle"));
            }
        }
        if plaintext.len() as u64 != self.manifest.plaintext_len {
            return Err(SupportCryptoError::InvalidEncoding(
                "plaintext length mismatch",
            ));
        }
        Ok(OpenedSupportPackage {
            manifest: self.manifest.clone(),
            plaintext,
        })
    }
}

impl SupportPackageManifest {
    /// Computes the exact encoded manifest length without allocating.
    fn encoded_len(&self) -> Result<usize, SupportCryptoError> {
        if self.version != SUPPORT_PACKAGE_VERSION {
            return Err(SupportCryptoError::InvalidEncoding(
                "unsupported manifest version",
            ));
        }
        let _key_len = u16::try_from(self.sender_identity_key.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("field"))?;
        MANIFEST_FIXED_LEN
            .checked_add(2)
            .and_then(|value| value.checked_add(self.sender_identity_key.len()))
            .ok_or(SupportCryptoError::LimitExceeded("field"))
    }

    /// Appends the canonical manifest encoding to `out`.
    fn encode_into(&self, out: &mut Vec<u8>) -> Result<(), SupportCryptoError> {
        if self.version != SUPPORT_PACKAGE_VERSION {
            return Err(SupportCryptoError::InvalidEncoding(
                "unsupported manifest version",
            ));
        }
        out.push(self.version);
        out.extend_from_slice(self.bundle_id.as_bytes());
        out.extend_from_slice(self.inbox.as_bytes());
        out.extend_from_slice(self.sender.as_bytes());
        out.extend_from_slice(self.recipient.as_bytes());
        out.extend_from_slice(&self.created_at_ms.to_be_bytes());
        out.extend_from_slice(&self.expires_at_ms.to_be_bytes());
        out.extend_from_slice(&self.chunk_size.to_be_bytes());
        out.extend_from_slice(&self.chunk_count.to_be_bytes());
        out.extend_from_slice(&self.plaintext_len.to_be_bytes());
        write_bytes_u16(out, &self.sender_identity_key)?;
        Ok(())
    }

    /// Encodes the manifest canonically with exact capacity.
    fn encode(&self) -> Result<Vec<u8>, SupportCryptoError> {
        let len = self.encoded_len()?;
        let mut out = Vec::with_capacity(len);
        self.encode_into(&mut out)?;
        Ok(out)
    }

    fn decode_from(cursor: &mut Cursor<'_>) -> Result<Self, SupportCryptoError> {
        let version = cursor.read_u8()?;
        if version != SUPPORT_PACKAGE_VERSION {
            return Err(SupportCryptoError::InvalidEncoding(
                "unsupported manifest version",
            ));
        }
        let bundle_id = SupportId::from_bytes(cursor.read_array::<16>()?);
        let inbox = SupportId::from_bytes(cursor.read_array::<16>()?);
        let sender = SupportId::from_bytes(cursor.read_array::<16>()?);
        let recipient = SupportId::from_bytes(cursor.read_array::<16>()?);
        let created_at_ms = u64::from_be_bytes(cursor.read_array::<8>()?);
        let expires_at_ms = u64::from_be_bytes(cursor.read_array::<8>()?);
        let chunk_size = u32::from_be_bytes(cursor.read_array::<4>()?);
        let chunk_count = u32::from_be_bytes(cursor.read_array::<4>()?);
        let plaintext_len = u64::from_be_bytes(cursor.read_array::<8>()?);
        let sender_identity_key = cursor.read_bytes_u16()?.to_vec();
        if chunk_size == 0 || chunk_size as usize > SUPPORT_PACKAGE_CHUNK_BYTES {
            return Err(SupportCryptoError::InvalidEncoding("invalid chunk size"));
        }
        if chunk_count as usize > MAX_SUPPORT_PACKAGE_CHUNKS {
            return Err(SupportCryptoError::LimitExceeded("chunk count"));
        }
        if plaintext_len > MAX_SUPPORT_BUNDLE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("bundle"));
        }
        Ok(Self {
            version,
            bundle_id,
            inbox,
            sender,
            recipient,
            created_at_ms,
            expires_at_ms,
            chunk_size,
            chunk_count,
            plaintext_len,
            sender_identity_key,
        })
    }
}

/// Computes the SHA-384 digest of encoded package bytes for inbox grants.
pub fn support_package_digest(encoded: &[u8]) -> Result<[u8; 48], SupportCryptoError> {
    sha384(encoded).map_err(|_| SupportCryptoError::Crypto)
}

/// Copies `field` into `out` at `offset`, advancing `offset`.
fn write_field(out: &mut [u8], offset: &mut usize, field: &[u8]) -> Result<(), SupportCryptoError> {
    let end = offset
        .checked_add(field.len())
        .ok_or(SupportCryptoError::Crypto)?;
    let slot = out
        .get_mut(*offset..end)
        .ok_or(SupportCryptoError::Crypto)?;
    slot.copy_from_slice(field);
    *offset = end;
    Ok(())
}

/// Writes `sequence` into the trailing 8 bytes of a fixed-layout buffer.
fn write_sequence_tail(buffer: &mut [u8], sequence: u64) -> Result<(), SupportCryptoError> {
    let start = buffer
        .len()
        .checked_sub(size_of::<u64>())
        .ok_or(SupportCryptoError::Crypto)?;
    let slot = buffer.get_mut(start..).ok_or(SupportCryptoError::Crypto)?;
    slot.copy_from_slice(&sequence.to_be_bytes());
    Ok(())
}

/// Builds the manifest-independent prefix of the per-chunk nonce hash input.
fn build_chunk_input_prefix(
    manifest: &SupportPackageManifest,
) -> Result<[u8; CHUNK_NONCE_INPUT_LEN], SupportCryptoError> {
    let mut out = [0_u8; CHUNK_NONCE_INPUT_LEN];
    let mut offset = 0_usize;
    write_field(&mut out, &mut offset, PACKAGE_CHUNK_CONTEXT)?;
    write_field(&mut out, &mut offset, manifest.bundle_id.as_bytes())?;
    Ok(out)
}

/// Builds the manifest-dependent prefix of per-chunk AAD.
fn build_chunk_aad_prefix(
    manifest: &SupportPackageManifest,
) -> Result<[u8; CHUNK_AAD_LEN], SupportCryptoError> {
    let mut out = [0_u8; CHUNK_AAD_LEN];
    let mut offset = 0_usize;
    write_field(&mut out, &mut offset, PACKAGE_CHUNK_DOMAIN)?;
    write_field(&mut out, &mut offset, manifest.bundle_id.as_bytes())?;
    write_field(&mut out, &mut offset, manifest.inbox.as_bytes())?;
    write_field(&mut out, &mut offset, manifest.sender.as_bytes())?;
    write_field(&mut out, &mut offset, manifest.recipient.as_bytes())?;
    write_field(&mut out, &mut offset, &manifest.chunk_count.to_be_bytes())?;
    Ok(out)
}

/// Derives the wrapping key from the KEM shared secret and manifest fields.
fn derive_wrap_key(
    shared_secret: &[u8],
    manifest: &SupportPackageManifest,
) -> Result<AeadKey, SupportCryptoError> {
    let mut info = [0_u8; WRAP_INFO_LEN];
    let mut offset = 0_usize;
    write_field(&mut info, &mut offset, PACKAGE_WRAP_DOMAIN)?;
    write_field(&mut info, &mut offset, manifest.bundle_id.as_bytes())?;
    write_field(&mut info, &mut offset, manifest.inbox.as_bytes())?;
    write_field(&mut info, &mut offset, manifest.sender.as_bytes())?;
    write_field(&mut info, &mut offset, manifest.recipient.as_bytes())?;
    write_field(
        &mut info,
        &mut offset,
        &manifest.created_at_ms.to_be_bytes(),
    )?;
    write_field(
        &mut info,
        &mut offset,
        &manifest.expires_at_ms.to_be_bytes(),
    )?;
    let derived = hkdf_sha384(manifest.bundle_id.as_bytes(), shared_secret, &info, 32)
        .map_err(|_| SupportCryptoError::Crypto)?;
    AeadKey::from_bytes(derived.as_slice()).map_err(|_| SupportCryptoError::Crypto)
}

/// Builds AAD binding the wrap domain and manifest bytes.
fn wrap_aad(manifest_bytes: &[u8]) -> Vec<u8> {
    let capacity = PACKAGE_WRAP_DOMAIN
        .len()
        .saturating_add(manifest_bytes.len());
    let mut out = Vec::with_capacity(capacity);
    out.extend_from_slice(PACKAGE_WRAP_DOMAIN);
    out.extend_from_slice(manifest_bytes);
    out
}

/// Derives the per-chunk nonce from the prebuilt nonce hash input.
fn chunk_nonce(input: &[u8]) -> Result<Nonce, SupportCryptoError> {
    let digest = sha384(input).map_err(|_| SupportCryptoError::Crypto)?;
    let nonce = digest.get(..12).ok_or(SupportCryptoError::Crypto)?;
    Nonce::from_bytes(nonce).map_err(|_| SupportCryptoError::Crypto)
}

fn write_bytes_u16(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), SupportCryptoError> {
    let len = u16::try_from(bytes.len()).map_err(|_| SupportCryptoError::LimitExceeded("field"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn write_bytes_u32(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), SupportCryptoError> {
    let len = u32::try_from(bytes.len()).map_err(|_| SupportCryptoError::LimitExceeded("field"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    const fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }

    fn read_u8(&mut self) -> Result<u8, SupportCryptoError> {
        let value = *self
            .bytes
            .get(self.offset)
            .ok_or(SupportCryptoError::InvalidEncoding("truncated field"))?;
        self.offset = self.offset.saturating_add(1);
        Ok(value)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], SupportCryptoError> {
        let bytes = self.read_exact(N)?;
        bytes
            .try_into()
            .map_err(|_| SupportCryptoError::InvalidEncoding("truncated array"))
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], SupportCryptoError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(SupportCryptoError::InvalidEncoding("length overflow"))?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(SupportCryptoError::InvalidEncoding("truncated field"))?;
        self.offset = end;
        Ok(slice)
    }

    fn read_bytes_u16(&mut self) -> Result<&'a [u8], SupportCryptoError> {
        let len = usize::from(u16::from_be_bytes(self.read_array::<2>()?));
        self.read_exact(len)
    }

    fn read_bytes_u32(&mut self) -> Result<&'a [u8], SupportCryptoError> {
        let len = u32::from_be_bytes(self.read_array::<4>()?) as usize;
        self.read_exact(len)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "support package tests use fixed seeds, identifiers, and bounded bundle fixtures"
    )]

    use net_crypto::{identity_from_seed, random_array};

    use super::*;

    fn id(byte: u8) -> SupportId {
        SupportId::from_bytes([byte; 16])
    }

    fn fixture() -> (
        SignatureKeyPair,
        net_crypto::KemKeyPair,
        SupportId,
        SupportId,
        SupportId,
        SupportId,
    ) {
        let sender = identity_from_seed(&[21_u8; 32]).unwrap();
        let recipient = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
        let random_id = || SupportId::from_bytes(random_array::<16>().unwrap());
        (
            sender,
            recipient,
            random_id(),
            random_id(),
            random_id(),
            random_id(),
        )
    }

    #[test]
    fn seals_encodes_and_opens_multi_chunk_packages() {
        let (sender, recipient, bundle_id, inbox, sender_id, recipient_id) = fixture();
        let plaintext = vec![0x5a_u8; SUPPORT_PACKAGE_CHUNK_BYTES * 2 + 10];
        let package = SupportPackage::seal(
            &sender,
            bundle_id,
            inbox,
            sender_id,
            recipient_id,
            recipient.public_key().as_bytes(),
            1_000,
            10_000,
            &plaintext,
        )
        .unwrap();
        assert_eq!(package.manifest.chunk_count, 3);
        assert_eq!(package.manifest.plaintext_len, plaintext.len() as u64);
        assert!(
            !package.chunks[0]
                .windows(plaintext.len().min(16))
                .any(|window| window == &plaintext[..16])
        );
        let encoded = package.encode().unwrap();
        let digest = support_package_digest(&encoded).unwrap();
        assert_eq!(digest.len(), 48);
        package.verify_signature().unwrap();
        let decoded = SupportPackage::decode(&encoded).unwrap();
        assert_eq!(decoded, package);
        let opened = decoded
            .open(recipient.secret_key(), recipient_id, Some(sender_id), 5_000)
            .unwrap();
        assert_eq!(opened.plaintext, plaintext);
        assert_eq!(opened.manifest.bundle_id, bundle_id);
        assert_eq!(opened.manifest.inbox, inbox);
    }

    #[test]
    fn handles_empty_bundles_and_rejects_policy_violations() {
        let (sender, recipient, bundle_id, inbox, sender_id, recipient_id) = fixture();
        let package = SupportPackage::seal(
            &sender,
            bundle_id,
            inbox,
            sender_id,
            recipient_id,
            recipient.public_key().as_bytes(),
            1_000,
            10_000,
            &[],
        )
        .unwrap();
        assert_eq!(package.manifest.chunk_count, 0);
        let encoded = package.encode().unwrap();
        let decoded = SupportPackage::decode(&encoded).unwrap();
        let opened = decoded
            .open(recipient.secret_key(), recipient_id, None, 2_000)
            .unwrap();
        assert!(opened.plaintext.is_empty());

        assert!(matches!(
            decoded.open(recipient.secret_key(), id(9), None, 2_000),
            Err(SupportCryptoError::Policy("recipient mismatch"))
        ));
        assert!(matches!(
            decoded.open(recipient.secret_key(), recipient_id, Some(id(8)), 2_000),
            Err(SupportCryptoError::Policy("sender mismatch"))
        ));
        assert!(matches!(
            decoded.open(recipient.secret_key(), recipient_id, None, 10_000),
            Err(SupportCryptoError::Policy("package expired"))
        ));
        assert!(
            SupportPackage::seal(
                &sender,
                bundle_id,
                inbox,
                sender_id,
                recipient_id,
                recipient.public_key().as_bytes(),
                2_000,
                2_000,
                b"bad",
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_tampering_wrong_keys_and_malformed_encodings() {
        let (sender, recipient, bundle_id, inbox, sender_id, recipient_id) = fixture();
        let package = SupportPackage::seal(
            &sender,
            bundle_id,
            inbox,
            sender_id,
            recipient_id,
            recipient.public_key().as_bytes(),
            1_000,
            10_000,
            b"support bundle content",
        )
        .unwrap();
        let encoded = package.encode().unwrap();

        let mut bad_signature = package.clone();
        bad_signature.signature[0] ^= 1;
        assert_eq!(
            bad_signature.verify_signature(),
            Err(SupportCryptoError::AuthenticationFailed)
        );
        assert!(matches!(
            bad_signature.open(recipient.secret_key(), recipient_id, None, 2_000),
            Err(SupportCryptoError::AuthenticationFailed)
        ));

        let mut bad_chunk = package.clone();
        let last = bad_chunk.chunks[0].len() - 1;
        bad_chunk.chunks[0][last] ^= 1;
        assert_eq!(
            bad_chunk.verify_signature(),
            Err(SupportCryptoError::AuthenticationFailed)
        );

        let other_recipient = AwsLcProvider::new().kem_generate(&Suite::V1).unwrap();
        assert_eq!(
            package.open(other_recipient.secret_key(), recipient_id, None, 2_000),
            Err(SupportCryptoError::AuthenticationFailed)
        );

        assert!(SupportPackage::decode(&encoded[..encoded.len() - 1]).is_err());
        let mut trailing = encoded.clone();
        trailing.push(0);
        assert!(SupportPackage::decode(&trailing).is_err());
        let mut bad_magic = encoded.clone();
        bad_magic[0] ^= 0xff;
        assert!(SupportPackage::decode(&bad_magic).is_err());
        let mut bad_version = encoded;
        bad_version[4 + 4] ^= 0xff;
        assert!(SupportPackage::decode(&bad_version).is_err());
    }
}
