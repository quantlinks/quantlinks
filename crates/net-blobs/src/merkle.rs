// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! SHA-384 Merkle tree over 16 KiB chunk groups with bounded range proofs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "Merkle indexing and range math are bounds-checked against validated total_len and chunk counts"
)]

use alloc::vec::Vec;

use net_crypto::hash::sha384;

use crate::error::BlobError;
use crate::wire::{WireReader, put_hash, put_u32, put_u64};

/// Fixed streaming chunk size: 16 KiB.
pub const CHUNK_SIZE: usize = 16 * 1024;
/// Chunks per chunk group.
pub const GROUP_CHUNKS: usize = 16;
/// Chunk group plaintext size: 256 KiB.
pub const GROUP_SIZE: usize = CHUNK_SIZE * GROUP_CHUNKS;
/// SHA-384 digest length.
pub const HASH_LEN: usize = 48;
/// Maximum accepted chunk count for untrusted outboards/proofs.
pub const MAX_CHUNKS: u32 = 1_048_576;
/// Outboard magic prefix.
pub const OUTBOARD_MAGIC: [u8; 4] = *b"QLOB";
/// Outboard format version.
pub const OUTBOARD_VERSION: u8 = 1;
/// Maximum sibling hashes in a group proof.
const MAX_PROOF_DEPTH: usize = 64;
/// Fixed serialized outboard header length in bytes.
pub(crate) const OUTBOARD_HEADER_LEN: usize = 73;
/// Domain separator for empty-blob root.
const EMPTY_ROOT_DOMAIN: &[u8] = b"quantlinks.blob.empty.v1";
/// Domain separator for group hashes.
const GROUP_DOMAIN: &[u8] = b"quantlinks.blob.group.v1";
/// Domain separator for group tree leaves.
const LEAF_DOMAIN: &[u8] = b"quantlinks.blob.group-leaf.v1";
/// Domain separator for group tree internal nodes.
const NODE_DOMAIN: &[u8] = b"quantlinks.blob.group-node.v1";
/// Domain separator for tree roots.
const ROOT_DOMAIN: &[u8] = b"quantlinks.blob.root.v1";

/// A SHA-384 hash.
pub type Hash = [u8; HASH_LEN];

/// Computes the Merkle root of the empty blob.
///
/// # Errors
///
/// Returns [`BlobError::Backend`] if the crypto provider fails.
pub fn empty_root() -> Result<Hash, BlobError> {
    let mut payload = Vec::from(EMPTY_ROOT_DOMAIN);
    put_u64(&mut payload, 0);
    sha384(&payload).map_err(|_| BlobError::Backend("sha384 failed"))
}

/// Returns the number of chunks needed for `total_len`.
///
/// # Errors
///
/// Returns [`BlobError::InvalidConfig`] when the blob exceeds [`MAX_CHUNKS`].
pub fn chunk_count_for_len(total_len: u64) -> Result<u32, BlobError> {
    if total_len == 0 {
        return Ok(0);
    }
    let chunks = total_len.div_ceil(u64::try_from(CHUNK_SIZE).unwrap_or(u64::MAX));
    if chunks > u64::from(MAX_CHUNKS) {
        return Err(BlobError::InvalidConfig("blob exceeds maximum chunk count"));
    }
    u32::try_from(chunks).map_err(|_| BlobError::InvalidConfig("chunk count overflow"))
}

/// Metadata parsed from a validated outboard header prefix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OutboardHeader {
    /// Declared blob root hash.
    pub(crate) root_hash: Hash,
    /// Declared total plaintext length.
    pub(crate) total_len: u64,
    /// Declared chunk count.
    pub(crate) chunk_count: u32,
}

/// Parses and validates fixed outboard header fields without hashing chunks.
///
/// # Errors
///
/// Returns [`BlobError::InvalidEncoding`] for malformed headers.
pub(crate) fn parse_outboard_header(bytes: &[u8]) -> Result<OutboardHeader, BlobError> {
    let mut reader = WireReader::new(bytes);
    let magic = reader.take(4)?;
    if magic != OUTBOARD_MAGIC {
        return Err(BlobError::InvalidEncoding("invalid outboard magic"));
    }
    let version = reader.u8()?;
    if version != OUTBOARD_VERSION {
        return Err(BlobError::InvalidEncoding("unsupported outboard version"));
    }
    let chunk_size = reader.u32()?;
    if chunk_size != u32::try_from(CHUNK_SIZE).unwrap_or(0) {
        return Err(BlobError::InvalidEncoding("invalid outboard chunk size"));
    }
    let group_chunks = reader.u32()?;
    if group_chunks != u32::try_from(GROUP_CHUNKS).unwrap_or(0) {
        return Err(BlobError::InvalidEncoding("invalid outboard group size"));
    }
    let total_len = reader.u64()?;
    let root_hash = reader.hash()?;
    let chunk_count = reader.u32()?;
    if chunk_count > MAX_CHUNKS {
        return Err(BlobError::InvalidEncoding(
            "outboard chunk count exceeds limit",
        ));
    }
    let expected_chunks = chunk_count_for_len(total_len)?;
    if chunk_count != expected_chunks {
        return Err(BlobError::InvalidEncoding(
            "outboard chunk count does not match length",
        ));
    }
    Ok(OutboardHeader {
        root_hash,
        total_len,
        chunk_count,
    })
}

