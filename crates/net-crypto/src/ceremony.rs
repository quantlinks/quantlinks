// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Off-air E0 trust ceremony bundle and ceremony key derivation helpers.

use zeroize::Zeroizing;

use crate::error::Error;
use crate::hash::{hkdf_sha384, sha384};
use crate::identity::{DidDocument, ShortHandle, sign, verify};
use crate::provider::{
    AwsLcProvider, KemKeyPair, KemPublicKey, Provider, SharedSecret, Signature, SignatureKeyPair,
    VerifyingKey,
};
use crate::recovery::SignedRecoveryPolicy;
use crate::suite::Suite;

/// Domain separator for ceremony bundle signatures.
const CEREMONY_DOMAIN: &[u8] = b"quantlinks.ceremony.bundle.v1";
/// HKDF info string for deriving an E0 ceremony session key.
const CEREMONY_KEY_INFO: &[u8] = b"quantlinks.ceremony.session.v1";
/// Length of the derived ceremony session key.
const CEREMONY_KEY_LEN: usize = 32;

/// Signed portable bundle exchanged during an off-air E0 trust ceremony.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeremonyBundle {
    /// Identity document carried by the bundle.
    identity_document: DidDocument,
    /// ML-KEM-1024 public key offered for the ceremony.
    kem_public_key: KemPublicKey,
    /// Optional signed recovery policy.
    recovery: Option<SignedRecoveryPolicy>,
    /// Root signature over the bundle payload.
    signature: Signature,
}

/// Builds the signed payload for a ceremony bundle.
fn ceremony_payload(
    document: &DidDocument,
    kem_public_key: &KemPublicKey,
    recovery: Option<&SignedRecoveryPolicy>,
) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(CEREMONY_DOMAIN);
    payload.extend_from_slice(document.root_key().as_bytes());
    payload.extend_from_slice(kem_public_key.as_bytes());
    match recovery {
        Some(policy) => {
            payload.push(1);
            payload.extend_from_slice(policy.policy().recovery_principal().as_bytes());
            payload.push(policy.policy().threshold());
            payload.push(policy.policy().total_shares());
        }
        None => payload.push(0),
    }
    payload
}

impl CeremonyBundle {
    /// Creates and signs a ceremony bundle with the identity root key.
    ///
    /// # Errors
    ///
    /// Returns an error if signing fails or the identity document is invalid.
    pub fn create(
        identity: &SignatureKeyPair,
        kem_public_key: KemPublicKey,
        recovery: Option<SignedRecoveryPolicy>,
    ) -> Result<Self, Error> {
        let method = crate::identity::SignedVerificationMethod::issue(
            identity,
            Suite::V1.id(),
            identity.public_key().clone(),
        )?;
        let document = DidDocument::new(identity.public_key().clone(), vec![method])?;
        if let Some(policy) = &recovery {
            policy.verify(identity.public_key())?;
        }
        let payload = ceremony_payload(&document, &kem_public_key, recovery.as_ref());
        let signature = sign(identity.secret_key(), &payload)?;
        Ok(Self {
            identity_document: document,
            kem_public_key,
            recovery,
            signature,
        })
    }

    /// Returns the identity document carried by the bundle.
    #[must_use]
    pub const fn identity_document(&self) -> &DidDocument {
        &self.identity_document
    }

    /// Returns the ML-KEM-1024 public key offered for the ceremony.
    #[must_use]
    pub const fn kem_public_key(&self) -> &KemPublicKey {
        &self.kem_public_key
    }

    /// Returns the optional signed recovery policy.
    #[must_use]
    pub const fn recovery(&self) -> Option<&SignedRecoveryPolicy> {
        self.recovery.as_ref()
    }

    /// Returns the identity short handle derived from the root key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] if handle derivation fails.
    pub fn short_handle(&self) -> Result<ShortHandle, Error> {
        self.identity_document.short_handle()
    }

    /// Verifies the document methods, recovery policy, and bundle signature.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if any signature is invalid.
    pub fn verify(&self) -> Result<(), Error> {
        self.identity_document.verify()?;
        if let Some(policy) = &self.recovery {
            policy.verify(self.identity_document.root_key())?;
        }
        verify(
            self.identity_document.root_key(),
            &ceremony_payload(
                &self.identity_document,
                &self.kem_public_key,
                self.recovery.as_ref(),
            ),
            &self.signature,
        )
    }

