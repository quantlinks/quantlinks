// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identity keypair operations, DID documents, short handles, and rotation chains.

use crate::error::Error;
use crate::hash::sha384;
use crate::provider::{AwsLcProvider, Provider, Signature, SignatureKeyPair, VerifyingKey};
use crate::suite::{Suite, SuiteId};

/// Length of the short identity handle derived from the root public key.
pub const SHORT_HANDLE_LEN: usize = 8;

/// Domain separator for signed per-suite verification methods.
const METHOD_DOMAIN: &[u8] = b"quantlinks.did.method.v1";
/// Domain separator for signed successor records.
const SUCCESSOR_DOMAIN: &[u8] = b"quantlinks.successor.v1";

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

/// Short identity handle: the first 8 bytes of SHA-384 over the identity root key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ShortHandle([u8; SHORT_HANDLE_LEN]);

impl ShortHandle {
    /// Derives the short handle from the stable identity root public key.
    ///
    /// The handle is derived from the root key, so per-suite verification key
    /// migration does not change it.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] if digest conversion fails.
    pub fn from_root_key(root_key: &VerifyingKey) -> Result<Self, Error> {
        let digest = sha384(root_key.as_bytes())?;
        let bytes: [u8; SHORT_HANDLE_LEN] = digest
            .get(..SHORT_HANDLE_LEN)
            .ok_or(Error::CryptographicFailure)?
            .try_into()
            .map_err(|_| Error::CryptographicFailure)?;
        Ok(Self(bytes))
    }

    /// Borrows the raw handle bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; SHORT_HANDLE_LEN] {
        &self.0
    }

    /// Formats the handle as lowercase hexadecimal.
    #[must_use]
    pub fn to_hex(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut output = String::with_capacity(SHORT_HANDLE_LEN.saturating_mul(2));
        for byte in self.0 {
            let high = usize::from(byte.wrapping_shr(4));
            let low = usize::from(byte & 0x0f);
            if let (Some(high_char), Some(low_char)) = (HEX.get(high), HEX.get(low)) {
                output.push(char::from(*high_char));
                output.push(char::from(*low_char));
            }
        }
        output
    }
}

/// Builds the bytes signed for a per-suite verification method.
fn method_payload(suite: SuiteId, public_key: &VerifyingKey) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(METHOD_DOMAIN);
    payload.extend_from_slice(&suite.get().to_be_bytes());
    payload.extend_from_slice(public_key.as_bytes());
    payload
}

/// A per-suite verification key signed by the stable identity root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedVerificationMethod {
    /// Suite bound to this verification key.
    suite: SuiteId,
    /// Per-suite verification key.
    public_key: VerifyingKey,
    /// Root signature over the method payload.
    signature: Signature,
}

impl SignedVerificationMethod {
    /// Signs a per-suite verification key with the identity root key.
    ///
    /// # Errors
    ///
    /// Returns an error if signing fails.
    pub fn issue(
        root: &SignatureKeyPair,
        suite: SuiteId,
        public_key: VerifyingKey,
    ) -> Result<Self, Error> {
        let payload = method_payload(suite, &public_key);
        let signature = sign(root.secret_key(), &payload)?;
        Ok(Self {
            suite,
            public_key,
            signature,
        })
    }

    /// Returns the suite this verification method is bound to.
    #[must_use]
    pub const fn suite(&self) -> SuiteId {
        self.suite
    }

    /// Returns the per-suite verification key.
    #[must_use]
    pub const fn public_key(&self) -> &VerifyingKey {
        &self.public_key
    }

    /// Verifies that the method was signed by the given identity root.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if the root signature is invalid.
    pub fn verify(&self, root_key: &VerifyingKey) -> Result<(), Error> {
        verify(
            root_key,
            &method_payload(self.suite, &self.public_key),
            &self.signature,
        )
    }
}

/// A DID document carrying the stable root key and signed per-suite methods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DidDocument {
    /// Stable identity root key.
    root_key: VerifyingKey,
    /// Signed per-suite verification methods.
    methods: Vec<SignedVerificationMethod>,
}

