//! Identity keypair operations built on Suite v1.

use crate::error::Error;
use crate::provider::{AwsLcProvider, Provider, Signature, SignatureKeyPair, VerifyingKey};
use crate::suite::Suite;

/// Generates an ML-DSA-87 identity keypair from system randomness.
///
/// # Errors
///
/// Returns an error if the cryptographic backend fails.
pub fn generate_identity() -> Result<SignatureKeyPair, Error> {
    AwsLcProvider::new().signature_generate(&Suite::V1)
}

/// Derives an ML-DSA-87 identity keypair deterministically from a seed.
///
/// # Errors
///
/// Returns [`Error::InvalidSeedLength`] if the seed is not 32 bytes, or
/// [`Error::KeyRejected`] if the backend rejects it.
pub fn identity_from_seed(seed: &[u8]) -> Result<SignatureKeyPair, Error> {
    AwsLcProvider::new().signature_from_seed(&Suite::V1, seed)
}

/// Signs a message with an ML-DSA-87 secret key.
///
/// # Errors
///
/// Returns an error if the key is rejected or the backend fails.
pub fn sign(secret_key: &crate::provider::SigningKey, message: &[u8]) -> Result<Signature, Error> {
    AwsLcProvider::new().sign(&Suite::V1, secret_key, message)
}

/// Verifies an ML-DSA-87 signature.
///
/// # Errors
///
/// Returns [`Error::AuthenticationFailed`] if verification fails.
pub fn verify(
    public_key: &VerifyingKey,
    message: &[u8],
    signature: &Signature,
) -> Result<(), Error> {
    AwsLcProvider::new().verify(&Suite::V1, public_key, message, signature)
}
