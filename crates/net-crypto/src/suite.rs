// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Suite registry and Suite v1 definition (strict CNSA 2.0).

use crate::error::Error;
use crate::lifecycle::SuiteEntry;

/// Size of an ML-KEM-1024 encapsulation (public) key in bytes.
pub const ML_KEM_1024_PUBLIC_KEY_LEN: usize = 1568;
/// Size of an ML-KEM-1024 decapsulation (secret) key in bytes.
pub const ML_KEM_1024_SECRET_KEY_LEN: usize = 3168;
/// Size of an ML-KEM-1024 ciphertext in bytes.
pub const ML_KEM_1024_CIPHERTEXT_LEN: usize = 1568;
/// Size of an ML-KEM shared secret in bytes.
pub const ML_KEM_1024_SHARED_SECRET_LEN: usize = 32;
/// Size of an ML-DSA-87 public key in bytes.
pub const ML_DSA_87_PUBLIC_KEY_LEN: usize = 2592;
/// Size of an ML-DSA-87 seed in bytes.
pub const ML_DSA_87_SEED_LEN: usize = 32;
/// Size of an ML-DSA-87 expanded private key in bytes.
pub const ML_DSA_87_SECRET_KEY_LEN: usize = 4896;
/// Size of an ML-DSA-87 signature in bytes.
pub const ML_DSA_87_SIGNATURE_LEN: usize = 4627;
/// Size of an AES-256-GCM key in bytes.
pub const AES_256_KEY_LEN: usize = 32;
/// Size of an AES-256-GCM nonce in bytes.
pub const AES_256_GCM_NONCE_LEN: usize = 12;
/// Size of an AES-256-GCM authentication tag in bytes.
pub const AES_256_GCM_TAG_LEN: usize = 16;
/// Size of a SHA-384 digest in bytes.
pub const SHA_384_LEN: usize = 48;
/// Size of a SHA-512 digest in bytes.
pub const SHA_512_LEN: usize = 64;

/// Versioned identifier of a cryptographic suite.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SuiteId(u16);

impl SuiteId {
    /// Suite v1: strict CNSA 2.0.
    pub const V1: Self = Self(1);

    /// Constructs a suite identifier from its wire value.
    #[must_use]
    pub const fn from_u16(value: u16) -> Self {
        Self(value)
    }

    /// Returns the wire value of the suite identifier.
    #[must_use]
    pub const fn get(self) -> u16 {
        self.0
    }
}

/// Key encapsulation mechanism family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KemAlgorithm {
    /// ML-KEM-1024 (FIPS 203).
    MlKem1024,
}

/// Signature algorithm family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignatureAlgorithm {
    /// ML-DSA-87 (FIPS 204).
    MlDsa87,
}

/// Authenticated encryption algorithm family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AeadAlgorithm {
    /// AES-256-GCM.
    Aes256Gcm,
}

/// Hash algorithm family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HashAlgorithm {
    /// SHA-384.
    Sha384,
    /// SHA-512.
    Sha512,
}

/// Merkle construction.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MerkleAlgorithm {
    /// SHA-384 Merkle tree.
    Sha384,
}

/// Key derivation function family.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KdfAlgorithm {
    /// HKDF with SHA-384.
    HkdfSha384,
}

impl KemAlgorithm {
    /// Returns the public key length in bytes for this KEM.
    #[must_use]
    pub const fn public_key_len(self) -> usize {
        match self {
            Self::MlKem1024 => ML_KEM_1024_PUBLIC_KEY_LEN,
        }
    }

    /// Returns the secret key length in bytes for this KEM.
    #[must_use]
    pub const fn secret_key_len(self) -> usize {
        match self {
            Self::MlKem1024 => ML_KEM_1024_SECRET_KEY_LEN,
        }
    }

    /// Returns the ciphertext length in bytes for this KEM.
    #[must_use]
    pub const fn ciphertext_len(self) -> usize {
        match self {
            Self::MlKem1024 => ML_KEM_1024_CIPHERTEXT_LEN,
        }
    }

