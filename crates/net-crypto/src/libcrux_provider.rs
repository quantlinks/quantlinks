// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Secondary provider backed by libcrux ML-KEM-1024 and ML-DSA-87.

use core::fmt;
use zeroize::Zeroizing;

use libcrux_ml_dsa::ml_dsa_87::{
    self, MLDSA87Signature, MLDSA87SigningKey, MLDSA87VerificationKey,
};
use libcrux_ml_kem::mlkem1024::{
    self, MlKem1024Ciphertext, MlKem1024PrivateKey, MlKem1024PublicKey,
};

use crate::error::Error;
use crate::provider::{
    AeadKey, AwsLcProvider, CiphertextWithTag, KemCiphertext, KemKeyPair, KemPublicKey,
    KemSecretKey, Nonce, Provider, SharedSecret, Signature, SignatureKeyPair, SigningKey,
    VerifyingKey,
};
use crate::suite::{
    HashAlgorithm, ML_DSA_87_SEED_LEN, ML_DSA_87_SIGNATURE_LEN, ML_KEM_1024_SHARED_SECRET_LEN,
    Suite, SuiteId,
};

/// Key generation seed length for ML-KEM-1024 (d || z).
const ML_KEM_SEED_LEN: usize = 64;
/// Encapsulation randomness length for ML-KEM-1024.
const ML_KEM_M_LEN: usize = 32;

/// Secondary provider backed by libcrux's formally verified implementations.
#[derive(Debug, Clone, Copy, Default)]
#[non_exhaustive]
pub struct LibcruxProvider;

impl LibcruxProvider {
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

/// Converts a libcrux keypair into our signature keypair wrapper.
fn signing_pair_from_keypair(kp: &ml_dsa_87::MLDSA87KeyPair) -> Result<SignatureKeyPair, Error> {
    let secret_key = SigningKey::from_bytes(kp.signing_key.as_slice())?;
    let public_key = VerifyingKey::from_bytes(kp.verification_key.as_slice())?;
    Ok(SignatureKeyPair::new(secret_key, public_key))
}

impl Provider for LibcruxProvider {
    fn kem_generate(&self, suite: &Suite) -> Result<KemKeyPair, Error> {
        ensure_v1(suite)?;
        let seed = random_array::<ML_KEM_SEED_LEN>()?;
        let keypair = mlkem1024::generate_key_pair(seed);
        let secret_key = KemSecretKey::from_bytes(keypair.sk().as_slice())?;
        let public_key = KemPublicKey::from_bytes(keypair.pk().as_slice())?;
        Ok(KemKeyPair::new(secret_key, public_key))
    }

    fn kem_encapsulate(
        &self,
        suite: &Suite,
        public_key: &KemPublicKey,
    ) -> Result<(KemCiphertext, SharedSecret), Error> {
        ensure_v1(suite)?;
        let key =
            MlKem1024PublicKey::try_from(public_key.as_bytes()).map_err(|_| Error::KeyRejected)?;
        let randomness = random_array::<ML_KEM_M_LEN>()?;
        let (libcrux_ciphertext, shared) = mlkem1024::encapsulate(&key, randomness);
        if shared.len() != ML_KEM_1024_SHARED_SECRET_LEN {
            return Err(Error::CryptographicFailure);
        }
        let ciphertext = KemCiphertext::from_bytes(libcrux_ciphertext.as_slice())?;
        Ok((
            ciphertext,
            SharedSecret::new(Zeroizing::new(shared.to_vec())),
        ))
    }

    fn kem_decapsulate(
        &self,
        suite: &Suite,
        secret_key: &KemSecretKey,
        ciphertext: &KemCiphertext,
    ) -> Result<SharedSecret, Error> {
        ensure_v1(suite)?;
        let key =
            MlKem1024PrivateKey::try_from(secret_key.as_bytes()).map_err(|_| Error::KeyRejected)?;
        let libcrux_ciphertext =
            MlKem1024Ciphertext::try_from(ciphertext.as_bytes()).map_err(|_| Error::KeyRejected)?;
        let shared = mlkem1024::decapsulate(&key, &libcrux_ciphertext);
        Ok(SharedSecret::new(Zeroizing::new(shared.to_vec())))
    }

    fn signature_generate(&self, suite: &Suite) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let seed = random_array::<ML_DSA_87_SEED_LEN>()?;
        let keypair = ml_dsa_87::generate_key_pair(seed);
        signing_pair_from_keypair(&keypair)
    }

    fn signature_from_seed(
        &self,
        suite: &Suite,
        seed_bytes: &[u8],
    ) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        let seed: [u8; ML_DSA_87_SEED_LEN] =
            seed_bytes
                .try_into()
                .map_err(|_| Error::InvalidSeedLength {
                    expected: ML_DSA_87_SEED_LEN,
                    actual: seed_bytes.len(),
                })?;
        let keypair = ml_dsa_87::generate_key_pair(seed);
        signing_pair_from_keypair(&keypair)
    }

    fn signature_from_bytes(
        &self,
        suite: &Suite,
        _secret_bytes: &[u8],
    ) -> Result<SignatureKeyPair, Error> {
        ensure_v1(suite)?;
        // libcrux does not expose verification-key derivation from an expanded
        // signing key; import from a seed instead.
        Err(Error::UnsupportedOperation)
    }

    fn sign(
        &self,
        suite: &Suite,
        secret_key: &SigningKey,
        message: &[u8],
    ) -> Result<Signature, Error> {
        ensure_v1(suite)?;
        let bytes: [u8; crate::suite::ML_DSA_87_SECRET_KEY_LEN] = secret_key
            .as_bytes()
            .try_into()
            .map_err(|_| Error::InvalidKeyLength {
                expected: crate::suite::ML_DSA_87_SECRET_KEY_LEN,
                actual: secret_key.as_bytes().len(),
            })?;
        let signing_key = MLDSA87SigningKey::new(bytes);
        let signature = ml_dsa_87::sign(&signing_key, message, &[], [0_u8; 32])
            .map_err(|_| Error::CryptographicFailure)?;
        if signature.as_slice().len() != ML_DSA_87_SIGNATURE_LEN {
            return Err(Error::CryptographicFailure);
        }
        Signature::from_bytes(signature.as_slice())
    }

    fn verify(
        &self,
        suite: &Suite,
        public_key: &VerifyingKey,
        message: &[u8],
        signature: &Signature,
    ) -> Result<(), Error> {
        ensure_v1(suite)?;
        let key_bytes: [u8; crate::suite::ML_DSA_87_PUBLIC_KEY_LEN] = public_key
            .as_bytes()
            .try_into()
            .map_err(|_| Error::InvalidKeyLength {
                expected: crate::suite::ML_DSA_87_PUBLIC_KEY_LEN,
                actual: public_key.as_bytes().len(),
            })?;
        let sig_bytes: [u8; ML_DSA_87_SIGNATURE_LEN] =
            signature
                .as_bytes()
                .try_into()
                .map_err(|_| Error::InvalidSignatureLength {
                    expected: ML_DSA_87_SIGNATURE_LEN,
                    actual: signature.as_bytes().len(),
                })?;
        let verification_key = MLDSA87VerificationKey::new(key_bytes);
        let verification_signature = MLDSA87Signature::new(sig_bytes);
        ml_dsa_87::verify(&verification_key, message, &[], &verification_signature)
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

impl fmt::Display for LibcruxProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("libcrux")
    }
}
