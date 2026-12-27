// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Secondary provider backed by `RustCrypto` `ml-kem` and `ml-dsa`.

use core::fmt;
use ml_dsa::signature::{Keypair as _, SignatureEncoding as _, Signer as _, Verifier as _};
use ml_dsa::{
    EncodedSignature, EncodedVerifyingKey, ExpandedSigningKey, ExpandedSigningKeyBytes, MlDsa87,
    Seed as DsaSeed, Signature as RcSignature, SigningKey as RcSigningKey,
    VerifyingKey as RcVerifyingKey,
};
#[allow(
    deprecated,
    reason = "expanded key encoding is still the Suite v1 key representation"
)]
use ml_kem::ExpandedKeyEncoding as _;
use ml_kem::ml_kem_1024::{
    Ciphertext as RcCiphertext, DecapsulationKey as RcDecapsulationKey,
    EncapsulationKey as RcEncapsulationKey,
};
use ml_kem::{
    B32 as KemB32, Decapsulate as _, ExpandedDecapsulationKey, Key as KemKey, KeyExport as _,
    MlKem1024, Seed as KemSeed,
};
use zeroize::Zeroizing;

use crate::error::Error;
use crate::provider::{
    AeadKey, AwsLcProvider, CiphertextWithTag, KemCiphertext, KemKeyPair, KemPublicKey,
    KemSecretKey, Nonce, Provider, SharedSecret, Signature, SignatureKeyPair, SigningKey,
    VerifyingKey,
};
use crate::suite::{
    HashAlgorithm, ML_DSA_87_SECRET_KEY_LEN, ML_DSA_87_SEED_LEN, ML_DSA_87_SIGNATURE_LEN,
    ML_KEM_1024_SHARED_SECRET_LEN, Suite, SuiteId,
};

/// Key generation seed length for ML-KEM-1024 (d || z).
const ML_KEM_SEED_LEN: usize = 64;

/// Secondary provider backed by `RustCrypto`'s pure-Rust implementations.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct RustCryptoProvider;

impl RustCryptoProvider {
    /// Creates the provider.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

/// Validates the suite is Suite v1.
fn ensure_v1(suite: &Suite) -> Result<(), Error> {
    if suite.id() == SuiteId::V1 {
        Ok(())
    } else {
        Err(Error::UnsupportedSuite(suite.id().get()))
    }
}

/// Fills a fixed-size array with secure random bytes.
fn random_array<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0_u8; N];
    aws_lc_rs::rand::fill(&mut bytes).map_err(|_| Error::CryptographicFailure)?;
    Ok(bytes)
}

#[allow(
    deprecated,
    reason = "expanded key encoding is still the Suite v1 key representation"
)]
/// Reconstructs a `RustCrypto` decapsulation key from expanded bytes.
fn decapsulation_from_expanded(
    expanded: &ExpandedDecapsulationKey<MlKem1024>,
) -> Result<RcDecapsulationKey, Error> {
    RcDecapsulationKey::from_expanded_bytes(expanded).map_err(|_| Error::KeyRejected)
}

/// Converts a `RustCrypto` signing key into our signature keypair wrapper.
fn signing_pair_from_signing_key(
    signing_key: &RcSigningKey<MlDsa87>,
) -> Result<SignatureKeyPair, Error> {
    let seed = signing_key.to_seed();
    let expanded = ExpandedSigningKey::<MlDsa87>::from_seed(&seed);
    #[allow(
        deprecated,
        reason = "expanded key encoding is still the Suite v1 key representation"
    )]
    let expanded_bytes = expanded.to_expanded();
    let secret_key = SigningKey::from_bytes(expanded_bytes.as_ref())?;
    let public_key = VerifyingKey::from_bytes(signing_key.verifying_key().encode().as_ref())?;
    Ok(SignatureKeyPair::new(secret_key, public_key))
}

