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

/// SHA-384 HMAC block size in bytes.
const SHA384_BLOCK_LEN: usize = 128;

/// Computes HMAC-SHA384.
///
/// Key and pad buffers are zeroized on drop.
///
/// # Errors
///
/// Returns [`Error::CryptographicFailure`] if the hash backend fails.
pub fn hmac_sha384(key: &[u8], data: &[u8]) -> Result<[u8; SHA_384_LEN], Error> {
    let mut block_key = Zeroizing::new([0_u8; SHA384_BLOCK_LEN]);
    if key.len() > SHA384_BLOCK_LEN {
        let hashed = Zeroizing::new(sha384(key)?);
        if let Some(slot) = block_key.get_mut(..hashed.len()) {
            slot.copy_from_slice(hashed.as_slice());
        }
    } else if let Some(slot) = block_key.get_mut(..key.len()) {
        slot.copy_from_slice(key);
    }
    let mut inner = Zeroizing::new(Vec::with_capacity(
        SHA384_BLOCK_LEN.saturating_add(data.len()),
    ));
    inner.extend(block_key.iter().map(|byte| byte ^ 0x36));
    inner.extend_from_slice(data);
    let inner_hash = Zeroizing::new(sha384(&inner)?);
    let mut outer = Zeroizing::new(Vec::with_capacity(
        SHA384_BLOCK_LEN.saturating_add(inner_hash.len()),
    ));
    outer.extend(block_key.iter().map(|byte| byte ^ 0x5c));
    outer.extend_from_slice(inner_hash.as_slice());
    sha384(&outer)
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
