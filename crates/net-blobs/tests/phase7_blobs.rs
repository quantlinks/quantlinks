// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 7 net-blobs tests: Merkle streaming, resumable/multi-peer download,
//! storage lifecycle/quota/GC, compression manifests, tickets, and E0 compat.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::let_underscore_must_use,
    clippy::missing_docs_in_private_items,
    clippy::shadow_reuse,
    clippy::shadow_same,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic Merkle/storage/compression fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::PathBuf;

use net_auth::{Capability, Delegation, Lease, TimeConfidence};
use net_blobs::compression::{
    CompressedBlob, CompressionCodec, CompressionConfig, decompress_payload,
};
use net_blobs::{
    BITFIELD_EXT, BlobError, BlobStore, BlobTicket, CHUNK_SIZE, ChunkBitfield, ChunkPeer, DATA_EXT,
    E0RaptorQObject, MemoryChunkWriter, MerkleTree, OUTBOARD_EXT, QuotaConfig, RangeRequest,
    RangeResponse, ResumableDownload, SignedCompressionManifest, build_range_response,
    decode_range_proof, download_from_peers, empty_root, encode_range_proof, is_chunk_aligned,
    verify_range_proof,
};
use net_crypto::SignatureKeyPair;
use net_crypto::identity::identity_from_seed;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| u8::try_from((index.wrapping_mul(31).wrapping_add(7)) % 251).unwrap())
        .collect()
}

fn temp_root(label: &str) -> PathBuf {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "quantlinks-blobs-{label}-{}-{id}",
        std::process::id()
    ))
}

fn stored_size(data: &[u8]) -> u64 {
    let tree = MerkleTree::from_data(data).unwrap();
    let mut bitfield = ChunkBitfield::new(tree.chunk_count()).unwrap();
    bitfield.set_range(0, tree.chunk_count()).unwrap();
    u64::try_from(data.len() + tree.outboard_bytes().len() + bitfield.encode().len()).unwrap()
}

#[test]
fn merkle_streaming_proofs_and_tamper_fail_closed() {
    let len = 20 * CHUNK_SIZE + 500;
    let data = pattern(len);
    let tree = MerkleTree::from_data(&data).unwrap();
    assert_eq!(tree.total_len(), u64::try_from(len).unwrap());
    assert_eq!(tree.chunk_count(), 21);
    assert_eq!(tree.chunk_len(20), Some(500));
    assert_eq!(tree.chunk_len(21), None);

    let outboard = tree.outboard_bytes();
    let decoded = MerkleTree::from_outboard_bytes(&outboard).unwrap();
    assert_eq!(decoded.root_hash(), tree.root_hash());
    assert_eq!(decoded.outboard_bytes(), outboard);

    // Empty blob has a deterministic domain-separated root.
    let empty = MerkleTree::from_data(&[]).unwrap();
    assert_eq!(empty.root_hash(), empty_root().unwrap());
    assert_eq!(empty.chunk_count(), 0);
    let empty_outboard = empty.outboard_bytes();
    assert_eq!(
        MerkleTree::from_outboard_bytes(&empty_outboard)
            .unwrap()
            .root_hash(),
        empty.root_hash()
    );

    // Local zero-copy verified range.
    let offset = 14 * CHUNK_SIZE;
    let length = 4 * CHUNK_SIZE;
    let local = tree
        .verified_range(&data, offset as u64, length as u64)
        .unwrap();
    assert_eq!(local, &data[offset..offset + length]);
    assert!(matches!(
        tree.verified_range(&data, 1, length as u64),
        Err(BlobError::RangeOutOfBounds)
    ));

    // Range proof spanning the group boundary (groups 0 and 1).
    let request = RangeRequest {
        root_hash: tree.root_hash(),
        offset: offset as u64,
        length: length as u64,
    };
    let response = build_range_response(&tree, &data, &request).unwrap();
    assert_eq!(response.proof.groups.len(), 2);
    assert_eq!(response.data.len(), length);
    response.verify(tree.root_hash()).unwrap();

    let encoded = response.encode().unwrap();
    let decoded_response = RangeResponse::decode(&encoded).unwrap();
    assert_eq!(decoded_response, response);
    decoded_response.verify(tree.root_hash()).unwrap();

    let proof_bytes = encode_range_proof(&response.proof);
    let decoded_proof = decode_range_proof(&proof_bytes).unwrap();
    assert_eq!(decoded_proof, response.proof);

    // Tampered data, root, proof hash, or outboard must fail closed.
    let mut tampered_data = response.data.clone();
    tampered_data[32] ^= 0x55;
    assert_eq!(
        verify_range_proof(&response.proof, tree.root_hash(), &tampered_data),
        Err(BlobError::HashMismatch)
    );
    let mut wrong_root = tree.root_hash();
    wrong_root[0] ^= 0x01;
    assert_eq!(
        verify_range_proof(&response.proof, wrong_root, &response.data),
        Err(BlobError::HashMismatch)
    );
    let mut tampered_proof = response.proof.clone();
    tampered_proof.groups[0].chunk_hashes[14][0] ^= 0x10;
    assert_eq!(
        verify_range_proof(&tampered_proof, tree.root_hash(), &response.data),
        Err(BlobError::HashMismatch)
    );
    let mut tampered_outboard = outboard.clone();
    let last = tampered_outboard.len() - 1;
    tampered_outboard[last] ^= 0x80;
    assert_eq!(
        MerkleTree::from_outboard_bytes(&tampered_outboard),
        Err(BlobError::HashMismatch)
    );
    assert!(matches!(
        MerkleTree::from_outboard_bytes(&outboard[..outboard.len() - 1]),
        Err(BlobError::InvalidEncoding(_))
    ));
    // Length not aligned except at blob end fails closed.
    assert!(matches!(
        tree.range_proof(CHUNK_SIZE as u64, 100),
        Err(BlobError::RangeOutOfBounds)
    ));
    assert!(is_chunk_aligned(CHUNK_SIZE as u64));
    assert!(!is_chunk_aligned(1));
}

