// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Verified streaming range responses, resumable downloads, and multi-peer
//! chunk downloaders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::too_many_arguments,
    reason = "streaming chunk windows and range framing are bounded by validated chunk counts"
)]

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use net_crypto::hash::sha384;

use crate::bitfield::ChunkBitfield;
use crate::error::BlobError;
use crate::merkle::{
    Hash, MerkleTree, RangeProof, decode_range_proof, encode_range_proof, verify_range_proof,
};
use crate::wire::{WireReader, put_bytes};

/// Range response magic.
pub const RANGE_RESPONSE_MAGIC: [u8; 4] = *b"QLRR";

/// Chunk-aligned range request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangeRequest {
    /// Blob root hash.
    pub root_hash: Hash,
    /// Requested offset (multiple of 16 KiB).
    pub offset: u64,
    /// Requested length.
    pub length: u64,
}

/// Verified range response carrying data plus the bounded Merkle proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeResponse {
    /// Bounded Merkle range proof.
    pub proof: RangeProof,
    /// Plaintext bytes for the requested range.
    pub data: Vec<u8>,
}

impl RangeResponse {
    /// Encodes the response canonically.
    ///
    /// # Errors
    ///
    /// Returns an encoding error if the proof exceeds the field cap.
    pub fn encode(&self) -> Result<Vec<u8>, BlobError> {
        let proof = encode_range_proof(&self.proof);
        let mut out = Vec::new();
        out.extend_from_slice(&RANGE_RESPONSE_MAGIC);
        put_bytes(&mut out, &proof)?;
        let data_len = u32::try_from(self.data.len())
            .map_err(|_| BlobError::InvalidEncoding("range response data too large"))?;
        out.extend_from_slice(&data_len.to_be_bytes());
        out.extend_from_slice(&self.data);
        Ok(out)
    }

    /// Decodes a response from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, BlobError> {
        let mut reader = WireReader::new(bytes);
        let magic = reader.take(4)?;
        if magic != RANGE_RESPONSE_MAGIC {
            return Err(BlobError::InvalidEncoding("invalid range response magic"));
        }
        let proof_bytes = reader.bytes()?;
        let data_len = usize::try_from(reader.u32()?)
            .map_err(|_| BlobError::InvalidEncoding("range data length overflow"))?;
        let data = reader.take(data_len)?.to_vec();
        reader.finish()?;
        let proof = decode_range_proof(&proof_bytes)?;
        Ok(Self { proof, data })
    }

    /// Verifies the response against the expected root hash.
    ///
    /// # Errors
    ///
    /// Returns range, encoding, or hash mismatch errors.
    pub fn verify(&self, expected_root: Hash) -> Result<(), BlobError> {
        verify_range_proof(&self.proof, expected_root, &self.data)
    }
}

/// Builds a range response from local full data and its tree.
///
/// # Errors
///
/// Returns range or proof construction errors.
pub fn build_range_response(
    tree: &MerkleTree,
    full_data: &[u8],
    request: &RangeRequest,
) -> Result<RangeResponse, BlobError> {
    if tree.root_hash() != request.root_hash {
        return Err(BlobError::HashMismatch);
    }
    let proof = tree.range_proof(request.offset, request.length)?;
    let start = usize::try_from(request.offset).map_err(|_| BlobError::RangeOutOfBounds)?;
    let len = usize::try_from(request.length).map_err(|_| BlobError::RangeOutOfBounds)?;
    let data = full_data
        .get(start..start.saturating_add(len))
        .ok_or(BlobError::RangeOutOfBounds)?
        .to_vec();
    Ok(RangeResponse { proof, data })
}

/// Sink that receives contiguous verified chunks in index order.
pub trait ChunkWriter {
    /// Writes one chunk in ascending index order.
    ///
    /// # Errors
    ///
    /// Returns a writer-defined backend error.
    fn write_chunk(&mut self, index: u32, data: &[u8]) -> Result<(), BlobError>;
}

/// In-memory writer used by tests and small downloads.
#[derive(Debug, Default)]
pub struct MemoryChunkWriter {
    /// Concatenated plaintext bytes written so far.
    data: Vec<u8>,
    /// Chunk indices observed in order.
    indices: Vec<u32>,
}

impl MemoryChunkWriter {
    /// Creates a writer with `capacity` bytes preallocated.
    #[must_use]
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
            indices: Vec::new(),
        }
    }

    /// Returns the concatenated bytes.
    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// Consumes the writer and returns the bytes.
    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    /// Returns written chunk indices.
    #[must_use]
    pub fn indices(&self) -> &[u32] {
        &self.indices
    }
}

