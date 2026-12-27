// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-keystore`: key custody for node and user identity keys.
//!
//! Provides node keys (unattended OS-keystore unlock) and user identity keys
//! (explicit unlock, bounded session, idle re-lock, social recovery shares).
//! Software ML-DSA-87 keys are derived from a seed and wrapped by a DEK; the
//! DEK is stored in an OS keystore binding or wrapped by an Argon2id-derived
//! fallback key. This is honest software key custody: it does not claim
//! hardware-backed post-quantum signing. Secret material is zeroized on drop,
//! redacted from Debug, and never serialized into config/logs.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod argon;
pub mod backend;
pub mod error;
pub mod keystore;
pub mod protection;
pub mod secret;

pub use argon::{
    ARGON2_ITERATIONS, ARGON2_KEY_LEN, ARGON2_MEMORY_KIB, ARGON2_PARALLELISM, ARGON2_SALT_LEN,
    Argon2Params, derive_kek,
};
pub use backend::{
    FileOsStore, MemoryOsStore, OsKeystoreBackend, PlatformOsStore, platform_backend_name,
};
pub use error::KeystoreError;
pub use keystore::{
    DEFAULT_USER_IDLE_TIMEOUT_MS, DEFAULT_USER_SESSION_TTL_MS, KeyClass, KeyMetadata, KeyRotation,
    KeyStore, MIN_PASSPHRASE_LEN, UnlockPolicy, recover_identity_from_shares,
};
pub use protection::{
    MemoryProtectionPlan, ProtectionReport, apply_memory_protection, dump_exclusion_supported,
    memory_locking_supported, unlock_process_memory,
};
pub use secret::SecretBytes;
