// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Compatibility interface for E0 fountain-profile objects carrying the same
//! root hash. This is not an RFC 6330 RaptorQ implementation; see ADR 0014.

use alloc::vec::Vec;

use crate::error::BlobError;
use crate::merkle::{Hash, MerkleTree};

/// E0 constrained-plane object compatibility wrapper keyed by a blob root hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct E0RaptorQObject {
    /// Root hash carried by the E0 object.
    root_hash: Hash,
    /// Total plaintext object length.
    total_len: u64,
    /// E0 fountain-profile symbol size in bytes.
    symbol_size: u16,
    /// Source object bytes carried through E0 symbols.
    payload: Vec<u8>,
}

impl E0RaptorQObject {
    /// Creates an E0 object from plaintext, computing its blob root hash.
    ///
    /// # Errors
    ///
    /// Returns config or Merkle errors for invalid symbol sizes.
    pub fn from_blob(payload: &[u8], symbol_size: u16) -> Result<Self, BlobError> {
        if symbol_size == 0 {
            return Err(BlobError::InvalidConfig("symbol size must be non-zero"));
        }
        let tree = MerkleTree::from_data(payload)?;
        Ok(Self {
            root_hash: tree.root_hash(),
            total_len: u64::try_from(payload.len()).unwrap_or(0),
            symbol_size,
            payload: payload.to_vec(),
        })
    }

    /// Creates an E0 object from received payload bytes and verifies that its
    /// Merkle root hash matches the expected blob root hash.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::HashMismatch`] when root hashes differ.
    pub fn from_carried_payload(
        expected_root: Hash,
        payload: Vec<u8>,
        symbol_size: u16,
    ) -> Result<Self, BlobError> {
        if symbol_size == 0 {
            return Err(BlobError::InvalidConfig("symbol size must be non-zero"));
        }
        let tree = MerkleTree::from_data(&payload)?;
        if tree.root_hash() != expected_root {
            return Err(BlobError::HashMismatch);
        }
        Ok(Self {
            root_hash: expected_root,
            total_len: u64::try_from(payload.len()).unwrap_or(0),
            symbol_size,
            payload,
        })
    }

    /// Returns the shared blob root hash.
    #[must_use]
    pub const fn root_hash(&self) -> Hash {
        self.root_hash
    }

    /// Returns the total plaintext length.
    #[must_use]
    pub const fn total_len(&self) -> u64 {
        self.total_len
    }

    /// Returns the E0 fountain-profile symbol size.
    #[must_use]
    pub const fn symbol_size(&self) -> u16 {
        self.symbol_size
    }

    /// Returns the carried source payload.
    #[must_use]
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }

    /// Returns the number of E0 fountain-profile source symbols (`ceil(len / symbol_size)`).
    #[must_use]
    pub fn source_symbol_count(&self) -> u32 {
        if self.total_len == 0 {
            return 0;
        }
        let per_symbol = u64::from(self.symbol_size);
        u32::try_from(self.total_len.div_ceil(per_symbol)).unwrap_or(u32::MAX)
    }

    /// Recomputes the Merkle root over the carried payload.
    ///
    /// # Errors
    ///
    /// Returns Merkle or hash mismatch errors.
    pub fn verify_root_hash(&self) -> Result<(), BlobError> {
        let tree = MerkleTree::from_data(&self.payload)?;
        if tree.root_hash() == self.root_hash {
            Ok(())
        } else {
            Err(BlobError::HashMismatch)
        }
    }
}