/// Returns the expected serialized outboard length for `chunk_count`.
pub(crate) fn outboard_encoded_len(chunk_count: u32) -> Option<u64> {
    let hash_bytes = u64::from(chunk_count).checked_mul(u64::try_from(HASH_LEN).ok()?)?;
    u64::try_from(OUTBOARD_HEADER_LEN)
        .ok()?
        .checked_add(hash_bytes)
}

/// Computes a blob Merkle root incrementally without retaining full tree levels.
///
/// # Errors
///
/// Returns configuration, backend, or hash-chain errors.
pub(crate) fn root_hash_for_data(data: &[u8]) -> Result<Hash, BlobError> {
    let total_len =
        u64::try_from(data.len()).map_err(|_| BlobError::InvalidConfig("blob length overflow"))?;
    let chunk_count = chunk_count_for_len(total_len)?;
    if chunk_count == 0 {
        return empty_root();
    }
    let group_count = group_count_for_chunks(chunk_count);
    let group_capacity = usize::try_from(group_count)
        .map_err(|_| BlobError::InvalidEncoding("group count overflow"))?;
    let mut leaves = Vec::with_capacity(group_capacity);
    let mut chunk_hashes = Vec::with_capacity(GROUP_CHUNKS);
    let mut group_index = 0_u32;
    for chunk in data.chunks(CHUNK_SIZE) {
        chunk_hashes.push(hash_bytes(chunk)?);
        if chunk_hashes.len() == GROUP_CHUNKS {
            let group_hash = hash_group(group_index, &chunk_hashes)?;
            leaves.push(hash_leaf(group_index, &group_hash)?);
            chunk_hashes.clear();
            group_index = group_index.saturating_add(1);
        }
    }
    if !chunk_hashes.is_empty() {
        let group_hash = hash_group(group_index, &chunk_hashes)?;
        leaves.push(hash_leaf(group_index, &group_hash)?);
    }
    let mut current = leaves;
    while current.len() > 1 {
        let next_len = current.len().div_ceil(2);
        let mut next = Vec::with_capacity(next_len);
        let mut index = 0_usize;
        while index < current.len() {
            let left = current[index];
            let right = current
                .get(index.saturating_add(1))
                .copied()
                .unwrap_or(left);
            next.push(hash_node(&left, &right)?);
            index = index.saturating_add(2);
        }
        current = next;
    }
    let tree_root = current
        .first()
        .copied()
        .ok_or(BlobError::InvalidEncoding("missing tree root"))?;
    compute_root_from_tree_root(group_count, &tree_root)
}

/// Returns the number of chunk groups for `chunk_count`.
#[must_use]
pub fn group_count_for_chunks(chunk_count: u32) -> u32 {
    if chunk_count == 0 {
        0
    } else {
        chunk_count.div_ceil(u32::try_from(GROUP_CHUNKS).unwrap_or(1))
    }
}

/// Returns the number of chunks in a group, accounting for a partial last group.
#[must_use]
pub fn chunks_in_group(group_index: u32, chunk_count: u32) -> u32 {
    let group_chunks = u32::try_from(GROUP_CHUNKS).unwrap_or(1);
    let start = group_index.saturating_mul(group_chunks);
    if start >= chunk_count {
        0
    } else {
        let remaining = chunk_count.saturating_sub(start);
        remaining.min(group_chunks)
    }
}

/// SHA-384 Merkle tree with chunk hashes, group hashes, and group-tree levels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerkleTree {
    /// Total plaintext length in bytes.
    total_len: u64,
    /// Hash of every plaintext chunk.
    chunk_hashes: Vec<Hash>,
    /// Hash of every chunk group.
    group_hashes: Vec<Hash>,
    /// Binary Merkle tree levels over group leaf hashes.
    levels: Vec<Vec<Hash>>,
    /// Blob root hash.
    root: Hash,
}