impl ChunkWriter for MemoryChunkWriter {
    fn write_chunk(&mut self, index: u32, data: &[u8]) -> Result<(), BlobError> {
        self.indices.push(index);
        self.data.extend_from_slice(data);
        Ok(())
    }
}

/// Resumable verified-chunk downloader with a bounded out-of-order window.
#[derive(Debug)]
pub struct ResumableDownload {
    /// Merkle tree decoded from the outboard.
    tree: MerkleTree,
    /// Bitfield persisted by callers between sessions.
    bitfield: ChunkBitfield,
    /// Maximum out-of-order chunks buffered ahead of the first missing chunk.
    window_limit: usize,
    /// Buffered verified chunks waiting for an earlier gap to fill.
    buffer: BTreeMap<u32, Vec<u8>>,
    /// Next chunk index to write in order.
    drain_cursor: u32,
}

impl ResumableDownload {
    /// Starts or resumes a download from an outboard and optional bitfield.
    ///
    /// # Errors
    ///
    /// Returns encoding or configuration errors.
    pub fn new(
        outboard: &[u8],
        saved_bitfield: Option<&[u8]>,
        window_limit: usize,
    ) -> Result<Self, BlobError> {
        if window_limit == 0 {
            return Err(BlobError::InvalidConfig("window limit must be non-zero"));
        }
        let tree = MerkleTree::from_outboard_bytes(outboard)?;
        let bitfield = match saved_bitfield {
            Some(bytes) => ChunkBitfield::decode(bytes)?,
            None => ChunkBitfield::new(tree.chunk_count())?,
        };
        if bitfield.chunk_count() != tree.chunk_count() {
            return Err(BlobError::InvalidConfig("bitfield chunk count mismatch"));
        }
        let drain_cursor = bitfield
            .first_missing()?
            .unwrap_or_else(|| tree.chunk_count());
        Ok(Self {
            tree,
            bitfield,
            window_limit,
            buffer: BTreeMap::new(),
            drain_cursor,
        })
    }

    /// Returns the Merkle tree.
    #[must_use]
    pub const fn tree(&self) -> &MerkleTree {
        &self.tree
    }

    /// Returns the current bitfield.
    #[must_use]
    pub const fn bitfield(&self) -> &ChunkBitfield {
        &self.bitfield
    }

    /// Encodes progress for resumption.
    #[must_use]
    pub fn bitfield_bytes(&self) -> Vec<u8> {
        self.bitfield.encode()
    }

    /// Returns whether all chunks have been accepted.
    ///
    /// # Errors
    ///
    /// Returns bitfield errors.
    pub fn is_complete(&self) -> Result<bool, BlobError> {
        self.bitfield.is_complete()
    }

    /// Returns the first missing chunk index, if any.
    ///
    /// # Errors
    ///
    /// Returns bitfield errors.
    pub fn first_missing(&self) -> Result<Option<u32>, BlobError> {
        let total = self.tree.chunk_count();
        if self.drain_cursor < total {
            Ok(Some(self.drain_cursor))
        } else {
            Ok(None)
        }
    }

    /// Returns the number of chunks buffered out of order.
    #[must_use]
    pub fn buffered_chunks(&self) -> usize {
        self.buffer.len()
    }

    /// Verifies and accepts one chunk, then drains contiguous chunks to writer.
    ///
    /// # Errors
    ///
    /// Returns hash mismatch, windows-full, range, or writer errors.
    pub fn accept_chunk(
        &mut self,
        index: u32,
        data: &[u8],
        writer: &mut impl ChunkWriter,
    ) -> Result<bool, BlobError> {
        if index >= self.tree.chunk_count() {
            return Err(BlobError::BitfieldOutOfRange);
        }
        if self.bitfield.contains(index)? {
            return Ok(false);
        }
        if self.buffer.contains_key(&index) {
            self.drain(writer)?;
            return Ok(false);
        }
        let expected_len = self
            .tree
            .chunk_len(index)
            .ok_or(BlobError::BitfieldOutOfRange)?;
        if data.len() != expected_len {
            return Err(BlobError::HashMismatch);
        }
        let digest = sha384(data).map_err(|_| BlobError::Backend("sha384 failed"))?;
        let expected = self
            .tree
            .chunk_hash(index)
            .ok_or(BlobError::BitfieldOutOfRange)?;
        if digest != *expected {
            return Err(BlobError::HashMismatch);
        }
        let window_limit = self
            .window_limit
            .min(usize::try_from(u32::MAX).unwrap_or(usize::MAX));
        let window = u32::try_from(window_limit).unwrap_or(u32::MAX);
        if index >= self.drain_cursor.saturating_add(window) && !self.buffer.contains_key(&index) {
            return Err(BlobError::DownloadWindowFull);
        }
        let _inserted = self.buffer.insert(index, data.to_vec());
        self.drain(writer)?;
        Ok(true)
    }