    /// Returns the shared secret length in bytes for this KEM.
    #[must_use]
    pub const fn shared_secret_len(self) -> usize {
        match self {
            Self::MlKem1024 => ML_KEM_1024_SHARED_SECRET_LEN,
        }
    }
}

impl SignatureAlgorithm {
    /// Returns the public key length in bytes for this signature algorithm.
    #[must_use]
    pub const fn public_key_len(self) -> usize {
        match self {
            Self::MlDsa87 => ML_DSA_87_PUBLIC_KEY_LEN,
        }
    }

    /// Returns the seed length in bytes for this signature algorithm.
    #[must_use]
    pub const fn seed_len(self) -> usize {
        match self {
            Self::MlDsa87 => ML_DSA_87_SEED_LEN,
        }
    }

    /// Returns the expanded secret key length in bytes.
    #[must_use]
    pub const fn secret_key_len(self) -> usize {
        match self {
            Self::MlDsa87 => ML_DSA_87_SECRET_KEY_LEN,
        }
    }

    /// Returns the signature length in bytes.
    #[must_use]
    pub const fn signature_len(self) -> usize {
        match self {
            Self::MlDsa87 => ML_DSA_87_SIGNATURE_LEN,
        }
    }
}

impl AeadAlgorithm {
    /// Returns the key length in bytes.
    #[must_use]
    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes256Gcm => AES_256_KEY_LEN,
        }
    }

    /// Returns the nonce length in bytes.
    #[must_use]
    pub const fn nonce_len(self) -> usize {
        match self {
            Self::Aes256Gcm => AES_256_GCM_NONCE_LEN,
        }
    }

    /// Returns the authentication tag length in bytes.
    #[must_use]
    pub const fn tag_len(self) -> usize {
        match self {
            Self::Aes256Gcm => AES_256_GCM_TAG_LEN,
        }
    }
}

impl HashAlgorithm {
    /// Returns the digest length in bytes.
    #[must_use]
    pub const fn digest_len(self) -> usize {
        match self {
            Self::Sha384 => SHA_384_LEN,
            Self::Sha512 => SHA_512_LEN,
        }
    }
}

/// An atomic bundle of primitives that defines a session's cryptography.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suite {
    /// Versioned suite identifier.
    id: SuiteId,
    /// Human-readable suite name.
    name: &'static str,
    /// Key encapsulation mechanism.
    kem: KemAlgorithm,
    /// Signature algorithm.
    signature: SignatureAlgorithm,
    /// Authenticated encryption algorithm.
    aead: AeadAlgorithm,
    /// Primary hash algorithm.
    hash: HashAlgorithm,
    /// Merkle tree construction.
    merkle: MerkleAlgorithm,
    /// Key derivation function.
    kdf: KdfAlgorithm,
}

impl Suite {
    /// Suite v1, strict CNSA 2.0.
    pub const V1: Self = Self {
        id: SuiteId::V1,
        name: "cnsa2.0-suite-v1",
        kem: KemAlgorithm::MlKem1024,
        signature: SignatureAlgorithm::MlDsa87,
        aead: AeadAlgorithm::Aes256Gcm,
        hash: HashAlgorithm::Sha384,
        merkle: MerkleAlgorithm::Sha384,
        kdf: KdfAlgorithm::HkdfSha384,
    };

    /// Creates a simulated successor suite for migration verification.
    ///
    /// The successor carries a distinct identifier/name with the same primitive
    /// fields as Suite v1; it exists for virtual-time suite-migration
    /// simulations and must not be deployed as a wire cipher suite.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidSuitePolicy`] for identifier zero, Suite v1,
    /// or an empty name.
    pub fn simulated_successor(id: SuiteId, name: &'static str) -> Result<Self, Error> {
        if id == SuiteId::from_u16(0) || id == SuiteId::V1 || name.is_empty() {
            return Err(Error::InvalidSuitePolicy(
                "simulated successor requires a distinct non-zero id and non-empty name",
            ));
        }
        Ok(Self {
            id,
            name,
            ..Self::V1
        })
    }

