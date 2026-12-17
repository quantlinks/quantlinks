//! Hashing and key derivation helpers.

use zeroize::Zeroizing;

use crate::error::Error;
use crate::provider::{AwsLcProvider, Provider};
use crate::suite::{HashAlgorithm, SHA_384_LEN, SHA_512_LEN};

/// Computes a SHA-384 digest.
///
/// # Errors
///
/// Returns [`Error::CryptographicFailure`] if conversion of the backend output
/// fails.
pub fn sha384(data: &[u8]) -> Result<[u8; SHA_384_LEN], Error> {
    let digest = AwsLcProvider::new().hash(HashAlgorithm::Sha384, data)?;
    digest.try_into().map_err(|_| Error::CryptographicFailure)
}

/// Computes a SHA-512 digest.
///
/// # Errors
///
/// Returns [`Error::CryptographicFailure`] if conversion of the backend output
/// fails.
pub fn sha512(data: &[u8]) -> Result<[u8; SHA_512_LEN], Error> {
    let digest = AwsLcProvider::new().hash(HashAlgorithm::Sha512, data)?;
    digest.try_into().map_err(|_| Error::CryptographicFailure)
}

/// Derives key material with HKDF-SHA384.
///
/// # Errors
///
/// Returns [`Error::HkdfOutputTooLong`] if `output_len` exceeds 12,240 bytes,
/// or [`Error::CryptographicFailure`] if the backend fails.
pub fn hkdf_sha384(
    salt: &[u8],
    ikm: &[u8],
    info: &[u8],
    output_len: usize,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    AwsLcProvider::new().hkdf_sha384(salt, ikm, info, output_len)
}
