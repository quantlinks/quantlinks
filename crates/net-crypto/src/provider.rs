// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cryptographic provider abstraction and the primary aws-lc-rs backend.
//!
//! Only this module imports provider crates. Other crates route all
//! cryptographic operations through `net-crypto`'s suite registry and provider
//! trait.

use core::fmt;

use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce as AwsNonce, UnboundKey};
use aws_lc_rs::digest;
use aws_lc_rs::encoding::AsRawBytes;
use aws_lc_rs::hkdf::{HKDF_SHA384, KeyType, Salt};
use aws_lc_rs::kem::{Ciphertext, DecapsulationKey, EncapsulationKey, ML_KEM_1024};
use aws_lc_rs::signature::{
    KeyPair, ML_DSA_87, ML_DSA_87_SIGNING, PqdsaKeyPair, UnparsedPublicKey,
};
use zeroize::Zeroizing;

use crate::error::Error;
use crate::suite::{
    AES_256_GCM_NONCE_LEN, AES_256_GCM_TAG_LEN, AES_256_KEY_LEN, HashAlgorithm,
    ML_DSA_87_PUBLIC_KEY_LEN, ML_DSA_87_SEED_LEN, ML_DSA_87_SIGNATURE_LEN,
    ML_KEM_1024_CIPHERTEXT_LEN, ML_KEM_1024_PUBLIC_KEY_LEN, ML_KEM_1024_SECRET_KEY_LEN,
    ML_KEM_1024_SHARED_SECRET_LEN, SHA_384_LEN, SHA_512_LEN, Suite, SuiteId,
};

/// Maximum HKDF-SHA384 output length in bytes (`255 * 48`).
const HKDF_SHA384_MAX_LEN: usize = 12_240;

/// ML-KEM-1024 encapsulation (public) key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KemPublicKey(Vec<u8>);

impl KemPublicKey {
    /// Constructs an encapsulation key from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the key is not
    /// [`ML_KEM_1024_PUBLIC_KEY_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == ML_KEM_1024_PUBLIC_KEY_LEN {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(Error::InvalidKeyLength {
                expected: ML_KEM_1024_PUBLIC_KEY_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw key bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// ML-KEM-1024 decapsulation (secret) key. Zeroized on drop.
pub struct KemSecretKey(Zeroizing<Vec<u8>>);

impl KemSecretKey {
    /// Constructs a decapsulation key from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the key is not
    /// [`ML_KEM_1024_SECRET_KEY_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == ML_KEM_1024_SECRET_KEY_LEN {
            Ok(Self(Zeroizing::new(bytes.to_vec())))
        } else {
            Err(Error::InvalidKeyLength {
                expected: ML_KEM_1024_SECRET_KEY_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw secret key bytes.
    #[must_use]
    #[allow(
        clippy::missing_const_for_fn,
        reason = "const deref through Zeroizing is not available"
    )]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

impl fmt::Debug for KemSecretKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("KemSecretKey([redacted])")
    }
}

/// ML-KEM-1024 key pair.
pub struct KemKeyPair {
    /// Decapsulation (secret) key.
    secret_key: KemSecretKey,
    /// Encapsulation (public) key.
    public_key: KemPublicKey,
}

impl KemKeyPair {
    /// Constructs a key pair from its parts.
    #[must_use]
    pub const fn new(secret_key: KemSecretKey, public_key: KemPublicKey) -> Self {
        Self {
            secret_key,
            public_key,
        }
    }

    /// Returns the encapsulation (public) key.
    #[must_use]
    pub const fn public_key(&self) -> &KemPublicKey {
        &self.public_key
    }

    /// Returns the decapsulation (secret) key.
    #[must_use]
    pub const fn secret_key(&self) -> &KemSecretKey {
        &self.secret_key
    }
}

impl fmt::Debug for KemKeyPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KemKeyPair")
            .field("public_key", &self.public_key)
            .field("secret_key", &self.secret_key)
            .finish()
    }
}

/// ML-KEM-1024 ciphertext.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KemCiphertext(Vec<u8>);

