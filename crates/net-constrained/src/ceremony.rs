//! Off-air E0 trust ceremony import/export: ML-KEM-1024 + PSK session key
//! establishment and an ML-DSA-87 identity document. Nothing this module
//! produces is repeated on the E0 air path.

use alloc::vec::Vec;

use net_crypto::ceremony::{
    CeremonyInitiator, accept_ceremony, finish_ceremony, generate_ceremony_kem_keypair,
};
use net_crypto::{
    KemCiphertext, KemPublicKey, Signature, SignatureKeyPair, SuiteId, VerifyingKey, sign, verify,
};
use zeroize::Zeroizing;

use crate::address::{Handle, SHORT_HANDLE_LEN};
use crate::error::ConstrainedError;
use crate::wire::{WireReader, put_bytes, put_u8, put_u16};

/// Domain separator for ceremony identity documents.
const CEREMONY_DOC_DOMAIN: &[u8] = b"quantlinks.e0.ceremony.identity-doc.v1";
/// Domain separator for ceremony bundle signatures.
const CEREMONY_BUNDLE_DOMAIN: &[u8] = b"quantlinks.e0.ceremony.bundle.v1";
/// Ceremony identity document format version.
const CEREMONY_VERSION: u8 = 1;

/// Signed ML-DSA-87 identity document carried by an off-air ceremony.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeremonyIdentityDocument {
    /// Stable identity root verifying key.
    root_key: VerifyingKey,
    /// Suite bound to the verification method (Suite v1).
    suite: SuiteId,
    /// Per-suite verifying key.
    method_key: VerifyingKey,
    /// Root signature over the method payload.
    method_signature: Signature,
}

/// Builds the signed method payload for a ceremony identity document.
fn method_payload(suite: SuiteId, method_key: &VerifyingKey) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(CEREMONY_DOC_DOMAIN);
    payload.extend_from_slice(&suite.get().to_be_bytes());
    payload.extend_from_slice(method_key.as_bytes());
    payload
}

impl CeremonyIdentityDocument {
    /// Creates a signed identity document for Suite v1.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::Crypto`] if signing fails.
    pub fn create(identity: &SignatureKeyPair) -> Result<Self, ConstrainedError> {
        let suite = SuiteId::V1;
        let method_key = identity.public_key().clone();
        let signature = sign(identity.secret_key(), &method_payload(suite, &method_key))
            .map_err(|_| ConstrainedError::Crypto("ceremony identity signing failed"))?;
        Ok(Self {
            root_key: identity.public_key().clone(),
            suite,
            method_key,
            method_signature: signature,
        })
    }

    /// Returns the stable root verifying key.
    #[must_use]
    pub const fn root_key(&self) -> &VerifyingKey {
        &self.root_key
    }

    /// Returns the short handle derived from the root key.
    ///
    /// # Errors
    ///
    /// Returns a crypto error if derivation fails.
    pub fn short_handle(&self) -> Result<Handle, ConstrainedError> {
        Handle::from_root_key(&self.root_key)
    }

    /// Verifies the root signature over the method key.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::AuthenticationFailed`] on bad signatures.
    pub fn verify(&self) -> Result<(), ConstrainedError> {
        if self.suite != SuiteId::V1 {
            return Err(ConstrainedError::AuthenticationFailed);
        }
        verify(
            &self.root_key,
            &method_payload(self.suite, &self.method_key),
            &self.method_signature,
        )
        .map_err(|_| ConstrainedError::AuthenticationFailed)
    }

    /// Encodes the document for ceremony import/export.
    ///
    /// # Errors
    ///
    /// Returns encoding errors for oversized fields.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(CEREMONY_DOC_DOMAIN);
        put_u8(&mut out, CEREMONY_VERSION);
        put_u16(&mut out, self.suite.get());
        put_bytes(&mut out, self.root_key.as_bytes())?;
        put_bytes(&mut out, self.method_key.as_bytes())?;
        put_bytes(&mut out, self.method_signature.as_bytes())?;
        Ok(out)
    }

    /// Decodes and verifies a document from untrusted ceremony bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader.take(CEREMONY_DOC_DOMAIN.len())?;
        if domain != CEREMONY_DOC_DOMAIN {
            return Err(ConstrainedError::InvalidEncoding(
                "invalid ceremony document domain",
            ));
        }
        let version = reader.u8()?;
        if version != CEREMONY_VERSION {
            return Err(ConstrainedError::InvalidEncoding(
                "unsupported ceremony document version",
            ));
        }
        let suite = SuiteId::from_u16(reader.u16()?);
        let root_bytes = reader.bytes()?;
        let root_key = VerifyingKey::from_bytes(&root_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid ceremony root key"))?;
        let method_bytes = reader.bytes()?;
        let method_key = VerifyingKey::from_bytes(&method_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid ceremony method key"))?;
        let signature_bytes = reader.bytes()?;
        let method_signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid ceremony signature"))?;
        reader.finish()?;
        let document = Self {
            root_key,
            suite,
            method_key,
            method_signature,
        };
        document.verify()?;
        Ok(document)
    }
}

/// Off-air ceremony bundle carrying the ML-DSA-87 identity document and
/// ML-KEM-1024 encapsulation key. Import/export uses canonical binary framing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CeremonyBundle {
    /// Signed ML-DSA-87 identity document.
    identity_document: CeremonyIdentityDocument,
    /// ML-KEM-1024 public key offered during the ceremony.
    kem_public_key: KemPublicKey,
    /// ML-DSA-87 root signature over the bundle payload.
    signature: Signature,
}