impl Provider for RustCryptoProvider {
    fn kem_generate(&self, suite: &Suite) -> Result<KemKeyPair, Error> {
        ensure_v1(suite)?;
        let seed_bytes = random_array::<ML_KEM_SEED_LEN>()?;
        let seed: KemSeed = seed_bytes
            .as_slice()
            .try_into()
            .map_err(|_| Error::CryptographicFailure)?;
        let decapsulation = RcDecapsulationKey::from_seed(seed);
        #[allow(
            deprecated,
            reason = "expanded key encoding is still the Suite v1 key representation"
        )]
        let expanded = decapsulation.to_expanded_bytes();
        let public = decapsulation.encapsulation_key().to_bytes();
        let secret_key = KemSecretKey::from_bytes(expanded.as_ref())?;
        let public_key = KemPublicKey::from_bytes(public.as_ref())?;
        Ok(KemKeyPair::new(secret_key, public_key))
    }

    fn kem_encapsulate(
        &self,
        suite: &Suite,
        public_key: &KemPublicKey,
    ) -> Result<(KemCiphertext, SharedSecret), Error> {
        ensure_v1(suite)?;
        let key_array: KemKey<RcEncapsulationKey> = public_key
            .as_bytes()
            .try_into()
            .map_err(|_| Error::KeyRejected)?;
        let key = RcEncapsulationKey::new(&key_array).map_err(|_| Error::KeyRejected)?;
        let m_bytes = random_array::<32>()?;
        let m: KemB32 = m_bytes
            .as_slice()
            .try_into()
            .map_err(|_| Error::CryptographicFailure)?;
        let (rust_ciphertext, shared) = key.encapsulate_deterministic(&m);
        let ciphertext = KemCiphertext::from_bytes(rust_ciphertext.as_ref())?;
        if shared.len() != ML_KEM_1024_SHARED_SECRET_LEN {
            return Err(Error::CryptographicFailure);
        }
        let shared_bytes: &[u8] = shared.as_ref();
        Ok((
            ciphertext,
            SharedSecret::new(Zeroizing::new(shared_bytes.to_vec())),
        ))
    }

    fn kem_decapsulate(
        &self,
        suite: &Suite,
        secret_key: &KemSecretKey,
        ciphertext: &KemCiphertext,
    ) -> Result<SharedSecret, Error> {
        ensure_v1(suite)?;
        let expanded: ExpandedDecapsulationKey<MlKem1024> = secret_key
            .as_bytes()
            .try_into()
            .map_err(|_| Error::KeyRejected)?;
        let decapsulation = decapsulation_from_expanded(&expanded)?;
        let rust_ciphertext: RcCiphertext = ciphertext
            .as_bytes()
            .try_into()
            .map_err(|_| Error::KeyRejected)?;
        let shared = decapsulation.decapsulate(&rust_ciphertext);
        let shared_bytes: &[u8] = shared.as_ref();
        Ok(SharedSecret::new(Zeroizing::new(shared_bytes.to_vec())))
    }

    fn signature_generate(&self, suite: &Suite) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let seed_bytes = random_array::<ML_DSA_87_SEED_LEN>()?;
        let seed: DsaSeed = seed_bytes
            .as_slice()
            .try_into()
            .map_err(|_| Error::CryptographicFailure)?;
        let signing_key = RcSigningKey::<MlDsa87>::from_seed(&seed);
        signing_pair_from_signing_key(&signing_key)
    }

    fn signature_from_seed(&self, suite: &Suite, seed: &[u8]) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let seed_array: DsaSeed = seed.try_into().map_err(|_| Error::InvalidSeedLength {
            expected: ML_DSA_87_SEED_LEN,
            actual: seed.len(),
        })?;
        let signing_key = RcSigningKey::<MlDsa87>::from_seed(&seed_array);
        signing_pair_from_signing_key(&signing_key)
    }

    fn signature_from_bytes(
        &self,
        suite: &Suite,
        secret_bytes: &[u8],
    ) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let expanded_bytes: ExpandedSigningKeyBytes<MlDsa87> =
            secret_bytes.try_into().map_err(|_| Error::KeyRejected)?;
        #[allow(
            deprecated,
            reason = "expanded key encoding is still the Suite v1 key representation"
        )]
        let expanded = ExpandedSigningKey::<MlDsa87>::from_expanded(&expanded_bytes);
        let public = expanded.verifying_key().encode();
        let secret_key = SigningKey::from_bytes(secret_bytes)?;
        let public_key = VerifyingKey::from_bytes(public.as_ref())?;
        Ok(SignatureKeyPair::new(secret_key, public_key))
    }

    fn sign(
        &self,
        suite: &Suite,
        secret_key: &SigningKey,
        message: &[u8],
    ) -> Result<Signature, Error> {
        ensure_v1(suite)?;
        let bytes: ExpandedSigningKeyBytes<MlDsa87> =
            secret_key
                .as_bytes()
                .try_into()
                .map_err(|_| Error::InvalidKeyLength {
                    expected: ML_DSA_87_SECRET_KEY_LEN,
                    actual: secret_key.as_bytes().len(),
                })?;
        #[allow(
            deprecated,
            reason = "expanded key encoding is still the Suite v1 key representation"
        )]
        let expanded = ExpandedSigningKey::<MlDsa87>::from_expanded(&bytes);
        let signature = expanded
            .try_sign(message)
            .map_err(|_| Error::CryptographicFailure)?;
        let encoded = signature.to_bytes();
        if encoded.len() != ML_DSA_87_SIGNATURE_LEN {
            return Err(Error::CryptographicFailure);
        }
        Signature::from_bytes(encoded.as_ref())
    }

    fn verify(
        &self,
        suite: &Suite,
        public_key: &VerifyingKey,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), Error> {
        ensure_v1(suite)?;
        let pk_bytes: EncodedVerifyingKey<MlDsa87> = public_key
            .as_bytes()
            .try_into()
            .map_err(|_| Error::KeyRejected)?;
        let verifying_key = RcVerifyingKey::<MlDsa87>::decode(&pk_bytes);
        let sig_bytes: EncodedSignature<MlDsa87> =
            signature
                .as_bytes()
                .try_into()
                .map_err(|_| Error::InvalidSignatureLength {
                    expected: ML_DSA_87_SIGNATURE_LEN,
                    actual: signature.as_bytes().len(),
                })?;
        let decoded_signature =
            RcSignature::<MlDsa87>::decode(&sig_bytes).ok_or(Error::AuthenticationFailed)?;
        verifying_key
            .verify(message, &decoded_signature)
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
        AwsLcProvider::new().aead_seal(suite, key, nonce, aad, plaintext)
    }

    fn aead_open(
        &self,
        suite: &Suite,
        key: &AeadKey,
        nonce: &Nonce,
        aad: &[u8],
        ciphertext: &CiphertextWithTag,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        AwsLcProvider::new().aead_open(suite, key, nonce, aad, ciphertext)
    }

    fn hash(&self, algorithm: HashAlgorithm, data: &[u8]) -> Result<Vec<u8>, Error> {
        AwsLcProvider::new().hash(algorithm, data)
    }

    fn hkdf_sha384(
        &self,
        salt: &[u8],
        ikm: &[u8],
        info: &[u8],
        output_len: usize,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        AwsLcProvider::new().hkdf_sha384(salt, ikm, info, output_len)
    }
}

impl fmt::Display for RustCryptoProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("rustcrypto")
    }
}