impl KemCiphertext {
    /// Constructs a ciphertext from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the ciphertext is not
    /// [`ML_KEM_1024_CIPHERTEXT_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == ML_KEM_1024_CIPHERTEXT_LEN {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(Error::InvalidKeyLength {
                expected: ML_KEM_1024_CIPHERTEXT_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw ciphertext bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// Shared secret derived by a KEM. Zeroized on drop.
pub struct SharedSecret(Zeroizing<Vec<u8>>);

impl SharedSecret {
    /// Constructs a shared secret from zeroizing bytes.
    #[must_use]
    pub const fn new(bytes: Zeroizing<Vec<u8>>) -> Self {
        Self(bytes)
    }

    /// Borrows the shared secret bytes.
    #[must_use]
    #[allow(
        clippy::missing_const_for_fn,
        reason = "const deref through Zeroizing is not available"
    )]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

impl fmt::Debug for SharedSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SharedSecret([redacted])")
    }
}

/// ML-DSA-87 verifying (public) key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyingKey(Vec<u8>);

impl VerifyingKey {
    /// Constructs a verifying key from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the key is not
    /// [`ML_DSA_87_PUBLIC_KEY_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == ML_DSA_87_PUBLIC_KEY_LEN {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(Error::InvalidKeyLength {
                expected: ML_DSA_87_PUBLIC_KEY_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw public key bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// ML-DSA-87 expanded secret key. Zeroized on drop.
pub struct SigningKey(Zeroizing<Vec<u8>>);

impl SigningKey {
    /// Constructs a signing key from expanded raw private key bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the key is not
    /// [`crate::suite::ML_DSA_87_SECRET_KEY_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == crate::suite::ML_DSA_87_SECRET_KEY_LEN {
            Ok(Self(Zeroizing::new(bytes.to_vec())))
        } else {
            Err(Error::InvalidKeyLength {
                expected: crate::suite::ML_DSA_87_SECRET_KEY_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw secret key bytes.
    #[must_use]
    #[allow(
        clippy::missing_const_for_fn,
        reason = "const deref through Zeroizing is not available"
    )]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

impl fmt::Debug for SigningKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SigningKey([redacted])")
    }
}

/// ML-DSA-87 signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature(Vec<u8>);

impl Signature {
    /// Constructs a signature from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidSignatureLength`] if the signature is not
    /// [`ML_DSA_87_SIGNATURE_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() == ML_DSA_87_SIGNATURE_LEN {
            Ok(Self(bytes.to_vec()))
        } else {
            Err(Error::InvalidSignatureLength {
                expected: ML_DSA_87_SIGNATURE_LEN,
                actual: bytes.len(),
            })
        }
    }

    /// Borrows the raw signature bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// ML-DSA-87 key pair.
pub struct SignatureKeyPair {
    /// Signing (secret) key.
    secret_key: SigningKey,
    /// Verifying (public) key.
    public_key: VerifyingKey,
}

impl SignatureKeyPair {
    /// Constructs a key pair from its parts.
    #[must_use]
    pub const fn new(secret_key: SigningKey, public_key: VerifyingKey) -> Self {
        Self {
            secret_key,
            public_key,
        }
    }

    /// Returns the verifying (public) key.
    #[must_use]
    pub const fn public_key(&self) -> &VerifyingKey {
        &self.public_key
    }

    /// Returns the signing (secret) key.
    #[must_use]
    pub const fn secret_key(&self) -> &SigningKey {
        &self.secret_key
    }
}

impl fmt::Debug for SignatureKeyPair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SignatureKeyPair")
            .field("public_key", &self.public_key)
            .field("secret_key", &self.secret_key)
            .finish()
    }
}

/// AES-256-GCM key. Zeroized on drop.
pub struct AeadKey(Zeroizing<[u8; AES_256_KEY_LEN]>);

impl AeadKey {
    /// Constructs an AEAD key from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidKeyLength`] if the key is not
    /// [`AES_256_KEY_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let key: [u8; AES_256_KEY_LEN] = bytes.try_into().map_err(|_| Error::InvalidKeyLength {
            expected: AES_256_KEY_LEN,
            actual: bytes.len(),
        })?;
        Ok(Self(Zeroizing::new(key)))
    }

    /// Borrows the raw key bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8; AES_256_KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for AeadKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AeadKey([redacted])")
    }
}