impl MerkleTree {
    /// Builds a Merkle tree from full plaintext bytes.
    ///
    /// # Errors
    ///
    /// Returns configuration, backend, or hash-chain errors.
    pub fn from_data(data: &[u8]) -> Result<Self, BlobError> {
        let total_len = u64::try_from(data.len())
            .map_err(|_| BlobError::InvalidConfig("blob length overflow"))?;
        let chunk_count = chunk_count_for_len(total_len)?;
        let mut chunk_hashes = Vec::with_capacity(usize::try_from(chunk_count).unwrap_or(0));
        for chunk in data.chunks(CHUNK_SIZE) {
            chunk_hashes.push(hash_bytes(chunk)?);
        }
        Self::from_chunk_hashes(total_len, chunk_hashes)
    }

    /// Builds a tree from an outboard encoding.
    ///
    /// # Errors
    ///
    /// Returns decoding or root-mismatch errors.
    pub fn from_outboard_bytes(bytes: &[u8]) -> Result<Self, BlobError> {
        let mut reader = WireReader::new(bytes);
        let magic = reader.take(4)?;
        if magic != OUTBOARD_MAGIC {
            return Err(BlobError::InvalidEncoding("invalid outboard magic"));
        }
        let version = reader.u8()?;
        if version != OUTBOARD_VERSION {
            return Err(BlobError::InvalidEncoding("unsupported outboard version"));
        }
        let chunk_size = reader.u32()?;
        if chunk_size != u32::try_from(CHUNK_SIZE).unwrap_or(0) {
            return Err(BlobError::InvalidEncoding("invalid outboard chunk size"));
        }
        let group_chunks = reader.u32()?;
        if group_chunks != u32::try_from(GROUP_CHUNKS).unwrap_or(0) {
            return Err(BlobError::InvalidEncoding("invalid outboard group size"));
        }
        let total_len = reader.u64()?;
        let declared_root = reader.hash()?;
        let chunk_count = reader.u32()?;
        if chunk_count > MAX_CHUNKS {
            return Err(BlobError::InvalidEncoding(
                "outboard chunk count exceeds limit",
            ));
        }
        let expected_chunks = chunk_count_for_len(total_len)?;
        if chunk_count != expected_chunks {
            return Err(BlobError::InvalidEncoding(
                "outboard chunk count does not match length",
            ));
        }
        let hash_count = usize::try_from(chunk_count)
            .map_err(|_| BlobError::InvalidEncoding("chunk count overflow"))?;
        let required_hash_bytes = hash_count
            .checked_mul(48)
            .ok_or(BlobError::InvalidEncoding("outboard hash bytes overflow"))?;
        if reader.remaining() < required_hash_bytes {
            return Err(BlobError::InvalidEncoding("truncated outboard hashes"));
        }
        let mut chunk_hashes = Vec::with_capacity(hash_count);
        for _ in 0..hash_count {
            chunk_hashes.push(reader.hash()?);
        }
        reader.finish()?;
        let tree = Self::from_chunk_hashes(total_len, chunk_hashes)?;
        if tree.root != declared_root {
            return Err(BlobError::HashMismatch);
        }
        Ok(tree)
    }

    /// Builds a tree from precomputed chunk hashes.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if the chunk hash count does not match `total_len`.
    pub fn from_chunk_hashes(total_len: u64, chunk_hashes: Vec<Hash>) -> Result<Self, BlobError> {
        let chunk_count = chunk_count_for_len(total_len)?;
        if u64::try_from(chunk_hashes.len()).unwrap_or(u64::MAX) != u64::from(chunk_count) {
            return Err(BlobError::InvalidEncoding(
                "chunk hash count does not match length",
            ));
        }
        let group_count = group_count_for_chunks(chunk_count);
        let mut group_hashes = Vec::with_capacity(usize::try_from(group_count).unwrap_or(0));
        for group_index in 0..group_count {
            let start = group_index.saturating_mul(u32::try_from(GROUP_CHUNKS).unwrap_or(1));
            let count = chunks_in_group(group_index, chunk_count);
            let start_usize = usize::try_from(start).unwrap_or(usize::MAX);
            let count_usize = usize::try_from(count).unwrap_or(usize::MAX);
            let slice = chunk_hashes
                .get(start_usize..start_usize.saturating_add(count_usize))
                .ok_or(BlobError::InvalidEncoding("chunk hash slice out of bounds"))?;
            group_hashes.push(hash_group(group_index, slice)?);
        }
        let levels = build_levels(&group_hashes)?;
        let root = compute_root(group_count, &levels)?;
        Ok(Self {
            total_len,
            chunk_hashes,
            group_hashes,
            levels,
            root,
        })
    }

