// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-blobs`: SHA-384 Merkle verified streaming, resumable downloads,
//! on-disk storage lifecycle, storage quotas, compression manifests, and
//! authorized blob tickets.
//!
//! Fixed 16 KiB chunks are grouped into 16-chunk groups (256 KiB). Outboards
//! carry chunk hashes; range proofs carry all chunk hashes of touched groups
//! plus binary group-tree inclusion paths, bounding boundary overhead to about
//! two chunk groups per request.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; capability structs are intentional"
)]

extern crate alloc;

pub mod bitfield;
pub mod compression;
pub mod error;
pub mod merkle;
pub mod raptorq;
pub mod storage;
pub mod stream;
pub mod ticket;
pub mod wire;

pub use bitfield::ChunkBitfield;
pub use compression::{
    CompressedBlob, CompressionCodec, CompressionConfig, CompressionFrame, CompressionManifest,
    DEFAULT_FRAME_SIZE, MAX_DECOMPRESSED_BYTES, MAX_MANIFEST_JSON_BYTES, SignedCompressionManifest,
    decompress_payload,
};
pub use error::BlobError;
pub use merkle::{
    CHUNK_SIZE, GROUP_CHUNKS, GROUP_SIZE, HASH_LEN, Hash, MAX_CHUNKS, MerkleTree, RangeProof,
    decode_range_proof, empty_root, encode_range_proof, verify_range_proof,
};
pub use raptorq::E0RaptorQObject;
pub use storage::{
    BITFIELD_EXT, BlobAccounting, BlobPaths, BlobStore, DATA_EXT, GcReport, OUTBOARD_EXT,
    QuotaConfig, StorageExplainEntry, StoredBlob,
};
pub use stream::{
    ChunkPeer, ChunkWriter, DownloadReport, MemoryChunkWriter, RangeRequest, RangeResponse,
    ResumableDownload, build_range_response, download_from_peers, is_chunk_aligned,
};
pub use ticket::BlobTicket;

#[cfg(kani)]
mod kani_proofs {
    include!("../kani/bitfield.rs");
}