/// AES-256-GCM nonce.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Nonce([u8; AES_256_GCM_NONCE_LEN]);

impl Nonce {
    /// Constructs a nonce from raw bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidNonceLength`] if the nonce is not
    /// [`AES_256_GCM_NONCE_LEN`] bytes long.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        let nonce: [u8; AES_256_GCM_NONCE_LEN] =
            bytes.try_into().map_err(|_| Error::InvalidNonceLength {
                expected: AES_256_GCM_NONCE_LEN,
                actual: bytes.len(),
            })?;
        Ok(Self(nonce))
    }

    /// Borrows the nonce bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; AES_256_GCM_NONCE_LEN] {
        &self.0
    }
}

/// AES-256-GCM ciphertext with the 16-byte authentication tag appended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiphertextWithTag(Vec<u8>);

impl CiphertextWithTag {
    /// Constructs ciphertext bytes from raw input.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidCiphertextLength`] if fewer than
    /// [`AES_256_GCM_TAG_LEN`] bytes were supplied.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() < AES_256_GCM_TAG_LEN {
            Err(Error::InvalidCiphertextLength {
                minimum: AES_256_GCM_TAG_LEN,
                actual: bytes.len(),
            })
        } else {
            Ok(Self(bytes.to_vec()))
        }
    }

    /// Constructs ciphertext bytes from an owned vector without copying.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidCiphertextLength`] if fewer than
    /// [`AES_256_GCM_TAG_LEN`] bytes were supplied.
    pub fn from_vec(bytes: Vec<u8>) -> Result<Self, Error> {
        if bytes.len() < AES_256_GCM_TAG_LEN {
            Err(Error::InvalidCiphertextLength {
                minimum: AES_256_GCM_TAG_LEN,
                actual: bytes.len(),
            })
        } else {
            Ok(Self(bytes))
        }
    }

    /// Consumes the ciphertext and returns its owned bytes without copying.
    #[must_use]
    pub fn into_vec(self) -> Vec<u8> {
        self.0
    }

    /// Borrows the ciphertext and tag bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// Incremental SHA-384 hasher backed by the primary provider.
pub struct Sha384Hasher {
    /// Underlying aws-lc-rs digest context.
    context: digest::Context,
}

impl fmt::Debug for Sha384Hasher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Sha384Hasher")
    }
}

impl Default for Sha384Hasher {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha384Hasher {
    /// Creates an incremental SHA-384 hasher.
    #[must_use]
    pub fn new() -> Self {
        Self {
            context: digest::Context::new(&digest::SHA384),
        }
    }

    /// Feeds additional bytes into the digest.
    pub fn update(&mut self, data: &[u8]) {
        self.context.update(data);
    }

    /// Finalizes the digest into a fixed 48-byte output.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] if the backend output length is
    /// unexpected.
    pub fn finalize(self) -> Result<[u8; SHA_384_LEN], Error> {
        let digest = self.context.finish();
        digest
            .as_ref()
            .try_into()
            .map_err(|_| Error::CryptographicFailure)
    }
}

/// Length marker implementing the HKDF output-length trait.
#[derive(Debug, Clone, Copy)]
struct OutputLen(usize);

impl KeyType for OutputLen {
    fn len(&self) -> usize {
        self.0
    }
}

/// Object-safe cryptographic provider bound to a suite.
pub trait Provider: fmt::Debug + Send + Sync {
    /// Generates a fresh ML-KEM key pair.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] on backend failure or
    /// [`Error::UnsupportedSuite`] for an unknown suite.
    fn kem_generate(&self, suite: &Suite) -> Result<KemKeyPair, Error>;

    /// Encapsulates a shared secret to a public key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::KeyRejected`] for invalid keys or
    /// [`Error::CryptographicFailure`] on backend failure.
    fn kem_encapsulate(
        &self,
        suite: &Suite,
        public_key: &KemPublicKey,
    ) -> Result<(KemCiphertext, SharedSecret), Error>;

    /// Decapsulates a ciphertext with a secret key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::KeyRejected`] for invalid keys or
    /// [`Error::CryptographicFailure`] on backend failure.
    fn kem_decapsulate(
        &self,
        suite: &Suite,
        secret_key: &KemSecretKey,
        ciphertext: &KemCiphertext,
    ) -> Result<SharedSecret, Error>;