    /// Encodes the outboard format.
    #[must_use]
    pub fn outboard_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(33 + self.chunk_hashes.len() * HASH_LEN);
        out.extend_from_slice(&OUTBOARD_MAGIC);
        out.push(OUTBOARD_VERSION);
        put_u32(&mut out, u32::try_from(CHUNK_SIZE).unwrap_or(0));
        put_u32(&mut out, u32::try_from(GROUP_CHUNKS).unwrap_or(0));
        put_u64(&mut out, self.total_len);
        put_hash(&mut out, &self.root);
        put_u32(
            &mut out,
            u32::try_from(self.chunk_hashes.len()).unwrap_or(0),
        );
        for hash in &self.chunk_hashes {
            put_hash(&mut out, hash);
        }
        out
    }

    /// Returns the root hash.
    #[must_use]
    pub const fn root_hash(&self) -> Hash {
        self.root
    }

    /// Returns total plaintext bytes.
    #[must_use]
    pub const fn total_len(&self) -> u64 {
        self.total_len
    }

    /// Returns number of chunks.
    #[must_use]
    pub fn chunk_count(&self) -> u32 {
        u32::try_from(self.chunk_hashes.len()).unwrap_or(0)
    }

    /// Returns the hash for chunk `index`.
    #[must_use]
    pub fn chunk_hash(&self, index: u32) -> Option<&Hash> {
        usize::try_from(index)
            .ok()
            .and_then(|i| self.chunk_hashes.get(i))
    }

    /// Returns the expected plaintext length of chunk `index`.
    #[must_use]
    pub fn chunk_len(&self, index: u32) -> Option<usize> {
        if index >= self.chunk_count() {
            return None;
        }
        let start = u64::from(index).saturating_mul(u64::try_from(CHUNK_SIZE).unwrap_or(1));
        let remaining = self.total_len.saturating_sub(start);
        usize::try_from(remaining.min(u64::try_from(CHUNK_SIZE).unwrap_or(0))).ok()
    }

    /// Builds a proof and verifies a local zero-copy range over full data.
    ///
    /// The range must be chunk-aligned (offset multiple of 16 KiB, length
    /// multiple of 16 KiB unless it reaches the end of the blob).
    ///
    /// # Errors
    ///
    /// Returns range, encoding, or hash mismatch errors.
    pub fn verified_range<'a>(
        &self,
        full_data: &'a [u8],
        offset: u64,
        length: u64,
    ) -> Result<&'a [u8], BlobError> {
        if u64::try_from(full_data.len()).ok() != Some(self.total_len) {
            return Err(BlobError::InvalidEncoding("data length mismatch"));
        }
        let (start_chunk, end_chunk) = validate_range(self, offset, length)?;
        for chunk_index in start_chunk..end_chunk {
            let chunk_offset =
                u64::from(chunk_index).saturating_mul(u64::try_from(CHUNK_SIZE).unwrap_or(1));
            let chunk_len = self
                .chunk_len(chunk_index)
                .ok_or(BlobError::RangeOutOfBounds)?;
            let start = usize::try_from(chunk_offset).map_err(|_| BlobError::RangeOutOfBounds)?;
            let slice = full_data
                .get(start..start.saturating_add(chunk_len))
                .ok_or(BlobError::RangeOutOfBounds)?;
            let expected = self
                .chunk_hash(chunk_index)
                .ok_or(BlobError::RangeOutOfBounds)?;
            if hash_bytes(slice)? != *expected {
                return Err(BlobError::HashMismatch);
            }
        }
        let start = usize::try_from(offset).map_err(|_| BlobError::RangeOutOfBounds)?;
        let len = usize::try_from(length).map_err(|_| BlobError::RangeOutOfBounds)?;
        full_data
            .get(start..start.saturating_add(len))
            .ok_or(BlobError::RangeOutOfBounds)
    }

    /// Validates chunk alignment and bounds for a range, returning chunk bounds.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::RangeOutOfBounds`] when offset or length is invalid.
    pub fn chunk_range(&self, offset: u64, length: u64) -> Result<(u32, u32), BlobError> {
        validate_range(self, offset, length)
    }

    /// Validates a chunk-aligned range and verifies supplied range bytes.
    ///
    /// # Errors
    ///
    /// Returns range, length, encoding, or hash mismatch errors.
    pub fn verify_range_slice(
        &self,
        offset: u64,
        length: u64,
        range_data: &[u8],
    ) -> Result<(), BlobError> {
        let (start_chunk, end_chunk) = validate_range(self, offset, length)?;
        if u64::try_from(range_data.len()).ok() != Some(length) {
            return Err(BlobError::InvalidEncoding("range data length mismatch"));
        }
        for chunk_index in start_chunk..end_chunk {
            let chunk_offset =
                u64::from(chunk_index).saturating_mul(u64::try_from(CHUNK_SIZE).unwrap_or(1));
            let chunk_len = self
                .chunk_len(chunk_index)
                .ok_or(BlobError::RangeOutOfBounds)?;
            let relative = usize::try_from(chunk_offset.saturating_sub(offset))
                .map_err(|_| BlobError::RangeOutOfBounds)?;
            let slice = range_data
                .get(relative..relative.saturating_add(chunk_len))
                .ok_or(BlobError::RangeOutOfBounds)?;
            let expected = self
                .chunk_hash(chunk_index)
                .ok_or(BlobError::RangeOutOfBounds)?;
            if hash_bytes(slice)? != *expected {
                return Err(BlobError::HashMismatch);
            }
        }
        Ok(())
    }

    /// Builds a bounded Merkle range proof for a chunk-aligned range.
    ///
    /// # Errors
    ///
    /// Returns range or backend errors.
    pub fn range_proof(&self, offset: u64, length: u64) -> Result<RangeProof, BlobError> {
        let (start_chunk, end_chunk) = validate_range(self, offset, length)?;
        let group_size = u32::try_from(GROUP_CHUNKS).unwrap_or(1);
        let touched_groups = if start_chunk < end_chunk {
            end_chunk
                .div_ceil(group_size)
                .saturating_sub(start_chunk / group_size)
        } else {
            0
        };
        let mut groups = Vec::with_capacity(usize::try_from(touched_groups).unwrap_or(0));
        if start_chunk < end_chunk {
            let start_group = start_chunk / group_size;
            let end_group = end_chunk.div_ceil(group_size);
            for group_index in start_group..end_group {
                let start_chunk_index = group_index.saturating_mul(group_size);
                let count = chunks_in_group(group_index, self.chunk_count());
                let start_usize = usize::try_from(start_chunk_index).unwrap_or(usize::MAX);
                let count_usize = usize::try_from(count).unwrap_or(usize::MAX);
                let hashes = self
                    .chunk_hashes
                    .get(start_usize..start_usize.saturating_add(count_usize))
                    .ok_or(BlobError::InvalidEncoding(
                        "group chunk slice out of bounds",
                    ))?
                    .to_vec();
                let group_hash = *self
                    .group_hashes
                    .get(usize::try_from(group_index).unwrap_or(usize::MAX))
                    .ok_or(BlobError::InvalidEncoding("group hash missing"))?;
                let proof = self.group_proof(group_index, group_hash)?;
                groups.push(GroupChunkProof {
                    group_index: u64::from(group_index),
                    chunk_hashes: hashes,
                    proof,
                });
            }
        }
        Ok(RangeProof {
            root: self.root,
            total_len: self.total_len,
            offset,
            length,
            groups,
        })
    }

    /// Builds a binary tree inclusion proof for one group hash.
    fn group_proof(&self, group_index: u32, group_hash: Hash) -> Result<GroupProof, BlobError> {
        let leaf = hash_leaf(group_index, &group_hash)?;
        let mut siblings = Vec::with_capacity(self.levels.len());
        let mut index = usize::try_from(group_index)
            .map_err(|_| BlobError::InvalidEncoding("group index overflow"))?;
        let mut current = leaf;
        for level in &self.levels {
            if level.len() <= 1 {
                break;
            }
            let sibling_index = if index % 2 == 0 { index + 1 } else { index - 1 };
            let bounded = sibling_index.min(level.len().saturating_sub(1));
            let sibling_hash = *level
                .get(bounded)
                .ok_or(BlobError::InvalidEncoding("group proof sibling missing"))?;
            let is_left = index % 2 == 1;
            siblings.push(GroupSibling {
                hash: sibling_hash,
                is_left,
            });
            current = if is_left {
                hash_node(&sibling_hash, &current)?
            } else {
                hash_node(&current, &sibling_hash)?
            };
            index /= 2;
        }
        let expected = self
            .levels
            .last()
            .and_then(|level| level.first())
            .copied()
            .ok_or(BlobError::InvalidEncoding("empty group tree"))?;
        if current != expected {
            return Err(BlobError::HashMismatch);
        }
        Ok(GroupProof {
            group_index: u64::from(group_index),
            group_hash,
            siblings,
        })
    }
}

