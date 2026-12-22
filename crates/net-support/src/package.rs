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

use net_crypto::hash::{hkdf_sha384, sha384};
use net_crypto::provider::{
    AeadKey, AwsLcProvider, KemCiphertext, KemPublicKey, KemSecretKey, Nonce, Provider, Signature,
    SignatureKeyPair, VerifyingKey,
};
use net_crypto::{Suite, open_record, random_array, seal_record, sign, verify};

use crate::{MAX_SUPPORT_BUNDLE_BYTES, SupportId};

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
        for (index, chunk) in plaintext.chunks(SUPPORT_PACKAGE_CHUNK_BYTES).enumerate() {
            let sequence = u64::try_from(index)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk index"))?;
            let nonce = chunk_nonce(&manifest, sequence)?;
            let aad = chunk_aad(&manifest, sequence);
            let sealed = seal_record(&provider, &Suite::V1, &content_key, &nonce, &aad, chunk)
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
        let body = package.encode_body()?;
        let mut signed_message = Vec::from(PACKAGE_SIGN_DOMAIN);
        signed_message.extend_from_slice(&body);
        let signature = sign(sender_identity.secret_key(), &signed_message)
            .map_err(|_| SupportCryptoError::Crypto)?;
        package.signature = signature.as_bytes().to_vec();
        package.encode()?;
        Ok(package)
    }

    fn encode_body(&self) -> Result<Vec<u8>, SupportCryptoError> {
        let manifest = self.manifest.encode()?;
        let kem_len = u16::try_from(self.kem_ciphertext.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("kem ciphertext"))?;
        let wrapped_len = u16::try_from(self.wrapped_key.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("wrapped key"))?;
        let chunk_count = u32::try_from(self.chunks.len())
            .map_err(|_| SupportCryptoError::LimitExceeded("chunk count"))?;
        if self.chunks.len() != self.manifest.chunk_count as usize {
            return Err(SupportCryptoError::InvalidEncoding("chunk count mismatch"));
        }
        let mut out = Vec::new();
        out.extend_from_slice(PACKAGE_MAGIC);
        write_bytes_u32(&mut out, &manifest)?;
        out.extend_from_slice(&kem_len.to_be_bytes());
        out.extend_from_slice(&self.kem_ciphertext);
        out.extend_from_slice(&wrapped_len.to_be_bytes());
        out.extend_from_slice(&self.wrapped_key);
        out.extend_from_slice(&chunk_count.to_be_bytes());
        for chunk in &self.chunks {
            write_bytes_u32(&mut out, chunk)?;
        }
        if out.len() > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
        Ok(out)
    }

    /// Encodes the package canonically.
    pub fn encode(&self) -> Result<Vec<u8>, SupportCryptoError> {
        let mut out = self.encode_body()?;
        write_bytes_u16(&mut out, &self.signature)?;
        if out.len() > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportCryptoError::LimitExceeded("package"));
        }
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

    /// Verifies the sender signature over the canonical unsigned body.
    pub fn verify_signature(&self) -> Result<(), SupportCryptoError> {
        let verifying = VerifyingKey::from_bytes(&self.manifest.sender_identity_key)
            .map_err(|_| SupportCryptoError::InvalidEncoding("sender identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SupportCryptoError::InvalidEncoding("package signature"))?;
        let body = self.encode_body()?;
        let mut signed_message = Vec::from(PACKAGE_SIGN_DOMAIN);
        signed_message.extend_from_slice(&body);
        verify(&verifying, &signed_message, &signature)
            .map_err(|_| SupportCryptoError::AuthenticationFailed)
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
        self.verify_signature()?;
        let manifest_bytes = self.manifest.encode()?;
        let provider = AwsLcProvider::new();
        let ciphertext = KemCiphertext::from_bytes(&self.kem_ciphertext)
            .map_err(|_| SupportCryptoError::InvalidEncoding("kem ciphertext"))?;
        let shared = provider
            .kem_decapsulate(&Suite::V1, recipient_kem_secret_key, &ciphertext)
            .map_err(|_| SupportCryptoError::Crypto)?;
        let wrap_key = derive_wrap_key(shared.as_bytes(), &self.manifest)?;
        let wrap_aad = wrap_aad(&manifest_bytes);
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
        let mut plaintext = Vec::new();
        for (index, chunk) in self.chunks.iter().enumerate() {
            let sequence = u64::try_from(index)
                .map_err(|_| SupportCryptoError::LimitExceeded("chunk index"))?;
            let aad = chunk_aad(&self.manifest, sequence);
            let opened = open_record(&provider, &Suite::V1, &content_key, &aad, chunk)
                .map_err(|_| SupportCryptoError::AuthenticationFailed)?;
            plaintext.extend_from_slice(opened.as_slice());
            if plaintext.len() as u64 > MAX_SUPPORT_BUNDLE_BYTES {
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
    fn encode(&self) -> Result<Vec<u8>, SupportCryptoError> {
        if self.version != SUPPORT_PACKAGE_VERSION {
            return Err(SupportCryptoError::InvalidEncoding(
                "unsupported manifest version",
            ));
        }
        let mut out = Vec::new();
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
        write_bytes_u16(&mut out, &self.sender_identity_key)?;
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

// Placeholder removed: real derivation helpers below.
fn derive_wrap_key(
    shared_secret: &[u8],
    manifest: &SupportPackageManifest,
) -> Result<AeadKey, SupportCryptoError> {
    let mut info = Vec::from(PACKAGE_WRAP_DOMAIN);
    info.extend_from_slice(manifest.bundle_id.as_bytes());
    info.extend_from_slice(manifest.inbox.as_bytes());
    info.extend_from_slice(manifest.sender.as_bytes());
    info.extend_from_slice(manifest.recipient.as_bytes());
    info.extend_from_slice(&manifest.created_at_ms.to_be_bytes());
    info.extend_from_slice(&manifest.expires_at_ms.to_be_bytes());
    let derived = hkdf_sha384(manifest.bundle_id.as_bytes(), shared_secret, &info, 32)
        .map_err(|_| SupportCryptoError::Crypto)?;
    AeadKey::from_bytes(derived.as_slice()).map_err(|_| SupportCryptoError::Crypto)
}

fn wrap_aad(manifest_bytes: &[u8]) -> Vec<u8> {
    let mut out = Vec::from(PACKAGE_WRAP_DOMAIN);
    out.extend_from_slice(manifest_bytes);
    out
}

fn chunk_nonce(
    manifest: &SupportPackageManifest,
    sequence: u64,
) -> Result<Nonce, SupportCryptoError> {
    let mut input = Vec::from(PACKAGE_CHUNK_CONTEXT);
    input.extend_from_slice(manifest.bundle_id.as_bytes());
    input.extend_from_slice(&sequence.to_be_bytes());
    let digest = sha384(&input).map_err(|_| SupportCryptoError::Crypto)?;
    let nonce = digest.get(..12).ok_or(SupportCryptoError::Crypto)?;
    Nonce::from_bytes(nonce).map_err(|_| SupportCryptoError::Crypto)
}

fn chunk_aad(manifest: &SupportPackageManifest, sequence: u64) -> Vec<u8> {
    let mut out = Vec::from(PACKAGE_CHUNK_DOMAIN);
    out.extend_from_slice(manifest.bundle_id.as_bytes());
    out.extend_from_slice(manifest.inbox.as_bytes());
    out.extend_from_slice(manifest.sender.as_bytes());
    out.extend_from_slice(manifest.recipient.as_bytes());
    out.extend_from_slice(&manifest.chunk_count.to_be_bytes());
    out.extend_from_slice(&sequence.to_be_bytes());
    out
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
