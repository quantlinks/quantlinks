// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! ML-DSA-87 signing keys used by owners, applications, and devices.

use net_crypto::{SignatureKeyPair, generate_identity, sign, verify};

use crate::error::AccessError;

/// Raw public key bytes. The type is serializable metadata, never secret.
#[derive(
    Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub struct PublicKey(Vec<u8>);

impl PublicKey {
    /// Constructs a public key from provider-encoded verifying-key bytes.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Invalid`] when the provider rejects the key.
    pub fn new(bytes: Vec<u8>) -> Result<Self, AccessError> {
        let key = net_crypto::VerifyingKey::from_bytes(&bytes)?;
        Ok(Self(key.as_bytes().to_vec()))
    }

    /// Borrows the encoded public key.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }

    /// Returns a short, non-secret identifier suitable for labels and storage.
    #[must_use]
    pub fn identifier(&self) -> String {
        hex(&net_crypto::hash::sha384(&self.0).unwrap_or([0; 48]))
    }

    fn verifying_key(&self) -> Result<net_crypto::VerifyingKey, AccessError> {
        Ok(net_crypto::VerifyingKey::from_bytes(&self.0)?)
    }
}

/// Raw signature bytes.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SignatureBytes(Vec<u8>);

impl SignatureBytes {
    /// Constructs signature bytes from encoded ML-DSA-87 signature material.
    #[must_use]
    pub const fn from_bytes(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }

    /// Borrows the encoded signature.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        self.0.as_slice()
    }
}

/// Signing keypair held by an owner, application, or device.
pub struct KeyPair {
    inner: SignatureKeyPair,
}

impl core::fmt::Debug for KeyPair {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter
            .debug_struct("KeyPair")
            .field("public", &self.public_key())
            .finish_non_exhaustive()
    }
}

impl KeyPair {
    /// Generates a fresh ML-DSA-87 keypair.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Crypto`] when the provider fails.
    pub fn generate() -> Result<Self, AccessError> {
        Ok(Self {
            inner: generate_identity()?,
        })
    }

    /// Serializes the expanded signing key for user-only durable custody. The
    /// returned bytes are secret; callers must store them in a mode-0600 file
    /// or a platform keystore.
    ///
    /// # Errors
    ///
    /// Returns a cryptographic validation failure for malformed key material.
    pub fn encode_secret(&self) -> Result<Vec<u8>, AccessError> {
        let public = net_crypto::VerifyingKey::from_bytes(self.inner.public_key().as_bytes())?;
        let encoded = serde_json::to_vec(&(self.inner.secret_key().as_bytes(), public.as_bytes()))?;
        Ok(encoded)
    }

    /// Restores a keypair from bytes produced by [`KeyPair::encode_secret`].
    ///
    /// # Errors
    ///
    /// Returns a serialization or cryptographic validation failure.
    pub fn decode_secret(bytes: &[u8]) -> Result<Self, AccessError> {
        let (secret_bytes, public_bytes): (Vec<u8>, Vec<u8>) = serde_json::from_slice(bytes)?;
        let secret = net_crypto::SigningKey::from_bytes(&secret_bytes)?;
        let public = net_crypto::VerifyingKey::from_bytes(&public_bytes)?;
        Ok(Self {
            inner: SignatureKeyPair::new(secret, public),
        })
    }

    /// Wraps a signing keypair obtained from platform or passphrase keystore
    /// custody. The key must already be protected by that keystore.
    #[must_use]
    pub const fn from_signing_keypair(inner: SignatureKeyPair) -> Self {
        Self { inner }
    }

    /// Duplicates the keypair in memory for an owner component that needs the
    /// same authority for signing and verification services.
    ///
    /// # Errors
    ///
    /// Returns a provider key-validation failure.
    pub fn duplicate(&self) -> Result<Self, AccessError> {
        let secret = net_crypto::SigningKey::from_bytes(self.inner.secret_key().as_bytes())?;
        let public = net_crypto::VerifyingKey::from_bytes(self.inner.public_key().as_bytes())?;
        Ok(Self {
            inner: SignatureKeyPair::new(secret, public),
        })
    }

    /// Returns the public half.
    #[must_use]
    pub fn public_key(&self) -> PublicKey {
        PublicKey(self.inner.public_key().as_bytes().to_vec())
    }

    /// Signs a domain-separated message.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Crypto`] when signing fails.
    pub fn sign(&self, message: &[u8]) -> Result<SignatureBytes, AccessError> {
        Ok(SignatureBytes(
            sign(self.inner.secret_key(), message)?.as_bytes().to_vec(),
        ))
    }
}

/// Verifies a signature over a domain-separated message.
///
/// # Errors
///
/// Returns [`AccessError::Authentication`] when the signature is invalid.
pub fn verify_signature(
    public_key: &PublicKey,
    message: &[u8],
    signature: &SignatureBytes,
) -> Result<(), AccessError> {
    let key = public_key.verifying_key()?;
    let decoded = net_crypto::Signature::from_bytes(signature.as_bytes())?;
    verify(&key, message, &decoded).map_err(|_| AccessError::Authentication)
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        if write!(output, "{byte:02x}").is_err() {
            break;
        }
    }
    output
}

/// Lowercase hex encoding for non-secret identifiers and file names.
#[must_use]
pub fn hex_bytes_for_platform(bytes: &[u8]) -> String {
    hex(bytes)
}