#[test]
fn bitfield_transitions_decode_padding_and_union() {
    let mut bitfield = ChunkBitfield::new(20).unwrap();
    assert_eq!(bitfield.present_count().unwrap(), 0);
    assert_eq!(bitfield.first_missing().unwrap(), Some(0));
    assert!(bitfield.set(0).unwrap());
    assert!(!bitfield.set(0).unwrap());
    bitfield.set(5).unwrap();
    bitfield.set_range(10, 3).unwrap();
    assert_eq!(bitfield.present_count().unwrap(), 5);
    assert!(bitfield.contains(12).unwrap());
    assert_eq!(bitfield.first_missing().unwrap(), Some(1));
    assert!(!bitfield.is_complete().unwrap());

    let bytes = bitfield.encode();
    let mut decoded = ChunkBitfield::decode(&bytes).unwrap();
    assert_eq!(decoded, bitfield);
    assert!(decoded.clear(5).unwrap());
    let mut other = ChunkBitfield::new(20).unwrap();
    other.set(1).unwrap();
    decoded.union_with(&other).unwrap();
    assert!(decoded.contains(1).unwrap());
    decoded.set_range(0, 20).unwrap();
    assert!(decoded.is_complete().unwrap());
    assert_eq!(decoded.first_missing().unwrap(), None);

    assert!(matches!(
        ChunkBitfield::new(21).unwrap().set(21),
        Err(BlobError::BitfieldOutOfRange)
    ));
    let mut padded = bytes.clone();
    let last = padded.len() - 1;
    padded[last] |= 0x80;
    assert!(matches!(
        ChunkBitfield::decode(&padded),
        Err(BlobError::InvalidEncoding(_))
    ));
    assert!(matches!(
        ChunkBitfield::decode(&bytes[..bytes.len() - 1]),
        Err(BlobError::InvalidEncoding(_))
    ));
}

#[test]
fn bitfield_set_range_handles_unaligned_boundaries_without_padding_bits() {
    let mut bitfield = ChunkBitfield::new(23).unwrap();
    bitfield.set_range(3, 14).unwrap();
    assert_eq!(bitfield.present_count().unwrap(), 14);
    for index in 0..23_u32 {
        let expected = (3..17).contains(&index);
        assert_eq!(bitfield.contains(index).unwrap(), expected);
    }
    assert_eq!(bitfield.first_missing().unwrap(), Some(0));
    bitfield.set_range(0, 3).unwrap();
    assert_eq!(bitfield.first_missing().unwrap(), Some(17));
    bitfield.set_range(17, 6).unwrap();
    assert!(bitfield.is_complete().unwrap());
    assert_eq!(bitfield.first_missing().unwrap(), None);
    let encoded = bitfield.encode();
    assert_eq!(ChunkBitfield::decode(&encoded).unwrap(), bitfield);
    assert!(bitfield.set_range(24, 0).is_err());
    assert!(bitfield.set_range(23, 0).is_ok());
}