    /// Generates a fresh ML-DSA key pair.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] on backend failure or
    /// [`Error::UnsupportedSuite`] for an unknown suite.
    fn signature_generate(&self, suite: &Suite) -> Result<SignatureKeyPair, Error>;

    /// Derives a deterministic ML-DSA key pair from a 32-byte seed.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidSeedLength`] for a wrong-length seed,
    /// [`Error::KeyRejected`] if the seed is rejected, or
    /// [`Error::CryptographicFailure`] on backend failure.
    fn signature_from_seed(&self, suite: &Suite, seed: &[u8]) -> Result<SignatureKeyPair, Error>;

    /// Imports an ML-DSA key pair from expanded raw private key bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::KeyRejected`] if the bytes are not a valid expanded
    /// private key.
    fn signature_from_bytes(
        &self,
        suite: &Suite,
        secret_bytes: &[u8],
    ) -> Result<SignatureKeyPair, Error>;

    /// Signs a message with ML-DSA-87.
    ///
    /// # Errors
    ///
    /// Returns [`Error::KeyRejected`] or [`Error::CryptographicFailure`].
    fn sign(
        &self,
        suite: &Suite,
        secret_key: &SigningKey,
        message: &[u8],
    ) -> Result<Signature, Error>;

    /// Verifies an ML-DSA-87 signature.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if the signature does not
    /// verify, or [`Error::KeyRejected`] for malformed keys.
    fn verify(
        &self,
        suite: &Suite,
        public_key: &VerifyingKey,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), Error>;