    /// Writes all contiguous ready chunks and advances the missing pointer.
    fn drain(&mut self, writer: &mut impl ChunkWriter) -> Result<(), BlobError> {
        let total_chunks = self.tree.chunk_count();
        while self.drain_cursor < total_chunks {
            if self.bitfield.contains(self.drain_cursor)? {
                self.drain_cursor = self.drain_cursor.saturating_add(1);
                continue;
            }
            let Some(chunk) = self.buffer.get(&self.drain_cursor) else {
                break;
            };
            writer.write_chunk(self.drain_cursor, chunk)?;
            let _changed = self.bitfield.set(self.drain_cursor)?;
            let _removed = self.buffer.remove(&self.drain_cursor);
            self.drain_cursor = self.drain_cursor.saturating_add(1);
        }
        Ok(())
    }
}

/// Peer source of individual verified chunks.
pub trait ChunkPeer {
    /// Fetches chunk `index` for `root_hash`, returning an error if unavailable.
    ///
    /// # Errors
    ///
    /// Returns a peer error when the peer lacks the chunk or fails.
    fn fetch_chunk(&mut self, root_hash: &Hash, index: u32) -> Result<Vec<u8>, BlobError>;
}

/// Multi-peer download report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadReport {
    /// Total chunks accepted from peers.
    pub chunks_downloaded: u32,
    /// Total bytes written through the writer.
    pub bytes_written: u64,
    /// Failed peer attempts before success.
    pub peer_failures: u32,
}

/// Downloads all missing chunks using multiple peers with failover on corrupt
/// or unavailable chunks.
///
/// # Errors
///
/// Returns peer, hash mismatch, window, or writer errors if no peer can supply
/// a required chunk.
pub fn download_from_peers<P: ChunkPeer>(
    peers: &mut [P],
    outboard: &[u8],
    saved_bitfield: Option<&[u8]>,
    window_limit: usize,
    writer: &mut impl ChunkWriter,
) -> Result<DownloadReport, BlobError> {
    if peers.is_empty() {
        return Err(BlobError::InvalidConfig(
            "at least one download peer is required",
        ));
    }
    let mut download = ResumableDownload::new(outboard, saved_bitfield, window_limit)?;
    let root = download.tree().root_hash();
    let total_chunks = download.tree().chunk_count();
    let mut report = DownloadReport {
        chunks_downloaded: 0,
        bytes_written: 0,
        peer_failures: 0,
    };
    for chunk_index in 0..total_chunks {
        if download.bitfield().contains(chunk_index)? {
            continue;
        }
        let mut accepted = false;
        for attempt in 0..peers.len() {
            let peer_index = (usize::try_from(chunk_index).unwrap_or(0) + attempt) % peers.len();
            let Some(peer) = peers.get_mut(peer_index) else {
                continue;
            };
            match peer.fetch_chunk(&root, chunk_index) {
                Ok(data) => {
                    let expected_len = download
                        .tree()
                        .chunk_len(chunk_index)
                        .ok_or(BlobError::BitfieldOutOfRange)?;
                    let before = download.buffered_chunks();
                    match download.accept_chunk(chunk_index, &data, writer) {
                        Ok(_) => {
                            if download.buffered_chunks() <= before
                                || download.bitfield().contains(chunk_index)?
                            {
                                report.chunks_downloaded =
                                    report.chunks_downloaded.saturating_add(1);
                                report.bytes_written = report
                                    .bytes_written
                                    .saturating_add(u64::try_from(expected_len).unwrap_or(0));
                                accepted = true;
                                break;
                            }
                        }
                        Err(BlobError::HashMismatch) => {
                            report.peer_failures = report.peer_failures.saturating_add(1);
                        }
                        Err(error) => return Err(error),
                    }
                }
                Err(_) => {
                    report.peer_failures = report.peer_failures.saturating_add(1);
                }
            }
        }
        if !accepted {
            return Err(BlobError::DownloadIncomplete);
        }
    }
    if !download.is_complete()? {
        return Err(BlobError::DownloadIncomplete);
    }
    Ok(report)
}

/// Returns whether a chunk is exactly one 16 KiB boundary slice.
#[must_use]
pub const fn is_chunk_aligned(offset: u64) -> bool {
    offset.is_multiple_of(16_384)
}