impl DidDocument {
    /// Creates and validates a DID document.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidIdentityDocument`] if there are no methods, a
    /// suite is duplicated, or any method signature is invalid.
    pub fn new(
        root_key: VerifyingKey,
        methods: Vec<SignedVerificationMethod>,
    ) -> Result<Self, Error> {
        if methods.is_empty() {
            return Err(Error::InvalidIdentityDocument("no verification methods"));
        }
        let mut seen: Vec<SuiteId> = Vec::with_capacity(methods.len());
        for method in &methods {
            if seen.contains(&method.suite) {
                return Err(Error::InvalidIdentityDocument("duplicate suite method"));
            }
            seen.push(method.suite);
            method.verify(&root_key)?;
        }
        Ok(Self { root_key, methods })
    }

    /// Returns the stable identity root key.
    #[must_use]
    pub const fn root_key(&self) -> &VerifyingKey {
        &self.root_key
    }

    /// Returns the signed per-suite verification methods.
    #[must_use]
    pub fn methods(&self) -> &[SignedVerificationMethod] {
        &self.methods
    }

    /// Returns the short handle derived from the root key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::CryptographicFailure`] if digest conversion fails.
    pub fn short_handle(&self) -> Result<ShortHandle, Error> {
        ShortHandle::from_root_key(&self.root_key)
    }

    /// Finds the verification key for a suite, if listed.
    #[must_use]
    pub fn method_for(&self, suite: SuiteId) -> Option<&VerifyingKey> {
        self.methods
            .iter()
            .find(|method| method.suite == suite)
            .map(SignedVerificationMethod::public_key)
    }

    /// Verifies every method signature against the root key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::AuthenticationFailed`] if any signature fails.
    pub fn verify(&self) -> Result<(), Error> {
        for method in &self.methods {
            method.verify(&self.root_key)?;
        }
        Ok(())
    }
}

/// Builds the bytes signed for a successor record.
fn successor_payload(
    previous: &VerifyingKey,
    next: Option<&VerifyingKey>,
    version: u64,
    overlap_until_month: u64,
) -> Vec<u8> {
    let mut payload = Vec::new();
    payload.extend_from_slice(SUCCESSOR_DOMAIN);
    payload.extend_from_slice(previous.as_bytes());
    match next {
        Some(key) => {
            payload.push(1);
            payload.extend_from_slice(key.as_bytes());
        }
        None => payload.push(0),
    }
    payload.extend_from_slice(&version.to_be_bytes());
    payload.extend_from_slice(&overlap_until_month.to_be_bytes());
    payload
}

/// A signed successor record linking one identity key to its replacement.
///
/// A record with no replacement is a terminal compromise entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuccessorRecord {
    /// Key that signed this record.
    previous: VerifyingKey,
    /// Replacement key, or `None` for a terminal entry.
    next: Option<VerifyingKey>,
    /// Monotonic record version.
    version: u64,
    /// Month through which the previous key remains accepted.
    overlap_until_month: u64,
    /// Signature by the previous key over the record payload.
    signature: Signature,
}

impl SuccessorRecord {
    /// Issues a signed successor record with the previous identity key.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidRotationChain`] if `version` is zero, or a
    /// signing error if the backend fails.
    pub fn issue(
        previous_key: &SignatureKeyPair,
        next: Option<VerifyingKey>,
        version: u64,
        overlap_until_month: u64,
    ) -> Result<Self, Error> {
        if version == 0 {
            return Err(Error::InvalidRotationChain("version must be positive"));
        }
        let payload = successor_payload(
            previous_key.public_key(),
            next.as_ref(),
            version,
            overlap_until_month,
        );
        let signature = sign(previous_key.secret_key(), &payload)?;
        Ok(Self {
            previous: previous_key.public_key().clone(),
            next,
            version,
            overlap_until_month,
            signature,
        })
    }

    /// Issues a terminal compromise entry with no successor.
    ///
    /// # Errors
    ///
    /// Returns an error if `version` is zero or signing fails.
    pub fn issue_terminal(previous_key: &SignatureKeyPair, version: u64) -> Result<Self, Error> {
        Self::issue(previous_key, None, version, 0)
    }