struct MockPeer {
    root: [u8; 48],
    chunks: Vec<Vec<u8>>,
    corrupt: Option<u32>,
}

impl ChunkPeer for MockPeer {
    fn fetch_chunk(&mut self, root_hash: &[u8; 48], index: u32) -> Result<Vec<u8>, BlobError> {
        if root_hash != &self.root {
            return Err(BlobError::BlobNotFound);
        }
        let mut chunk = self
            .chunks
            .get(usize::try_from(index).unwrap())
            .cloned()
            .ok_or(BlobError::BitfieldOutOfRange)?;
        if self.corrupt == Some(index) {
            chunk[0] ^= 0xff;
        }
        Ok(chunk)
    }
}

#[test]
fn resumable_download_at_16k_and_multi_peer_failover() {
    let len = 4 * CHUNK_SIZE + 500;
    let data = pattern(len);
    let tree = MerkleTree::from_data(&data).unwrap();
    let outboard = tree.outboard_bytes();
    let chunks: Vec<Vec<u8>> = data.chunks(CHUNK_SIZE).map(<[u8]>::to_vec).collect();
    assert_eq!(chunks.len(), 5);

    let bad = MockPeer {
        root: tree.root_hash(),
        chunks: chunks.clone(),
        corrupt: Some(0),
    };
    let good = MockPeer {
        root: tree.root_hash(),
        chunks: chunks.clone(),
        corrupt: None,
    };
    let mut writer = MemoryChunkWriter::with_capacity(len);
    let report = download_from_peers(&mut [bad, good], &outboard, None, 2, &mut writer).unwrap();
    assert_eq!(report.chunks_downloaded, 5);
    assert_eq!(report.bytes_written, u64::try_from(len).unwrap());
    assert_eq!(report.peer_failures, 1);
    assert_eq!(writer.indices(), &[0, 1, 2, 3, 4]);
    assert_eq!(writer.as_bytes(), data.as_slice());

    // Resume exactly after chunk 0 using saved bitfield bytes.
    let mut download = ResumableDownload::new(&outboard, None, 3).unwrap();
    let mut first_writer = MemoryChunkWriter::with_capacity(CHUNK_SIZE);
    assert!(
        download
            .accept_chunk(0, &chunks[0], &mut first_writer)
            .unwrap()
    );
    assert_eq!(first_writer.indices(), &[0]);
    assert_eq!(first_writer.as_bytes(), chunks[0].as_slice());
    let saved = download.bitfield_bytes();

    let mut resumed = ResumableDownload::new(&outboard, Some(&saved), 3).unwrap();
    assert!(resumed.bitfield().contains(0).unwrap());
    assert_eq!(resumed.first_missing().unwrap(), Some(1));
    let mut second_writer = MemoryChunkWriter::with_capacity(len - CHUNK_SIZE);
    // Out-of-order within window 3: chunk 3, then 2, then 1, then 4.
    assert!(
        resumed
            .accept_chunk(3, &chunks[3], &mut second_writer)
            .unwrap()
    );
    assert!(
        resumed
            .accept_chunk(2, &chunks[2], &mut second_writer)
            .unwrap()
    );
    let empty_indices: &[u32] = &[];
    assert_eq!(second_writer.indices(), empty_indices);
    assert!(
        resumed
            .accept_chunk(1, &chunks[1], &mut second_writer)
            .unwrap()
    );
    assert_eq!(second_writer.indices(), &[1, 2, 3]);
    assert!(
        resumed
            .accept_chunk(4, &chunks[4], &mut second_writer)
            .unwrap()
    );
    assert_eq!(second_writer.indices(), &[1, 2, 3, 4]);
    assert!(resumed.is_complete().unwrap());
    let mut assembled = first_writer.into_bytes();
    assembled.extend_from_slice(second_writer.as_bytes());
    assert_eq!(assembled, data);

    // Corrupt chunk and out-of-window chunks fail closed.
    let mut strict = ResumableDownload::new(&outboard, None, 1).unwrap();
    let mut sink = MemoryChunkWriter::default();
    assert!(matches!(
        strict.accept_chunk(2, &chunks[2], &mut sink),
        Err(BlobError::DownloadWindowFull)
    ));
    let mut corrupted = chunks[0].clone();
    corrupted[0] ^= 0x01;
    assert!(matches!(
        strict.accept_chunk(0, &corrupted, &mut sink),
        Err(BlobError::HashMismatch)
    ));
    assert!(!strict.bitfield().contains(0).unwrap());
}