    /// Seals a plaintext with AES-256-GCM.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] on backend failure.
    fn aead_seal(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<CiphertextWithTag, Error>;

    /// Seals a plaintext and appends ciphertext plus tag to `out`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] on backend failure.
    fn aead_seal_into(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), Error> {
        let ciphertext = self.aead_seal(suite, key, nonce, aad, plaintext)?;
        out.extend_from_slice(ciphertext.as_bytes());
        Ok(())
    }

    /// Opens an AES-256-GCM ciphertext.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if authentication fails.
    fn aead_open(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &CiphertextWithTag,
    ) -> Result<Zeroizing<Vec<u8>>, Error>;

    /// Opens borrowed AES-256-GCM ciphertext-plus-tag bytes.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidCiphertextLength`] when fewer bytes than a tag
    /// are supplied, or [`Error::AuthenticationFailed`] if authentication
    /// fails.
    fn aead_open_bytes(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        let sealed = CiphertextWithTag::from_bytes(ciphertext)?;
        self.aead_open(suite, key, nonce, aad, &sealed)
    }

    /// Computes a digest with the selected hash algorithm.
    ///
    /// # Errors
    ///
    /// Returns [`Error::UnsupportedOperation`] for unsupported algorithms.
    fn hash(&self, algorithm: HashAlgorithm, data: &[u8]) -> Result<Vec<u8>, Error>;

    /// Derives key material with HKDF-SHA384 (extract then expand).
    ///
    /// # Errors
    ///
    /// Returns [`Error::HkdfOutputTooLong`] if `output_len` exceeds 12,240 bytes,
    /// or [`Error::CryptographicFailure`] if expansion fails.
    fn hkdf_sha384(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info: &[u8],
        output_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, Error>;
}

/// Returns an array of cryptographically secure random bytes from the primary
/// provider.
///
/// # Errors
///
/// Returns [`Error::CryptographicFailure`] if the system RNG fails.
pub fn random_array<const N: usize>() -> Result<[u8; N], Error> {
    let random = aws_lc_rs::rand::generate::<[u8; N]>(&aws_lc_rs::rand::SystemRandom::new())
        .map_err(|_| Error::CryptographicFailure)?;
    Ok(random.expose())
}

/// Fills `dest` with cryptographically secure random bytes from the primary
/// provider.
///
/// # Errors
///
/// Returns [`Error::CryptographicFailure`] if the system RNG fails.
pub fn random_bytes(dest: &mut [u8]) -> Result<(), Error> {
    aws_lc_rs::rand::fill(dest).map_err(|_| Error::CryptographicFailure)
}

/// Primary provider backed by aws-lc-rs.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct AwsLcProvider;

impl AwsLcProvider {
    /// Creates the provider.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Computes a fixed-size digest directly into a stack array.
    pub(crate) fn digest_array<const N: usize>(
        algorithm: HashAlgorithm,
        data: &[u8],
    ) -> Result<[u8; N], Error> {
        let digest = match algorithm {
            HashAlgorithm::Sha384 => digest::digest(&digest::SHA384, data),
            HashAlgorithm::Sha512 => digest::digest(&digest::SHA512, data),
        };
        digest
            .as_ref()
            .try_into()
            .map_err(|_| Error::CryptographicFailure)
    }

    /// Derives two HKDF-SHA384 outputs from a single extracted PRK.
    ///
    /// # Errors
    ///
    /// Returns [`Error::HkdfOutputTooLong`] if either output exceeds 12,240
    /// bytes, or [`Error::CryptographicFailure`] if expansion fails.
    #[allow(
        clippy::type_complexity,
        reason = "pair of zeroized HKDF outputs is clearer inline for callers"
    )]
    pub fn hkdf_sha384_pair(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info_a: &[u8],
        output_len_a: usize,
        info_b: &[u8],
        output_len_b: usize,
    ) -> Result<(Zeroizing<Vec<u8>>, Zeroizing<Vec<u8>>), Error> {
        if output_len_a > HKDF_SHA384_MAX_LEN {
            return Err(Error::HkdfOutputTooLong {
                requested: output_len_a,
                maximum: HKDF_SHA384_MAX_LEN,
            });
        }
        if output_len_b > HKDF_SHA384_MAX_LEN {
            return Err(Error::HkdfOutputTooLong {
                requested: output_len_b,
                maximum: HKDF_SHA384_MAX_LEN,
            });
        }
        let hkdf_salt = Salt::new(HKDF_SHA384, salt);
        let prk = hkdf_salt.extract(ikm);
        let derive = |info: &[u8], output_len: usize| -> Result<Zeroizing<Vec<u8>>, Error> {
            let info_slices = [info];
            let okm = prk
                .expand(&info_slices, OutputLen(output_len))
                .map_err(|_| Error::CryptographicFailure)?;
            let mut output = Zeroizing::new(vec![0_u8; output_len]);
            okm.fill(output.as_mut_slice())
                .map_err(|_| Error::CryptographicFailure)?;
            Ok(output)
        };
        let first = derive(info_a, output_len_a)?;
        let second = derive(info_b, output_len_b)?;
        Ok((first, second))
    }
}

/// Validates that the suite is fully supported by this provider.
fn ensure_v1(suite: &Suite) -> Result<(), Error> {
    if suite.id() == SuiteId::V1 {
        Ok(())
    } else {
        Err(Error::UnsupportedSuite(suite.id().get()))
    }
}

/// Converts a backend key-pair into our secret/public wrapper types.
fn key_pair_parts(key_pair: &PqdsaKeyPair) -> Result<SignatureKeyPair, Error> {
    let secret_bytes = key_pair
        .private_key()
        .as_raw_bytes()
        .map_err(|_| Error::CryptographicFailure)?;
    let secret_key = SigningKey::from_bytes(secret_bytes.as_ref())?;
    let public_key = VerifyingKey::from_bytes(key_pair.public_key().as_ref())?;
    Ok(SignatureKeyPair {
        secret_key,
        public_key,
    })
}

impl Provider for AwsLcProvider {
    fn kem_generate(&self, suite: &Suite) -> Result<KemKeyPair, Error> {
        ensure_v1(suite)?;
        let decapsulation =
            DecapsulationKey::generate(&ML_KEM_1024).map_err(|_| Error::CryptographicFailure)?;
        let secret_bytes = decapsulation
            .key_bytes()
            .map_err(|_| Error::CryptographicFailure)?;
        let public_bytes = decapsulation
            .encapsulation_key()
            .map_err(|_| Error::CryptographicFailure)?
            .key_bytes()
            .map_err(|_| Error::CryptographicFailure)?;
        let secret_key = KemSecretKey::from_bytes(secret_bytes.as_ref())?;
        let public_key = KemPublicKey::from_bytes(public_bytes.as_ref())?;
        Ok(KemKeyPair {
            secret_key,
            public_key,
        })
    }