/// Verifies a range proof against `expected_root` and returned `data`.
///
/// # Errors
///
/// Returns range, encoding, or hash mismatch errors.
pub fn verify_range_proof(
    proof: &RangeProof,
    expected_root: Hash,
    data: &[u8],
) -> Result<(), BlobError> {
    if proof.root != expected_root {
        return Err(BlobError::HashMismatch);
    }
    let chunk_count = chunk_count_for_len(proof.total_len)?;
    let group_count = group_count_for_chunks(chunk_count);
    let (start_chunk, end_chunk) = validate_range_raw(proof.total_len, proof.offset, proof.length)?;
    if u64::try_from(data.len()).ok() != Some(proof.length) {
        return Err(BlobError::InvalidEncoding("range data length mismatch"));
    }
    let expected_groups = if start_chunk < end_chunk {
        let group_size = u32::try_from(GROUP_CHUNKS).unwrap_or(1);
        (start_chunk / group_size)..end_chunk.div_ceil(group_size)
    } else {
        0..0
    };
    if u64::try_from(proof.groups.len()).ok()
        != Some(u64::from(
            expected_groups.end.saturating_sub(expected_groups.start),
        ))
    {
        return Err(BlobError::InvalidEncoding(
            "range proof group count mismatch",
        ));
    }
    let mut next_group = expected_groups.start;
    for group in &proof.groups {
        if group.group_index != u64::from(next_group) {
            return Err(BlobError::InvalidEncoding(
                "range proof group order mismatch",
            ));
        }
        if next_group >= group_count {
            return Err(BlobError::RangeOutOfBounds);
        }
        let expected_chunks = chunks_in_group(next_group, chunk_count);
        if u32::try_from(group.chunk_hashes.len()).ok() != Some(expected_chunks) {
            return Err(BlobError::InvalidEncoding(
                "group chunk hash count mismatch",
            ));
        }
        let group_hash = hash_group(next_group, &group.chunk_hashes)?;
        if group.proof.group_index != u64::from(next_group) || group.proof.group_hash != group_hash
        {
            return Err(BlobError::HashMismatch);
        }
        let tree_root = verify_group_proof(&group.proof, group_count)?;
        let computed_root = compute_root_from_tree_root(group_count, &tree_root)?;
        if computed_root != proof.root {
            return Err(BlobError::HashMismatch);
        }
        next_group = next_group.saturating_add(1);
    }
    if next_group != expected_groups.end {
        return Err(BlobError::InvalidEncoding("missing range proof groups"));
    }
    // Verify each requested chunk's bytes against the hashes in the proof.
    let group_size = u32::try_from(GROUP_CHUNKS).unwrap_or(1);
    for chunk_index in start_chunk..end_chunk {
        let group_index = chunk_index / group_size;
        let Some(group) = proof.groups.get(
            usize::try_from(group_index.saturating_sub(expected_groups.start))
                .unwrap_or(usize::MAX),
        ) else {
            return Err(BlobError::InvalidEncoding("missing group for chunk"));
        };
        let local = usize::try_from(chunk_index % group_size).unwrap_or(usize::MAX);
        let expected = group
            .chunk_hashes
            .get(local)
            .ok_or(BlobError::InvalidEncoding("missing chunk hash in group"))?;
        let chunk_offset =
            u64::from(chunk_index).saturating_mul(u64::try_from(CHUNK_SIZE).unwrap_or(1));
        let remaining = proof.total_len.saturating_sub(chunk_offset);
        let chunk_len = usize::try_from(remaining.min(u64::try_from(CHUNK_SIZE).unwrap_or(0)))
            .map_err(|_| BlobError::RangeOutOfBounds)?;
        let data_start = usize::try_from(chunk_offset.saturating_sub(proof.offset))
            .map_err(|_| BlobError::RangeOutOfBounds)?;
        let chunk = data
            .get(data_start..data_start.saturating_add(chunk_len))
            .ok_or(BlobError::RangeOutOfBounds)?;
        if hash_bytes(chunk)? != *expected {
            return Err(BlobError::HashMismatch);
        }
    }
    Ok(())
}