fn file_set(root: &PathBuf) -> Vec<PathBuf> {
    std::fs::read_dir(root)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect()
}

fn assert_no_orphans(root: &PathBuf) {
    let files = file_set(root);
    let names: Vec<String> = files
        .iter()
        .filter_map(|path| path.file_name().and_then(|n| n.to_str()).map(String::from))
        .collect();
    for path in &files {
        let name = path.file_name().unwrap().to_str().unwrap();
        if let Some(base) = name.strip_suffix(OUTBOARD_EXT) {
            assert!(names.contains(&format!("{base}{DATA_EXT}")));
        } else if let Some(base) = name.strip_suffix(BITFIELD_EXT) {
            assert!(names.contains(&format!("{base}{DATA_EXT}")));
        } else if let Some(base) = name.strip_suffix(DATA_EXT) {
            assert!(names.contains(&format!("{base}{OUTBOARD_EXT}")));
            assert!(names.contains(&format!("{base}{BITFIELD_EXT}")));
        }
    }
}

#[test]
fn storage_quota_lru_pinning_gc_and_accounting() {
    let root = temp_root("store");
    drop(std::fs::remove_dir_all(&root));
    let data_a = pattern(1_000);
    let data_b: Vec<u8> = pattern(1_000).into_iter().map(|byte| byte ^ 0x55).collect();
    let data_c: Vec<u8> = pattern(1_000).into_iter().map(|byte| byte ^ 0xaa).collect();
    let size_a = stored_size(&data_a);
    let size_b = stored_size(&data_b);
    let size_c = stored_size(&data_c);
    assert!(size_c <= size_b + 1);

    // Global quota triggers eviction of unpinned blob while pinned blob stays.
    let mut store = BlobStore::open(
        &root,
        QuotaConfig::new(size_a + size_c + 1, BTreeMap::default()),
    )
    .unwrap();
    let stored_a = store.put(&data_a, "chat").unwrap();
    let stored_b = store.put(&data_b, "chat").unwrap();
    assert_eq!(stored_a.accounting.total_bytes, size_a);
    assert_eq!(stored_b.accounting.total_bytes, size_b);
    assert_ne!(stored_a.root_hash, stored_b.root_hash);
    store.pin(&stored_a.root_hash, "workload-a").unwrap();
    assert!(store.describe(&stored_a.root_hash).unwrap().pinned);
    // Dedup second put of same content does not duplicate files/workload.
    let dedup = store.put(&data_a, "other").unwrap();
    assert_eq!(dedup.root_hash, stored_a.root_hash);
    assert_eq!(store.len(), 2);

    let stored_c = store.put(&data_c, "other").unwrap();
    assert!(store.contains(&stored_a.root_hash));
    assert!(store.contains(&stored_c.root_hash));
    assert!(!store.contains(&stored_b.root_hash));
    assert_no_orphans(&root);
    let total = store.total_accounting().unwrap();
    assert!(total.total_bytes <= size_a + size_c + 1);
    assert!(store.read(&stored_a.root_hash).unwrap() == data_a);
    assert_eq!(
        store
            .read_range(&stored_a.root_hash, 0, 1_000)
            .unwrap()
            .len(),
        1_000
    );
    let proof = store.range_proof(&stored_a.root_hash, 0, 1_000).unwrap();
    assert_eq!(proof.root, stored_a.root_hash);
    let explain = store.explain().unwrap();
    assert_eq!(explain.len(), 2);
    store.unpin(&stored_a.root_hash, "workload-a").unwrap();

    // Tampering `.data` fails closed.
    let paths = store.paths(&stored_a.root_hash);
    let mut tampered = data_a.clone();
    tampered[0] ^= 0x01;
    std::fs::write(&paths.data, &tampered).unwrap();
    assert_eq!(
        store.read(&stored_a.root_hash),
        Err(BlobError::HashMismatch)
    );
    std::fs::write(&paths.data, &data_a).unwrap();
    assert_eq!(store.read(&stored_a.root_hash).unwrap(), data_a);

    // GC removes orphan sidecars and incomplete triples, never leaving `.outboard`/`.bitfield`.
    let fake_hash = [0x77_u8; 48];
    let fake_paths = store.paths(&fake_hash);
    std::fs::write(&fake_paths.outboard, b"orphan-outboard").unwrap();
    std::fs::write(&fake_paths.bitfield, b"orphan-bitfield").unwrap();
    let incomplete_paths = store.paths(&stored_c.root_hash);
    std::fs::remove_file(&incomplete_paths.data).unwrap();
    let report = store.gc().unwrap();
    assert!(report.removed.contains(&stored_c.root_hash));
    assert!(!store.contains(&stored_c.root_hash));
    assert!(!fake_paths.outboard.exists() && !fake_paths.bitfield.exists());
    assert!(!incomplete_paths.outboard.exists() && !incomplete_paths.bitfield.exists());
    assert_no_orphans(&root);

    // Per-workload quota evicts within workload and rejects pinned overflow.
    let root_quota = temp_root("quota");
    drop(std::fs::remove_dir_all(&root_quota));
    let mut per_workload = BTreeMap::new();
    per_workload.insert(String::from("w"), size_a + 10);
    let mut quota_store = BlobStore::open(
        &root_quota,
        QuotaConfig::new(size_a + size_b + size_c + 100, per_workload),
    )
    .unwrap();
    let a = quota_store.put(&data_a, "w").unwrap();
    let b = quota_store.put(&data_b, "w").unwrap();
    assert!(!quota_store.contains(&a.root_hash));
    assert!(quota_store.contains(&b.root_hash));
    quota_store.pin(&b.root_hash, "owner").unwrap();
    assert_eq!(quota_store.put(&data_c, "w"), Err(BlobError::QuotaExceeded));
    assert_no_orphans(&root_quota);

    // Reopen indexes valid triples from disk.
    let reopened =
        BlobStore::open(&root, QuotaConfig::new(size_a + 100, BTreeMap::default())).unwrap();
    assert_eq!(reopened.len(), 1);
    assert_no_orphans(&root);

    // Pins and workload attribution survive process restart.
    let persist_root = temp_root("reopen-pins");
    drop(std::fs::remove_dir_all(&persist_root));
    let mut persist_store = BlobStore::open(
        &persist_root,
        QuotaConfig::new(size_a + size_b + 100, BTreeMap::default()),
    )
    .unwrap();
    let persisted = persist_store.put(&data_a, "chat").unwrap();
    persist_store.pin(&persisted.root_hash, "owner-a").unwrap();
    drop(persist_store);
    let mut reopened_pins = BlobStore::open(
        &persist_root,
        QuotaConfig::new(size_a + size_b + 100, BTreeMap::default()),
    )
    .unwrap();
    let described = reopened_pins.describe(&persisted.root_hash).unwrap();
    assert_eq!(described.workload, "chat");
    assert!(described.pinned);
    let explain = reopened_pins.explain().unwrap();
    assert_eq!(explain[0].pin_owners, vec![String::from("owner-a")]);
    assert_eq!(reopened_pins.workload_usage("chat"), size_a);
    drop(std::fs::remove_dir_all(&persist_root));

    drop(std::fs::remove_dir_all(&root));
    drop(std::fs::remove_dir_all(&root_quota));
}