    fn kem_encapsulate(
        &self,
        suite: &Suite,
        public_key: &KemPublicKey,
    ) -> Result<(KemCiphertext, SharedSecret), Error> {
        ensure_v1(suite)?;
        let key = EncapsulationKey::new(&ML_KEM_1024, public_key.as_bytes())
            .map_err(|_| Error::KeyRejected)?;
        let (ciphertext, secret) = key.encapsulate().map_err(|_| Error::CryptographicFailure)?;
        let kem_ciphertext = KemCiphertext::from_bytes(ciphertext.as_ref())?;
        if secret.as_ref().len() != ML_KEM_1024_SHARED_SECRET_LEN {
            return Err(Error::CryptographicFailure);
        }
        let shared_secret = SharedSecret(Zeroizing::new(secret.as_ref().to_vec()));
        Ok((kem_ciphertext, shared_secret))
    }

    fn kem_decapsulate(
        &self,
        suite: &Suite,
        secret_key: &KemSecretKey,
        ciphertext: &KemCiphertext,
    ) -> Result<SharedSecret, Error> {
        ensure_v1(suite)?;
        let key = DecapsulationKey::new(&ML_KEM_1024, secret_key.as_bytes())
            .map_err(|_| Error::KeyRejected)?;
        let secret = key
            .decapsulate(Ciphertext::from(ciphertext.as_bytes()))
            .map_err(|_| Error::CryptographicFailure)?;
        if secret.as_ref().len() != ML_KEM_1024_SHARED_SECRET_LEN {
            return Err(Error::CryptographicFailure);
        }
        Ok(SharedSecret(Zeroizing::new(secret.as_ref().to_vec())))
    }

    fn signature_generate(&self, suite: &Suite) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let key_pair =
            PqdsaKeyPair::generate(&ML_DSA_87_SIGNING).map_err(|_| Error::CryptographicFailure)?;
        key_pair_parts(&key_pair)
    }