    /// Returns the root identity key.
    #[must_use]
    pub const fn root_key(&self) -> &VerifyingKey {
        self.identity_document.root_key()
    }
}

/// Generates a fresh ML-KEM-1024 keypair for a trust ceremony.
///
/// # Errors
///
/// Returns an error if key generation fails.
pub fn generate_ceremony_kem_keypair() -> Result<KemKeyPair, Error> {
    AwsLcProvider::new().kem_generate(&Suite::V1)
}

/// Initiator side of an off-air ML-KEM + PSK ceremony.
pub struct CeremonyInitiator {
    /// Ephemeral ML-KEM-1024 keypair.
    ephemeral: KemKeyPair,
    /// SHA-384 digest of the pre-shared key, used as HKDF salt.
    psk_salt: Zeroizing<Vec<u8>>,
}

impl core::fmt::Debug for CeremonyInitiator {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CeremonyInitiator")
            .field("ephemeral", &self.ephemeral)
            .field("psk_salt", &"[redacted]")
            .finish()
    }
}

impl CeremonyInitiator {
    /// Creates an ephemeral ML-KEM keypair and a PSK-derived salt.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] or key generation errors.
    pub fn start(psk: &[u8]) -> Result<Self, Error> {
        if psk.len() < 16 {
            return Err(Error::InvalidSecretLength {
                expected: 16,
                actual: psk.len(),
            });
        }
        let ephemeral = generate_ceremony_kem_keypair()?;
        let psk_salt = Zeroizing::new(sha384(psk)?.to_vec());
        Ok(Self {
            ephemeral,
            psk_salt,
        })
    }

    /// Returns the public key to include in the ceremony bundle.
    #[must_use]
    pub const fn public_key(&self) -> &KemPublicKey {
        self.ephemeral.public_key()
    }
}

/// Responder side: encapsulates to the initiator's ceremony public key and
/// derives the same session key.
///
/// # Errors
///
/// Returns an error if encapsulation/HKDF fails or `psk` is too short.
pub fn accept_ceremony(
    psk: &[u8],
    initiator_kem_public_key: &KemPublicKey,
    transcript: &[u8],
) -> Result<(crate::provider::KemCiphertext, Zeroizing<Vec<u8>>), Error> {
    if psk.len() < 16 {
        return Err(Error::InvalidSecretLength {
            expected: 16,
            actual: psk.len(),
        });
    }
    let psk_salt = Zeroizing::new(sha384(psk)?.to_vec());
    let (ciphertext, shared) =
        AwsLcProvider::new().kem_encapsulate(&Suite::V1, initiator_kem_public_key)?;
    let key = hkdf_sha384(
        &psk_salt,
        shared.as_bytes(),
        &ceremony_info(transcript),
        CEREMONY_KEY_LEN,
    )?;
    Ok((ciphertext, key))
}

/// Initiator-side completion matching [`accept_ceremony`] with the same transcript.
///
/// # Errors
///
/// Returns an error if decapsulation or HKDF fails.
pub fn finish_ceremony(
    initiator: &CeremonyInitiator,
    ciphertext: &crate::provider::KemCiphertext,
    transcript: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let shared = AwsLcProvider::new().kem_decapsulate(
        &Suite::V1,
        initiator.ephemeral.secret_key(),
        ciphertext,
    )?;
    derive_ceremony_key(&initiator.psk_salt, &shared, transcript)
}

/// Builds HKDF info encoding the ceremony protocol domain and transcript.
fn ceremony_info(transcript: &[u8]) -> Vec<u8> {
    let mut info = Vec::new();
    info.extend_from_slice(CEREMONY_KEY_INFO);
    info.extend_from_slice(transcript);
    info
}

/// Derives the 32-byte ceremony session key from PSK salt and ML-KEM secret.
fn derive_ceremony_key(
    psk_salt: &[u8],
    shared: &SharedSecret,
    transcript: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    hkdf_sha384(
        psk_salt,
        shared.as_bytes(),
        &ceremony_info(transcript),
        CEREMONY_KEY_LEN,
    )
}