    /// Returns the key that signed this record.
    #[must_use]
    pub const fn previous_key(&self) -> &VerifyingKey {
        &self.previous
    }

    /// Returns the replacement key, or `None` for a terminal entry.
    #[must_use]
    pub const fn next_key(&self) -> Option<&VerifyingKey> {
        self.next.as_ref()
    }

    /// Returns the monotonic record version.
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Returns the month through which the previous key remains accepted.
    #[must_use]
    pub const fn overlap_until_month(&self) -> u64 {
        self.overlap_until_month
    }

    /// Returns whether this is a terminal compromise entry.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.next.is_none()
    }
}

/// Result of validating a successor chain at a point in time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedIdentity {
    /// Current key, or `None` after a terminal entry.
    current_key: Option<VerifyingKey>,
    /// Keys accepted at the evaluation month.
    accepted_keys: Vec<VerifyingKey>,
    /// Whether the chain ended in a terminal compromise entry.
    terminal: bool,
    /// Last accepted record version.
    version: u64,
}

impl ResolvedIdentity {
    /// Returns the current key, or `None` after a terminal compromise entry.
    #[must_use]
    pub const fn current_key(&self) -> Option<&VerifyingKey> {
        self.current_key.as_ref()
    }

    /// Returns all keys accepted at the evaluation month (current plus overlapping old keys).
    #[must_use]
    pub fn accepted_keys(&self) -> &[VerifyingKey] {
        &self.accepted_keys
    }

    /// Returns whether the chain ended in a terminal compromise entry.
    #[must_use]
    pub const fn is_terminal(&self) -> bool {
        self.terminal
    }

    /// Returns the last accepted record version (zero for an unchained root).
    #[must_use]
    pub const fn version(&self) -> u64 {
        self.version
    }

    /// Returns whether a key is accepted at the evaluation month.
    #[must_use]
    pub fn accepts(&self, key: &VerifyingKey) -> bool {
        self.accepted_keys.contains(key)
    }
}

/// Follows and validates a successor chain starting at `root_key` at `now_month`.
///
/// Rejects branching, version rollback, invalid signatures, records after a
/// terminal entry, and zero-version records.
///
/// # Errors
///
/// Returns [`Error::InvalidRotationChain`] if any link or signature is invalid.
pub fn resolve_successor_chain(
    root_key: &VerifyingKey,
    records: &[SuccessorRecord],
    now_month: u64,
) -> Result<ResolvedIdentity, Error> {
    let mut current = root_key.clone();
    let mut version = 0_u64;
    let mut previous_keys: Vec<(VerifyingKey, u64)> = Vec::new();
    let mut record_iter = records.iter();
    while let Some(record) = record_iter.next() {
        if record.previous != current {
            return Err(Error::InvalidRotationChain("branch or unknown predecessor"));
        }
        if record.version == 0 || record.version <= version {
            return Err(Error::InvalidRotationChain("version rollback"));
        }
        let payload = successor_payload(
            &record.previous,
            record.next.as_ref(),
            record.version,
            record.overlap_until_month,
        );
        verify(&record.previous, &payload, &record.signature)
            .map_err(|_| Error::InvalidRotationChain("invalid record signature"))?;
        version = record.version;
        if let Some(next) = &record.next {
            previous_keys.push((current, record.overlap_until_month));
            current = next.clone();
        } else {
            if record_iter.next().is_some() {
                return Err(Error::InvalidRotationChain("record after terminal entry"));
            }
            return Ok(ResolvedIdentity {
                current_key: None,
                accepted_keys: Vec::new(),
                terminal: true,
                version,
            });
        }
    }
    let mut accepted_keys = Vec::new();
    for (key, overlap_until) in previous_keys {
        if now_month <= overlap_until && !accepted_keys.contains(&key) {
            accepted_keys.push(key);
        }
    }
    if !accepted_keys.contains(&current) {
        accepted_keys.push(current.clone());
    }
    Ok(ResolvedIdentity {
        current_key: Some(current),
        accepted_keys,
        terminal: false,
        version,
    })
}