    fn signature_from_seed(&self, suite: &Suite, seed: &[u8]) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        if seed.len() != ML_DSA_87_SEED_LEN {
            return Err(Error::InvalidSeedLength {
                expected: ML_DSA_87_SEED_LEN,
                actual: seed.len(),
            });
        }
        let key_pair =
            PqdsaKeyPair::from_seed(&ML_DSA_87_SIGNING, seed).map_err(|_| Error::KeyRejected)?;
        key_pair_parts(&key_pair)
    }

    fn signature_from_bytes(
        &self,
        suite: &Suite,
        secret_bytes: &[u8],
    ) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let key_pair = PqdsaKeyPair::from_raw_private_key(&ML_DSA_87_SIGNING, secret_bytes)
            .map_err(|_| Error::KeyRejected)?;
        key_pair_parts(&key_pair)
    }

    fn sign(
        &self,
        suite: &Suite,
        secret_key: &SigningKey,
        message: &[u8],
    ) -> Result<Signature, Error> {
        ensure_v1(suite)?;
        let key_pair =
            PqdsaKeyPair::from_raw_private_key(&ML_DSA_87_SIGNING, secret_key.as_bytes())
                .map_err(|_| Error::KeyRejected)?;
        let mut signature_bytes = vec![0_u8; ML_DSA_87_SIGNATURE_LEN];
        let written = key_pair
            .sign(message, &mut signature_bytes)
            .map_err(|_| Error::CryptographicFailure)?;
        if written != ML_DSA_87_SIGNATURE_LEN {
            return Err(Error::CryptographicFailure);
        }
        Signature::from_bytes(&signature_bytes)
    }

    fn verify(
        &self,
        suite: &Suite,
        public_key: &VerifyingKey,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), Error> {
        ensure_v1(suite)?;
        let verifier = UnparsedPublicKey::new(&ML_DSA_87, public_key.as_bytes());
        verifier
            .verify(message, signature.as_bytes())
            .map_err(|_| Error::AuthenticationFailed)
    }

    fn aead_seal(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
    ) -> Result<CiphertextWithTag, Error> {
        ensure_v1(suite)?;
        let unbound = UnboundKey::new(&AES_256_GCM, key.as_bytes())
            .map_err(|_| Error::CryptographicFailure)?;
        let sealing_key = LessSafeKey::new(unbound);
        let capacity = plaintext
            .len()
            .checked_add(AES_256_GCM_TAG_LEN)
            .ok_or(Error::CryptographicFailure)?;
        let mut in_out = Vec::with_capacity(capacity);
        in_out.extend_from_slice(plaintext);
        sealing_key
            .seal_in_place_append_tag(
                AwsNonce::assume_unique_for_key(*nonce.as_bytes()),
                Aad::from(aad),
                &mut in_out,
            )
            .map_err(|_| Error::CryptographicFailure)?;
        CiphertextWithTag::from_vec(in_out)
    }

    fn aead_seal_into(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        plaintext: &[u8],
        out: &mut Vec<u8>,
    ) -> Result<(), Error> {
        ensure_v1(suite)?;
        let total = plaintext
            .len()
            .checked_add(AES_256_GCM_TAG_LEN)
            .ok_or(Error::CryptographicFailure)?;
        out.reserve(total);
        let start = out.len();
        out.extend_from_slice(plaintext);
        let end = out.len();
        let unbound = UnboundKey::new(&AES_256_GCM, key.as_bytes())
            .map_err(|_| Error::CryptographicFailure)?;
        let sealing_key = LessSafeKey::new(unbound);
        let tag = {
            let Some(ciphertext_slice) = out.get_mut(start..end) else {
                return Err(Error::CryptographicFailure);
            };
            sealing_key
                .seal_in_place_separate_tag(
                    AwsNonce::assume_unique_for_key(*nonce.as_bytes()),
                    Aad::from(aad),
                    ciphertext_slice,
                )
                .map_err(|_| Error::CryptographicFailure)?
        };
        out.extend_from_slice(tag.as_ref());
        Ok(())
    }

    fn aead_open(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &CiphertextWithTag,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        self.aead_open_bytes(suite, key, nonce, aad, ciphertext.as_bytes())
    }

    fn aead_open_bytes(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        ensure_v1(suite)?;
        if ciphertext.len() < AES_256_GCM_TAG_LEN {
            return Err(Error::InvalidCiphertextLength {
                minimum: AES_256_GCM_TAG_LEN,
                actual: ciphertext.len(),
            });
        }
        let unbound = UnboundKey::new(&AES_256_GCM, key.as_bytes())
            .map_err(|_| Error::CryptographicFailure)?;
        let opening_key = LessSafeKey::new(unbound);
        let mut in_out = Zeroizing::new(ciphertext.to_vec());
        let plaintext_len = opening_key
            .open_in_place(
                AwsNonce::assume_unique_for_key(*nonce.as_bytes()),
                Aad::from(aad),
                &mut in_out,
            )
            .map_err(|_| Error::AuthenticationFailed)?
            .len();
        in_out.truncate(plaintext_len);
        Ok(in_out)
    }

    fn hash(&self, algorithm: HashAlgorithm, data: &[u8]) -> Result<Vec<u8>, Error> {
        match algorithm {
            HashAlgorithm::Sha384 => {
                Ok(Self::digest_array::<SHA_384_LEN>(algorithm, data)?.to_vec())
            }
            HashAlgorithm::Sha512 => {
                Ok(Self::digest_array::<SHA_512_LEN>(algorithm, data)?.to_vec())
            }
        }
    }

    fn hkdf_sha384(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info: &[u8],
        output_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        if output_len > HKDF_SHA384_MAX_LEN {
            return Err(Error::HkdfOutputTooLong {
                requested: output_len,
                maximum: HKDF_SHA384_MAX_LEN,
            });
        }
        let hkdf_salt = Salt::new(HKDF_SHA384, salt);
        let prk = hkdf_salt.extract(ikm);
        let info_slices = [info];
        let okm = prk
            .expand(&info_slices, OutputLen(output_len))
            .map_err(|_| Error::CryptographicFailure)?;
        let mut output = Zeroizing::new(vec![0_u8; output_len]);
        okm.fill(output.as_mut_slice())
            .map_err(|_| Error::CryptographicFailure)?;
        Ok(output)
    }
}