/// Encodes a range proof canonically.
#[must_use]
pub fn encode_range_proof(proof: &RangeProof) -> Vec<u8> {
    let mut out = Vec::new();
    put_hash(&mut out, &proof.root);
    put_u64(&mut out, proof.total_len);
    put_u64(&mut out, proof.offset);
    put_u64(&mut out, proof.length);
    put_u32(&mut out, u32::try_from(proof.groups.len()).unwrap_or(0));
    for group in &proof.groups {
        put_u64(&mut out, group.group_index);
        put_u32(
            &mut out,
            u32::try_from(group.chunk_hashes.len()).unwrap_or(0),
        );
        for hash in &group.chunk_hashes {
            put_hash(&mut out, hash);
        }
        put_u64(&mut out, group.proof.group_index);
        put_hash(&mut out, &group.proof.group_hash);
        put_u32(
            &mut out,
            u32::try_from(group.proof.siblings.len()).unwrap_or(0),
        );
        for sibling in &group.proof.siblings {
            put_hash(&mut out, &sibling.hash);
            out.push(u8::from(sibling.is_left));
        }
    }
    out
}

/// Decodes a range proof strictly.
///
/// # Errors
///
/// Returns [`BlobError::InvalidEncoding`] for malformed or oversized proofs.
pub fn decode_range_proof(bytes: &[u8]) -> Result<RangeProof, BlobError> {
    let mut reader = WireReader::new(bytes);
    let root = reader.hash()?;
    let total_len = reader.u64()?;
    let offset = reader.u64()?;
    let length = reader.u64()?;
    let group_count = reader.u32()?;
    if group_count > MAX_CHUNKS {
        return Err(BlobError::InvalidEncoding(
            "proof group count exceeds limit",
        ));
    }
    let mut groups = Vec::new();
    for _ in 0..group_count {
        let group_index = reader.u64()?;
        let hash_count = reader.u32()?;
        if hash_count > u32::try_from(GROUP_CHUNKS).unwrap_or(0) {
            return Err(BlobError::InvalidEncoding(
                "group has too many chunk hashes",
            ));
        }
        let mut chunk_hashes = Vec::new();
        for _ in 0..hash_count {
            chunk_hashes.push(reader.hash()?);
        }
        let proof_group_index = reader.u64()?;
        let proof_group_hash = reader.hash()?;
        let sibling_count = reader.u32()?;
        if usize::try_from(sibling_count).unwrap_or(usize::MAX) > MAX_PROOF_DEPTH {
            return Err(BlobError::InvalidEncoding("group proof too deep"));
        }
        let mut siblings = Vec::new();
        for _ in 0..sibling_count {
            let hash = reader.hash()?;
            let flag = reader.u8()?;
            let is_left = match flag {
                0 => false,
                1 => true,
                _ => return Err(BlobError::InvalidEncoding("invalid proof side flag")),
            };
            siblings.push(GroupSibling { hash, is_left });
        }
        groups.push(GroupChunkProof {
            group_index,
            chunk_hashes,
            proof: GroupProof {
                group_index: proof_group_index,
                group_hash: proof_group_hash,
                siblings,
            },
        });
    }
    reader.finish()?;
    Ok(RangeProof {
        root,
        total_len,
        offset,
        length,
        groups,
    })
}