    /// Returns the suite identifier.
    #[must_use]
    pub const fn id(&self) -> SuiteId {
        self.id
    }

    /// Returns the human-readable suite name.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        self.name
    }

    /// Returns the KEM algorithm.
    #[must_use]
    pub const fn kem(&self) -> KemAlgorithm {
        self.kem
    }

    /// Returns the signature algorithm.
    #[must_use]
    pub const fn signature(&self) -> SignatureAlgorithm {
        self.signature
    }

    /// Returns the AEAD algorithm.
    #[must_use]
    pub const fn aead(&self) -> AeadAlgorithm {
        self.aead
    }

    /// Returns the primary hash algorithm.
    #[must_use]
    pub const fn hash(&self) -> HashAlgorithm {
        self.hash
    }

    /// Returns the Merkle hash algorithm.
    #[must_use]
    pub const fn merkle(&self) -> MerkleAlgorithm {
        self.merkle
    }

    /// Returns the KDF algorithm.
    #[must_use]
    pub const fn kdf(&self) -> KdfAlgorithm {
        self.kdf
    }
}

/// Policy constraining which suites a node will negotiate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuitePolicy {
    /// Minimum acceptable suite identifier.
    floor: SuiteId,
    /// Sorted allow list; empty means any registered suite at or above the floor.
    allowed: Vec<SuiteId>,
}

impl SuitePolicy {
    /// Creates a policy with a minimum suite floor and an allow list.
    ///
    /// The allow list is sorted and deduplicated. An empty allow list permits
    /// any registered suite at or above the floor.
    #[must_use]
    pub fn new(floor: SuiteId, mut allowed: Vec<SuiteId>) -> Self {
        allowed.sort_unstable();
        allowed.dedup();
        Self { floor, allowed }
    }

    /// Returns the minimum acceptable suite identifier.
    #[must_use]
    pub const fn floor(&self) -> SuiteId {
        self.floor
    }

    /// Returns whether the policy permits the given suite.
    #[must_use]
    pub fn allows(&self, id: SuiteId) -> bool {
        id >= self.floor && (self.allowed.is_empty() || self.allowed.contains(&id))
    }
}

/// Registry of suites known to this node.
#[derive(Debug, Clone)]
pub struct SuiteRegistry {
    /// Registered suites with lifecycle metadata, sorted by identifier.
    pub(crate) entries: Vec<SuiteEntry>,
}

impl Default for SuiteRegistry {
    fn default() -> Self {
        Self::new()
    }
}

impl SuiteRegistry {
    /// Creates a registry populated with the built-in suites.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: vec![SuiteEntry::active(Suite::V1)],
        }
    }

    /// Looks up a suite by identifier.
    #[must_use]
    pub fn get(&self, id: SuiteId) -> Option<&Suite> {
        self.entries
            .iter()
            .find(|entry| entry.suite.id() == id)
            .map(|entry| &entry.suite)
    }

    /// Registers a suite, replacing an existing entry with the same identifier.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidSuitePolicy`] if the suite identifier is zero.
    pub fn register(&mut self, suite: Suite) -> Result<(), Error> {
        if suite.id == SuiteId::from_u16(0) {
            return Err(Error::InvalidSuitePolicy("suite id must not be zero"));
        }
        if let Some(existing) = self
            .entries
            .iter_mut()
            .find(|entry| entry.suite.id() == suite.id)
        {
            existing.suite = suite;
        } else {
            self.entries.push(SuiteEntry::active(suite));
            self.entries.sort_unstable_by_key(|entry| entry.suite.id());
        }
        Ok(())
    }

    /// Selects the highest mutually supported suite allowed by `policy`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NoCommonSuite`] if no offered suite is registered,
    /// allowed, and at or above the policy floor.
    pub fn select(&self, offered: &[SuiteId], policy: &SuitePolicy) -> Result<&Suite, Error> {
        self.select_at(offered, policy, 0)
    }
}