#[test]
fn compression_manifest_zstd_brotli_dictionary_limits_and_tamper() {
    let signer = key(11);
    let verifier = signer.public_key().clone();
    let data: Vec<u8> = (0..5_000_u32)
        .map(|value| u8::try_from((value % 23).wrapping_add(u32::from(b'a'))).unwrap())
        .collect();

    let mut zstd_config = CompressionConfig::default();
    zstd_config.frame_size = 1_024;
    let compressed = CompressedBlob::compress(&data, &zstd_config, &signer).unwrap();
    let manifest = &compressed.signed_manifest.manifest;
    assert_eq!(manifest.codec, CompressionCodec::ZstdSeekable);
    assert_eq!(manifest.frames.len(), 5);
    assert_eq!(manifest.decompressed_size, 5_000);
    assert_eq!(
        manifest.plaintext_root,
        MerkleTree::from_data(&data).unwrap().root_hash()
    );
    assert_eq!(
        compressed.decompress(&verifier, None, 64 * 1024).unwrap(),
        data
    );
    let frame2 = compressed
        .read_seekable_frame(&verifier, 2, None, 64 * 1024)
        .unwrap();
    assert_eq!(frame2, data[2_048..3_072]);

    let manifest_bytes = compressed.signed_manifest.encode().unwrap();
    let decoded_manifest = SignedCompressionManifest::decode(&manifest_bytes).unwrap();
    assert_eq!(decoded_manifest, compressed.signed_manifest);
    decoded_manifest.verify(&verifier).unwrap();

    // Signature and decoder limit tampering fail closed.
    let mut bad_sig = compressed.clone();
    bad_sig.signed_manifest.signature[0] ^= 0x01;
    assert_eq!(
        bad_sig.decompress(&verifier, None, 64 * 1024),
        Err(BlobError::ManifestSignatureInvalid)
    );
    assert_eq!(
        compressed.decompress(&verifier, None, 4_000),
        Err(BlobError::DecompressLimitExceeded)
    );
    let mut bad_bytes = compressed.clone();
    bad_bytes.bytes[10] ^= 0xff;
    assert!(bad_bytes.decompress(&verifier, None, 64 * 1024).is_err());
    let extra_field = String::from_utf8(manifest_bytes).unwrap();
    let extra = extra_field.replacen('{', "{\"unknown\":1,", 1);
    assert!(SignedCompressionManifest::decode(extra.as_bytes()).is_err());

    // Dictionary hook (zstd): missing/wrong dictionary fails closed.
    let dictionary = b"quantlinks text dictionary".to_vec();
    let dict_config = CompressionConfig {
        dictionary: Some(dictionary.clone()),
        frame_size: 1_024,
        ..CompressionConfig::default()
    };
    let dict_blob = CompressedBlob::compress(&data, &dict_config, &signer).unwrap();
    assert!(dict_blob.signed_manifest.manifest.dictionary_hash.is_some());
    assert_eq!(
        dict_blob.decompress(&verifier, None, 64 * 1024),
        Err(BlobError::Compression("missing zstd dictionary"))
    );
    assert_eq!(
        dict_blob.decompress(&verifier, Some(b"wrong"), 64 * 1024),
        Err(BlobError::HashMismatch)
    );
    assert_eq!(
        dict_blob
            .decompress(&verifier, Some(&dictionary), 64 * 1024)
            .unwrap(),
        data
    );

    // Brotli text bundle and unsupported dictionary combination.
    let text = b"text bundle text bundle text bundle".repeat(100);
    let brotli_config = CompressionConfig {
        codec: CompressionCodec::BrotliText,
        frame_size: 1_024,
        ..CompressionConfig::default()
    };
    let brotli_blob = CompressedBlob::compress(&text, &brotli_config, &signer).unwrap();
    assert_eq!(
        brotli_blob.decompress(&verifier, None, 64 * 1024).unwrap(),
        text
    );
    let brotli_dict = CompressionConfig {
        codec: CompressionCodec::BrotliText,
        dictionary: Some(b"dictionary".to_vec()),
        ..CompressionConfig::default()
    };
    assert!(matches!(
        CompressedBlob::compress(&text, &brotli_dict, &signer),
        Err(BlobError::UnsupportedCodec(_))
    ));

    // Uncompressed identity codec.
    let raw_config = CompressionConfig {
        codec: CompressionCodec::Uncompressed,
        ..CompressionConfig::default()
    };
    let raw_blob = CompressedBlob::compress(b"plain", &raw_config, &signer).unwrap();
    assert_eq!(
        raw_blob.decompress(&verifier, None, 1_024).unwrap(),
        b"plain"
    );

    // Public unchecked payload decoder enforces limits and root checks.
    assert_eq!(
        decompress_payload(manifest, &compressed.bytes, None, 100),
        Err(BlobError::DecompressLimitExceeded)
    );
    let wrong_root_manifest = net_blobs::CompressionManifest {
        plaintext_root: [0xaa_u8; 48],
        ..manifest.clone()
    };
    assert_eq!(
        decompress_payload(&wrong_root_manifest, &compressed.bytes, None, 64 * 1024),
        Err(BlobError::HashMismatch)
    );

    // Compression config validation rejects zero frame sizes/limits.
    let bad_config = CompressionConfig {
        frame_size: 0,
        ..CompressionConfig::default()
    };
    assert!(matches!(
        CompressedBlob::compress(b"x", &bad_config, &signer),
        Err(BlobError::InvalidConfig(_))
    ));
}

