// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Argon2id fallback key derivation with documented parameters.

use alloc::vec;
use zeroize::Zeroizing;

use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};

use crate::error::KeystoreError;
use crate::secret::SecretBytes;

/// Argon2id fallback memory cost in KiB (19 MiB).
pub const ARGON2_MEMORY_KIB: u32 = 19_456;
/// Argon2id fallback iterations (time cost).
pub const ARGON2_ITERATIONS: u32 = 2;
/// Argon2id fallback parallelism (lanes).
pub const ARGON2_PARALLELISM: u32 = 1;
/// Salt length for Argon2id fallback records.
pub const ARGON2_SALT_LEN: usize = 16;
/// Derived key length for KEK wrapping DEKs.
pub const ARGON2_KEY_LEN: usize = 32;

/// Argon2id fallback parameters stored per user key record.
///
/// Defaults follow the OWASP Password Storage Cheat Sheet minimum Argon2id
/// profile: 19 MiB memory, 2 iterations, 1 lane. This fallback is used only
/// when an OS keystore is unavailable; it protects a DEK-wrapped software
/// ML-DSA-87 identity key, not a hardware-backed key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Argon2Params {
    /// Memory cost in KiB.
    pub memory_kib: u32,
    /// Time cost (iterations).
    pub iterations: u32,
    /// Parallelism (lanes).
    pub parallelism: u32,
}

impl Default for Argon2Params {
    fn default() -> Self {
        Self {
            memory_kib: ARGON2_MEMORY_KIB,
            iterations: ARGON2_ITERATIONS,
            parallelism: ARGON2_PARALLELISM,
        }
    }
}

impl Argon2Params {
    /// Validates parameters against Argon2id bounds.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::InvalidConfig`] for zero or out-of-range values.
    pub const fn validate(&self) -> Result<(), KeystoreError> {
        if self.memory_kib < self.parallelism.saturating_mul(8) || self.memory_kib == 0 {
            return Err(KeystoreError::InvalidConfig("argon2 memory cost too small"));
        }
        if self.iterations == 0 {
            return Err(KeystoreError::InvalidConfig(
                "argon2 iterations must be non-zero",
            ));
        }
        if self.parallelism == 0 {
            return Err(KeystoreError::InvalidConfig(
                "argon2 parallelism must be non-zero",
            ));
        }
        if self.memory_kib > 4 * 1024 * 1024 {
            return Err(KeystoreError::InvalidConfig(
                "argon2 memory cost exceeds 4 GiB cap",
            ));
        }
        Ok(())
    }

    /// Converts to an Argon2 `Params` value.
    ///
    /// # Errors
    ///
    /// Returns [`KeystoreError::Argon2`] when Argon2 rejects the parameters.
    pub fn to_argon2(&self) -> Result<Params, KeystoreError> {
        self.validate()?;
        Params::new(
            self.memory_kib,
            self.iterations,
            self.parallelism,
            Some(ARGON2_KEY_LEN),
        )
        .map_err(|_| KeystoreError::Argon2("invalid argon2 parameters"))
    }
}

/// Derives a 32-byte KEK from a passphrase using Argon2id.
///
/// # Errors
///
/// Returns [`KeystoreError::InvalidConfig`] for wrong salt length,
/// [`KeystoreError::Argon2`] for KDF failures.
pub fn derive_kek(
    passphrase: &SecretBytes,
    salt: &[u8],
    params: Argon2Params,
) -> Result<Zeroizing<Vec<u8>>, KeystoreError> {
    if salt.len() != ARGON2_SALT_LEN {
        return Err(KeystoreError::InvalidConfig("argon2 salt must be 16 bytes"));
    }
    if passphrase.is_empty() {
        return Err(KeystoreError::InvalidConfig("passphrase must be non-empty"));
    }
    let argon_params = params.to_argon2()?;
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut out = Zeroizing::new(vec![0_u8; ARGON2_KEY_LEN]);
    argon2
        .hash_password_into(passphrase.as_slice(), salt, &mut out)
        .map_err(|_| KeystoreError::Argon2("argon2id derivation failed"))?;
    Ok(out)
}