/// Holds all chunk hashes of a touched group plus its inclusion proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupChunkProof {
    /// Group index.
    pub group_index: u64,
    /// All chunk hashes in this group, including boundary siblings.
    pub chunk_hashes: Vec<Hash>,
    /// Binary group-tree inclusion proof.
    pub proof: GroupProof,
}

/// Binary Merkle inclusion proof for one group hash.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupProof {
    /// Group index.
    pub group_index: u64,
    /// Group hash being proven.
    pub group_hash: Hash,
    /// Sibling hashes from leaf to root.
    pub siblings: Vec<GroupSibling>,
}

/// One sibling step in a group proof.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupSibling {
    /// Sibling hash.
    pub hash: Hash,
    /// Whether the sibling is on the left of the current node.
    pub is_left: bool,
}

/// Response for a verified chunk-aligned range request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeProof {
    /// Blob root hash.
    pub root: Hash,
    /// Total blob plaintext length.
    pub total_len: u64,
    /// Requested offset (chunk-aligned).
    pub offset: u64,
    /// Requested length.
    pub length: u64,
    /// Proofs for all touched groups.
    pub groups: Vec<GroupChunkProof>,
}

/// Computes a domain-separated SHA-384 hash.
fn hash_bytes(bytes: &[u8]) -> Result<Hash, BlobError> {
    sha384(bytes).map_err(|_| BlobError::Backend("sha384 failed"))
}

/// Hashes one chunk group from its ordered chunk hashes.
fn hash_group(group_index: u32, chunk_hashes: &[Hash]) -> Result<Hash, BlobError> {
    let mut payload = Vec::with_capacity(GROUP_DOMAIN.len() + 12 + chunk_hashes.len() * HASH_LEN);
    payload.extend_from_slice(GROUP_DOMAIN);
    put_u64(&mut payload, u64::from(group_index));
    put_u32(&mut payload, u32::try_from(chunk_hashes.len()).unwrap_or(0));
    for hash in chunk_hashes {
        payload.extend_from_slice(hash);
    }
    hash_bytes(&payload)
}

/// Hashes a group-tree leaf.
fn hash_leaf(group_index: u32, group_hash: &Hash) -> Result<Hash, BlobError> {
    let mut payload = Vec::with_capacity(LEAF_DOMAIN.len() + 8 + HASH_LEN);
    payload.extend_from_slice(LEAF_DOMAIN);
    put_u64(&mut payload, u64::from(group_index));
    payload.extend_from_slice(group_hash);
    hash_bytes(&payload)
}

