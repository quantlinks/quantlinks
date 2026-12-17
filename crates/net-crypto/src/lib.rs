//! `net-crypto`: CNSA 2.0 suite registry, cryptographic primitives, identity,
//! and framing for quantlinks.
//!
//! Suite v1 is strict CNSA 2.0: ML-KEM-1024, ML-DSA-87, AES-256-GCM,
//! SHA-384/SHA-512, and HKDF-SHA384. All cryptographic operations route
//! through the suite registry and the [`provider::Provider`] trait so provider
//! choice, suite lifecycle, and key material stay inside this crate.
//!
//! # Examples
//!
//! ```
//! use net_crypto::{aead, AeadKey, Nonce, AwsLcProvider, Suite};
//!
//! # fn main() -> Result<(), net_crypto::Error> {
//! let provider = AwsLcProvider::new();
//! let key = AeadKey::from_bytes(&[7_u8; 32])?;
//! let nonce = Nonce::from_bytes(&[9_u8; 12])?;
//! let sealed = aead::seal_record(&provider, &Suite::V1, &key, &nonce, b"header", b"payload")?;
//! let opened = aead::open_record(&provider, &Suite::V1, &key, b"header", &sealed)?;
//! assert_eq!(opened.as_slice(), b"payload");
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    reason = "items are grouped by API role for readability; safety lints remain enabled"
)]

pub mod aead;
pub mod encoding;
pub mod error;
pub mod hash;
pub mod identity;
pub mod provider;
pub mod suite;
pub mod tls;

pub use aead::{open_record, seal_record};
pub use encoding::{ObjectKind, TaggedObject, decode_tagged, encode_tagged};
pub use error::Error;
pub use identity::{generate_identity, identity_from_seed, sign, verify};
pub use provider::{
    AeadKey, AwsLcProvider, CiphertextWithTag, KemCiphertext, KemKeyPair, KemPublicKey,
    KemSecretKey, Nonce, Provider, SharedSecret, Signature, SignatureKeyPair, SigningKey,
    VerifyingKey,
};
pub use suite::{
    AeadAlgorithm, HashAlgorithm, KdfAlgorithm, KemAlgorithm, MerkleAlgorithm, SignatureAlgorithm,
    Suite, SuiteId, SuitePolicy, SuiteRegistry,
};