#[test]
fn blob_ticket_ucan_attenuation_and_e0_raptorq_compat() {
    let owner_key = key(21);
    let delegate_key = key(22);
    let workload_key = key(23);
    let owner_did = net_auth::DidKey::from_verifying_key(owner_key.public_key().clone());
    let delegate_did = net_auth::DidKey::from_verifying_key(delegate_key.public_key().clone());
    let workload_did = net_auth::DidKey::from_verifying_key(workload_key.public_key().clone());
    let root_hash = MerkleTree::from_data(b"authorized blob")
        .unwrap()
        .root_hash();
    let lease = Lease::new(Some(100), 1_000).unwrap();
    let root_token = Delegation::issue(
        &owner_key,
        delegate_did.clone(),
        owner_did.clone(),
        vec![Capability::BlobRead {
            root_hash,
            offset: 0,
            length: Some(200),
        }],
        lease,
        None,
    )
    .unwrap();
    let narrowed_lease = Lease::new(Some(200), 900).unwrap();
    let child = root_token
        .attenuate(
            &delegate_key,
            workload_did,
            vec![Capability::BlobRead {
                root_hash,
                offset: 50,
                length: Some(100),
            }],
            narrowed_lease,
        )
        .unwrap();
    let time = TimeConfidence::new(500, 10).unwrap();
    let session_binding = [7_u8; 48];
    let ticket = BlobTicket::mint(
        &child,
        &workload_key,
        Capability::BlobRead {
            root_hash,
            offset: 50,
            length: Some(100),
        },
        session_binding,
        narrowed_lease,
    )
    .unwrap();
    assert_eq!(ticket.root_hash().unwrap(), root_hash);
    assert_eq!(ticket.range().unwrap(), (50, Some(100)));
    ticket
        .verify(&child, &root_hash, 50, 100, &session_binding, &time)
        .unwrap();
    assert_eq!(
        ticket.verify(&child, &root_hash, 50, 101, &session_binding, &time),
        Err(BlobError::TicketRangeDenied)
    );
    let mut wrong_root = root_hash;
    wrong_root[0] ^= 0x2a;
    assert!(matches!(
        ticket.verify(&child, &wrong_root, 50, 50, &session_binding, &time),
        Err(BlobError::TicketUnauthorized(_))
    ));
    assert!(matches!(
        ticket.verify(&child, &root_hash, 50, 50, &[8_u8; 48], &time),
        Err(BlobError::TicketUnauthorized(_))
    ));
    let expired = TimeConfidence::new(1_200, 10).unwrap();
    assert!(matches!(
        ticket.verify(&child, &root_hash, 50, 50, &session_binding, &expired),
        Err(BlobError::TicketUnauthorized(_))
    ));
    let attacker_key = key(99);
    let attacker_did = net_auth::DidKey::from_verifying_key(attacker_key.public_key().clone());
    let attacker_leaf = Delegation::issue(
        &attacker_key,
        attacker_did,
        net_auth::DidKey::from_verifying_key(attacker_key.public_key().clone()),
        vec![Capability::BlobRead {
            root_hash,
            offset: 0,
            length: Some(200),
        }],
        lease,
        None,
    )
    .unwrap();
    let forged = BlobTicket::mint(
        &attacker_leaf,
        &attacker_key,
        Capability::BlobRead {
            root_hash,
            offset: 50,
            length: Some(100),
        },
        session_binding,
        narrowed_lease,
    )
    .unwrap();
    assert!(matches!(
        forged.verify(&child, &root_hash, 50, 50, &session_binding, &time),
        Err(BlobError::TicketUnauthorized(_))
    ));
    let encoded = ticket.encode().unwrap();
    let decoded = BlobTicket::decode(&encoded).unwrap();
    assert_eq!(decoded, ticket);
    assert_eq!(decoded.token_id(), ticket.token_id());
    assert!(BlobTicket::decode(&encoded[..encoded.len() - 1]).is_err());
    // Non-BlobRead capability denied.
    let wrong_cap_token = Delegation::issue(
        &owner_key,
        delegate_did,
        owner_did,
        vec![Capability::MsgSend {
            room: "lobby".into(),
        }],
        lease,
        None,
    )
    .unwrap();
    assert!(matches!(
        BlobTicket::mint(
            &wrong_cap_token,
            &delegate_key,
            Capability::MsgSend {
                room: "lobby".into()
            },
            session_binding,
            lease,
        ),
        Err(BlobError::TicketUnauthorized(_))
    ));

    // E0 RaptorQ compatibility carries the same Merkle root hash.
    let payload = pattern(3_000);
    let tree = MerkleTree::from_data(&payload).unwrap();
    let e0 = E0RaptorQObject::from_blob(&payload, 512).unwrap();
    assert_eq!(e0.root_hash(), tree.root_hash());
    assert_eq!(e0.symbol_size(), 512);
    assert_eq!(e0.source_symbol_count(), 6);
    assert_eq!(e0.total_len(), 3_000);
    e0.verify_root_hash().unwrap();
    let carried =
        E0RaptorQObject::from_carried_payload(tree.root_hash(), payload.clone(), 256).unwrap();
    assert_eq!(carried.root_hash(), tree.root_hash());
    assert_eq!(carried.payload(), payload.as_slice());
    assert_eq!(
        E0RaptorQObject::from_carried_payload([0_u8; 48], payload.clone(), 256),
        Err(BlobError::HashMismatch)
    );
    assert!(matches!(
        E0RaptorQObject::from_blob(&payload, 0),
        Err(BlobError::InvalidConfig(_))
    ));
}