/// Hashes an internal group-tree node.
fn hash_node(left: &Hash, right: &Hash) -> Result<Hash, BlobError> {
    let mut payload = Vec::with_capacity(NODE_DOMAIN.len() + HASH_LEN * 2);
    payload.extend_from_slice(NODE_DOMAIN);
    payload.extend_from_slice(left);
    payload.extend_from_slice(right);
    hash_bytes(&payload)
}

/// Builds group-tree levels by duplicating the last odd leaf.
fn build_levels(group_hashes: &[Hash]) -> Result<Vec<Vec<Hash>>, BlobError> {
    if group_hashes.is_empty() {
        return Ok(Vec::new());
    }
    let mut leaves = Vec::with_capacity(group_hashes.len());
    for (index, hash) in group_hashes.iter().enumerate() {
        let group_index =
            u32::try_from(index).map_err(|_| BlobError::InvalidEncoding("group index overflow"))?;
        leaves.push(hash_leaf(group_index, hash)?);
    }
    let mut levels = vec![leaves];
    let mut level_index = 0;
    while let Some(current) = levels.get(level_index) {
        if current.len() <= 1 {
            break;
        }
        let mut next = Vec::with_capacity(current.len().div_ceil(2));
        let mut index = 0;
        while index < current.len() {
            let left = current[index];
            let right = current.get(index + 1).copied().unwrap_or(left);
            next.push(hash_node(&left, &right)?);
            index += 2;
        }
        levels.push(next);
        level_index += 1;
    }
    Ok(levels)
}

/// Computes the root hash including group count domain separation.
fn compute_root(group_count: u32, levels: &[Vec<Hash>]) -> Result<Hash, BlobError> {
    if group_count == 0 {
        return empty_root();
    }
    let tree_root = levels
        .last()
        .and_then(|level| level.first())
        .copied()
        .ok_or(BlobError::InvalidEncoding("missing tree root"))?;
    compute_root_from_tree_root(group_count, &tree_root)
}

/// Computes the root hash from a group tree root.
fn compute_root_from_tree_root(group_count: u32, tree_root: &Hash) -> Result<Hash, BlobError> {
    if group_count == 0 {
        return empty_root();
    }
    let mut payload = Vec::with_capacity(ROOT_DOMAIN.len() + 8 + HASH_LEN);
    payload.extend_from_slice(ROOT_DOMAIN);
    put_u64(&mut payload, u64::from(group_count));
    payload.extend_from_slice(tree_root);
    hash_bytes(&payload)
}

/// Verifies a group inclusion proof and returns the group tree root.
fn verify_group_proof(proof: &GroupProof, group_count: u32) -> Result<Hash, BlobError> {
    let group_index = u32::try_from(proof.group_index)
        .map_err(|_| BlobError::InvalidEncoding("group index overflow"))?;
    if group_index >= group_count {
        return Err(BlobError::RangeOutOfBounds);
    }
    let mut current = hash_leaf(group_index, &proof.group_hash)?;
    for sibling in &proof.siblings {
        current = if sibling.is_left {
            hash_node(&sibling.hash, &current)?
        } else {
            hash_node(&current, &sibling.hash)?
        };
    }
    Ok(current)
}

/// Validates range alignment and bounds against a tree.
fn validate_range(tree: &MerkleTree, offset: u64, length: u64) -> Result<(u32, u32), BlobError> {
    validate_range_raw(tree.total_len, offset, length)
}

/// Validates range alignment and bounds against a total length.
fn validate_range_raw(total_len: u64, offset: u64, length: u64) -> Result<(u32, u32), BlobError> {
    let end = offset
        .checked_add(length)
        .ok_or(BlobError::RangeOutOfBounds)?;
    if offset > total_len || end > total_len {
        return Err(BlobError::RangeOutOfBounds);
    }
    let chunk_size = u64::try_from(CHUNK_SIZE).unwrap_or(u64::MAX);
    if !offset.is_multiple_of(chunk_size) {
        return Err(BlobError::RangeOutOfBounds);
    }
    if length == 0 {
        let start_chunk =
            u32::try_from(offset / chunk_size).map_err(|_| BlobError::RangeOutOfBounds)?;
        return Ok((start_chunk, start_chunk));
    }
    if !length.is_multiple_of(chunk_size) && end != total_len {
        return Err(BlobError::RangeOutOfBounds);
    }
    let start_chunk =
        u32::try_from(offset / chunk_size).map_err(|_| BlobError::RangeOutOfBounds)?;
    let end_chunk =
        u32::try_from(end.div_ceil(chunk_size)).map_err(|_| BlobError::RangeOutOfBounds)?;
    Ok((start_chunk, end_chunk))
}