/// Builds the signed payload for a ceremony bundle.
fn bundle_payload(
    document: &CeremonyIdentityDocument,
    kem: &KemPublicKey,
) -> Result<Vec<u8>, ConstrainedError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(CEREMONY_BUNDLE_DOMAIN);
    payload.extend_from_slice(&document.encode()?);
    put_bytes(&mut payload, kem.as_bytes())?;
    Ok(payload)
}

impl CeremonyBundle {
    /// Creates and signs a ceremony bundle from an identity key and ML-KEM key.
    ///
    /// # Errors
    ///
    /// Returns crypto or encoding errors.
    pub fn create(
        identity: &SignatureKeyPair,
        kem_public_key: KemPublicKey,
    ) -> Result<Self, ConstrainedError> {
        let identity_document = CeremonyIdentityDocument::create(identity)?;
        let payload = bundle_payload(&identity_document, &kem_public_key)?;
        let signature = sign(identity.secret_key(), &payload)
            .map_err(|_| ConstrainedError::Crypto("ceremony bundle signing failed"))?;
        Ok(Self {
            identity_document,
            kem_public_key,
            signature,
        })
    }

    /// Generates a fresh ML-KEM-1024 key pair for a trust ceremony.
    ///
    /// # Errors
    ///
    /// Returns crypto errors if key generation fails.
    pub fn generate_kem_keypair() -> Result<net_crypto::KemKeyPair, ConstrainedError> {
        generate_ceremony_kem_keypair()
            .map_err(|_| ConstrainedError::Crypto("ceremony KEM key generation failed"))
    }

    /// Returns the identity document.
    #[must_use]
    pub const fn identity_document(&self) -> &CeremonyIdentityDocument {
        &self.identity_document
    }

    /// Returns the ML-KEM-1024 public key.
    #[must_use]
    pub const fn kem_public_key(&self) -> &KemPublicKey {
        &self.kem_public_key
    }

    /// Returns the ceremony short handle.
    ///
    /// # Errors
    ///
    /// Returns derivation errors.
    pub fn short_handle(&self) -> Result<Handle, ConstrainedError> {
        self.identity_document.short_handle()
    }

    /// Verifies the identity document and bundle signature.
    ///
    /// # Errors
    ///
    /// Returns authentication errors.
    pub fn verify(&self) -> Result<(), ConstrainedError> {
        self.identity_document.verify()?;
        verify(
            self.identity_document.root_key(),
            &bundle_payload(&self.identity_document, &self.kem_public_key)?,
            &self.signature,
        )
        .map_err(|_| ConstrainedError::AuthenticationFailed)
    }

    /// Encodes the ceremony bundle.
    ///
    /// # Errors
    ///
    /// Returns encoding errors.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let mut out = Vec::new();
        out.extend_from_slice(CEREMONY_BUNDLE_DOMAIN);
        put_bytes(&mut out, &self.identity_document.encode()?)?;
        put_bytes(&mut out, self.kem_public_key.as_bytes())?;
        put_bytes(&mut out, self.signature.as_bytes())?;
        Ok(out)
    }

    /// Decodes and verifies a ceremony bundle from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns encoding or authentication errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        let mut reader = WireReader::new(bytes);
        let domain = reader.take(CEREMONY_BUNDLE_DOMAIN.len())?;
        if domain != CEREMONY_BUNDLE_DOMAIN {
            return Err(ConstrainedError::InvalidEncoding(
                "invalid ceremony bundle domain",
            ));
        }
        let doc_bytes = reader.bytes()?;
        let identity_document = CeremonyIdentityDocument::decode(&doc_bytes)?;
        let kem_bytes = reader.bytes()?;
        let kem_public_key = KemPublicKey::from_bytes(&kem_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid ceremony KEM key"))?;
        let signature_bytes = reader.bytes()?;
        let signature = Signature::from_bytes(&signature_bytes)
            .map_err(|_| ConstrainedError::InvalidEncoding("invalid ceremony bundle signature"))?;
        reader.finish()?;
        let bundle = Self {
            identity_document,
            kem_public_key,
            signature,
        };
        bundle.verify()?;
        Ok(bundle)
    }
}

/// Starts the initiator side of an off-air ML-KEM-1024 + PSK ceremony.
///
/// # Errors
///
/// Returns crypto errors for short PSK or KEM generation failure.
pub fn start_offline_ceremony(psk: &[u8]) -> Result<CeremonyInitiator, ConstrainedError> {
    CeremonyInitiator::start(psk)
        .map_err(|_| ConstrainedError::Crypto("ceremony initiator start failed"))
}

/// Responder side of the off-air ceremony: verifies the bundle, encapsulates
/// ML-KEM-1024, and derives the symmetric session key from ML-KEM + PSK.
///
/// # Errors
///
/// Returns authentication, PSK, or crypto errors.
pub fn accept_offline_ceremony(
    psk: &[u8],
    bundle: &CeremonyBundle,
    transcript: &[u8],
) -> Result<(KemCiphertext, Zeroizing<Vec<u8>>), ConstrainedError> {
    bundle.verify()?;
    accept_ceremony(psk, bundle.kem_public_key(), transcript)
        .map_err(|_| ConstrainedError::Crypto("ceremony accept failed"))
}

/// Initiator side completion matching [`accept_offline_ceremony`].
///
/// # Errors
///
/// Returns crypto errors if decapsulation or HKDF fails.
pub fn finish_offline_ceremony(
    initiator: &CeremonyInitiator,
    ciphertext: &KemCiphertext,
    transcript: &[u8],
) -> Result<Zeroizing<Vec<u8>>, ConstrainedError> {
    finish_ceremony(initiator, ciphertext, transcript)
        .map_err(|_| ConstrainedError::Crypto("ceremony finish failed"))
}

/// Returns the ceremony handle length for tests.
#[must_use]
pub const fn ceremony_handle_len() -> usize {
    SHORT_HANDLE_LEN
}