#[test]
fn resumable_download_skips_saved_present_chunks_in_noncontiguous_bitfield() {
    let data = pattern(4 * CHUNK_SIZE + 123);
    let tree = MerkleTree::from_data(&data).unwrap();
    let outboard = tree.outboard_bytes();
    let chunks: Vec<Vec<u8>> = data.chunks(CHUNK_SIZE).map(<[u8]>::to_vec).collect();
    let mut saved = ChunkBitfield::new(tree.chunk_count()).unwrap();
    saved.set(0).unwrap();
    saved.set(2).unwrap();
    let saved_bytes = saved.encode();
    let mut download = ResumableDownload::new(&outboard, Some(&saved_bytes), 4).unwrap();
    assert_eq!(download.first_missing().unwrap(), Some(1));
    let mut writer = MemoryChunkWriter::with_capacity(data.len());
    assert!(download.accept_chunk(1, &chunks[1], &mut writer).unwrap());
    assert_eq!(writer.indices(), &[1]);
    assert_eq!(download.first_missing().unwrap(), Some(3));
    assert!(download.accept_chunk(4, &chunks[4], &mut writer).unwrap());
    assert!(download.accept_chunk(3, &chunks[3], &mut writer).unwrap());
    assert_eq!(writer.indices(), &[1, 3, 4]);
    assert!(download.is_complete().unwrap());
    assert_eq!(download.first_missing().unwrap(), None);
}

