// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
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
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role for readability; stateful release-signature adapters pull their own digest/signature major versions, governed by cargo-deny"
)]

extern crate alloc;

pub mod aead;
pub mod ceremony;
pub mod encoding;
pub mod error;
pub mod hash;
pub mod identity;
#[cfg(feature = "providers-libcrux")]
pub mod libcrux_provider;
pub mod lifecycle;
pub mod provider;
pub mod recovery;
pub mod release_sig;
#[cfg(feature = "providers-rustcrypto")]
pub mod rustcrypto_provider;
pub mod suite;
pub mod tls;
pub mod worker;

pub use aead::{open_record, seal_record, seal_record_into};
pub use ceremony::{
    CeremonyBundle, CeremonyInitiator, accept_ceremony, finish_ceremony,
    generate_ceremony_kem_keypair,
};
pub use encoding::{ObjectKind, TaggedObject, decode_tagged, encode_tagged};
pub use error::Error;
pub use identity::{
    DidDocument, ResolvedIdentity, SHORT_HANDLE_LEN, ShortHandle, SignedVerificationMethod,
    SuccessorRecord, generate_identity, identity_from_seed, resolve_successor_chain, sign, verify,
};
#[cfg(feature = "providers-libcrux")]
pub use libcrux_provider::LibcruxProvider;
pub use lifecycle::{OVERLAP_WINDOW_MONTHS, SuiteState, SuiteStatus};
pub use provider::{
    AeadKey, AwsLcProvider, CiphertextWithTag, KemCiphertext, KemKeyPair, KemPublicKey,
    KemSecretKey, Nonce, Provider, Sha384Hasher, SharedSecret, Signature, SignatureKeyPair,
    SigningKey, VerifyingKey, random_array, random_bytes,
};
pub use recovery::{
    RecoveryPolicy, ShamirShare, SignedRecoveryPolicy, combine_shares, split_secret,
};
pub use release_sig::{
    ReleaseSignatureError, XmssSha256H10KeyPair, verify_lms_sha256, verify_xmss_sha256_h10,
};
#[cfg(feature = "providers-rustcrypto")]
pub use rustcrypto_provider::RustCryptoProvider;
pub use suite::{
    AeadAlgorithm, HashAlgorithm, KdfAlgorithm, KemAlgorithm, MerkleAlgorithm, SignatureAlgorithm,
    Suite, SuiteId, SuitePolicy, SuiteRegistry,
};
pub use worker::SigningPool;