#[test]
fn blob_store_open_defers_outboard_verification_and_fails_closed_on_tamper() {
    let root = temp_root("lazy-open");
    drop(std::fs::remove_dir_all(&root));
    let data = pattern(2 * CHUNK_SIZE + 17);
    let mut store = BlobStore::open(&root, QuotaConfig::new(1024 * 1024, BTreeMap::new())).unwrap();
    let stored = store.put(&data, "lazy").unwrap();
    drop(store);
    let paths = BlobStore::open(&root, QuotaConfig::new(1024 * 1024, BTreeMap::new()))
        .unwrap()
        .paths(&stored.root_hash);
    let original = std::fs::read(&paths.outboard).unwrap();
    let mut tampered = original.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    std::fs::write(&paths.outboard, &tampered).unwrap();
    let mut reopened =
        BlobStore::open(&root, QuotaConfig::new(1024 * 1024, BTreeMap::new())).unwrap();
    assert_eq!(reopened.len(), 1);
    assert_eq!(
        reopened.read(&stored.root_hash),
        Err(BlobError::HashMismatch)
    );
    assert_eq!(
        reopened.read_range(&stored.root_hash, 0, u64::try_from(CHUNK_SIZE).unwrap()),
        Err(BlobError::HashMismatch)
    );
    std::fs::write(&paths.outboard, &original).unwrap();
    assert_eq!(reopened.read(&stored.root_hash).unwrap(), data);
    drop(reopened);
    drop(std::fs::remove_dir_all(&root));
}
