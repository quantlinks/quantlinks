// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! On-disk blob store with `.data`/`.outboard`/`.bitfield` lifecycle, quotas,
//! pinning, LRU eviction, GC, and accounting/explain types.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::shadow_unrelated,
    reason = "storage accounting and path bookkeeping are bounded by checked quotas and validated hex names"
)]

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::bitfield::ChunkBitfield;
use crate::error::BlobError;
use crate::merkle::{
    Hash, MerkleTree, OUTBOARD_HEADER_LEN, RangeProof, outboard_encoded_len, parse_outboard_header,
};

/// File suffix for plaintext blob data.
pub const DATA_EXT: &str = ".data";
/// File suffix for Merkle outboard.
pub const OUTBOARD_EXT: &str = ".outboard";
/// File suffix for chunk bitfield.
pub const BITFIELD_EXT: &str = ".bitfield";
/// Sidecar metadata filename storing workload attribution and pins.
const METADATA_FILE: &str = "blob-metadata.json";
/// Current sidecar metadata schema version.
const METADATA_VERSION: u8 = 1;
/// Default attribution assigned to legacy or crash-recovered blobs.
const LEGACY_WORKLOAD: &str = "unattributed";

/// Persisted per-blob metadata entry.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedEntry {
    /// Owning workload.
    workload: String,
    /// Pin owners.
    pins: Vec<String>,
    /// Last access tick.
    last_access_tick: u64,
}

/// Persisted metadata sidecar.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedMetadata {
    /// Schema version.
    version: u8,
    /// Entries keyed by lowercase hash hex.
    entries: BTreeMap<String, PersistedEntry>,
}

/// Paths for a stored blob's three files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobPaths {
    /// Plaintext data file.
    pub data: PathBuf,
    /// Merkle outboard file.
    pub outboard: PathBuf,
    /// Chunk presence bitfield file.
    pub bitfield: PathBuf,
}

/// On-disk byte accounting for one blob or the whole store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlobAccounting {
    /// `.data` file bytes.
    pub data_bytes: u64,
    /// `.outboard` file bytes.
    pub outboard_bytes: u64,
    /// `.bitfield` file bytes.
    pub bitfield_bytes: u64,
    /// Sum of all three files.
    pub total_bytes: u64,
}

/// Global and per-workload storage quotas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuotaConfig {
    /// Global store quota in bytes.
    pub global_bytes: u64,
    /// Optional per-workload quotas in bytes.
    pub per_workload_bytes: BTreeMap<String, u64>,
}

impl QuotaConfig {
    /// Creates a quota configuration.
    #[must_use]
    pub const fn new(global_bytes: u64, per_workload_bytes: BTreeMap<String, u64>) -> Self {
        Self {
            global_bytes,
            per_workload_bytes,
        }
    }
}

/// Metadata returned for a stored blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredBlob {
    /// Root hash.
    pub root_hash: Hash,
    /// Plaintext length.
    pub total_len: u64,
    /// Owning workload.
    pub workload: String,
    /// Current on-disk accounting.
    pub accounting: BlobAccounting,
    /// Whether the blob has at least one pin.
    pub pinned: bool,
    /// Last access tick used for LRU.
    pub last_access_tick: u64,
}

/// Storage explain-data row for one blob.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageExplainEntry {
    /// Root hash.
    pub root_hash: Hash,
    /// Plaintext length.
    pub total_len: u64,
    /// Owning workload.
    pub workload: String,
    /// On-disk accounting.
    pub accounting: BlobAccounting,
    /// Pin owners.
    pub pin_owners: Vec<String>,
    /// Last access tick used for LRU eviction.
    pub last_access_tick: u64,
}

/// Result of garbage collection or LRU eviction.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct GcReport {
    /// Root hashes removed.
    pub removed: Vec<Hash>,
    /// Bytes reclaimed across all three files.
    pub reclaimed_bytes: u64,
}

/// Entry tracked in memory for on-disk blobs.
#[derive(Debug, Clone, PartialEq, Eq)]
struct StoreEntry {
    /// Plaintext total length.
    total_len: u64,
    /// Owning workload.
    workload: String,
    /// Pin owner strings.
    pins: BTreeSet<String>,
    /// Last access tick for LRU.
    last_access_tick: u64,
    /// On-disk accounting captured when indexed or stored.
    accounting: BlobAccounting,
}

/// Filesystem identity used to detect outboard changes before cache reuse.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FileStamp {
    /// File length in bytes.
    len: u64,
    /// Last modification timestamp when available.
    modified: Option<SystemTime>,
}

/// Cached parsed Merkle tree together with the outboard file stamp it came from.
#[derive(Debug, Clone)]
struct CachedTree {
    /// Parsed and root-checked Merkle tree.
    tree: MerkleTree,
    /// Outboard file metadata observed when the tree was loaded.
    stamp: FileStamp,
}

/// On-disk blob store rooted at a directory.
#[derive(Debug)]
pub struct BlobStore {
    /// Root directory.
    root: PathBuf,
    /// Quotas.
    quotas: QuotaConfig,
    /// In-memory index keyed by root hash.
    entries: BTreeMap<Hash, StoreEntry>,
    /// Monotonic logical access tick for deterministic LRU.
    tick: u64,
    /// Cached parsed Merkle trees keyed by root hash.
    trees: BTreeMap<Hash, CachedTree>,
    /// Aggregate in-memory accounting across indexed blobs.
    total: BlobAccounting,
    /// Per-workload aggregate byte usage.
    workload_bytes: BTreeMap<String, u64>,
    /// Whether metadata changes still need a best-effort flush on drop.
    metadata_dirty: bool,
}

impl BlobStore {
    /// Opens or creates a blob store and indexes valid existing triples.
    ///
    /// # Errors
    ///
    /// Returns backend errors if the directory cannot be created/scanned.
    pub fn open(root: &Path, quotas: QuotaConfig) -> Result<Self, BlobError> {
        if quotas.global_bytes == 0 {
            return Err(BlobError::InvalidConfig("global quota must be non-zero"));
        }
        fs::create_dir_all(root).map_err(|_| BlobError::Backend("cannot create blob root"))?;
        let mut store = Self {
            root: root.to_path_buf(),
            quotas,
            entries: BTreeMap::new(),
            tick: 0,
            trees: BTreeMap::new(),
            total: BlobAccounting::default(),
            workload_bytes: BTreeMap::new(),
            metadata_dirty: false,
        };
        let metadata = load_persisted_metadata(root)?;
        let mut discovered: BTreeSet<Hash> = BTreeSet::new();
        let read_dir =
            fs::read_dir(root).map_err(|_| BlobError::Backend("cannot scan blob root"))?;
        for entry in read_dir.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if let Some((root_hash, kind)) = parse_blob_filename(name)
                && kind == FileKind::Data
            {
                let paths = store.paths(&root_hash);
                if paths_complete(&paths) {
                    discovered.insert(root_hash);
                }
            }
        }
        let mut metadata_synthesized = false;
        for root_hash in discovered {
            let paths = store.paths(&root_hash);
            let Some(data_len) = fs::metadata(&paths.data).ok().map(|meta| meta.len()) else {
                continue;
            };
            // Validate the fixed outboard header and declared root/length now;
            // chunk hashes and the full Merkle root are verified lazily on access.
            let Some(outboard_len) = validate_outboard_file(&paths, &root_hash, data_len) else {
                continue;
            };
            let Ok(bitfield_bytes) = fs::read(&paths.bitfield) else {
                continue;
            };
            if ChunkBitfield::decode(&bitfield_bytes).is_err() {
                continue;
            }
            // Legacy stores and crash-interrupted puts may have a complete
            // triple without a sidecar entry. Recover with default
            // attribution and rewrite the sidecar below.
            let metadata_entry = metadata.entries.get(&hex_encode(&root_hash));
            let (workload, pins, last_access_tick) = metadata_entry.map_or_else(
                || {
                    metadata_synthesized = true;
                    (String::from(LEGACY_WORKLOAD), BTreeSet::new(), 0)
                },
                |saved| {
                    (
                        saved.workload.clone(),
                        saved.pins.iter().cloned().collect(),
                        saved.last_access_tick,
                    )
                },
            );
            let bitfield_len = u64::try_from(bitfield_bytes.len()).unwrap_or(0);
            let accounting = BlobAccounting {
                data_bytes: data_len,
                outboard_bytes: outboard_len,
                bitfield_bytes: bitfield_len,
                total_bytes: data_len
                    .saturating_add(outboard_len)
                    .saturating_add(bitfield_len),
            };
            store.tick = store.tick.max(last_access_tick).saturating_add(1);
            store.account_add(&workload, accounting);
            let _previous = store.entries.insert(
                root_hash,
                StoreEntry {
                    total_len: data_len,
                    workload,
                    pins,
                    last_access_tick,
                    accounting,
                },
            );
        }
        if metadata_synthesized {
            store.persist_metadata()?;
        }
        Ok(store)
    }

    /// Persists the metadata sidecar atomically.
    fn persist_metadata(&mut self) -> Result<(), BlobError> {
        let mut entries = BTreeMap::new();
        for (hash, entry) in &self.entries {
            let _previous = entries.insert(
                hex_encode(hash),
                PersistedEntry {
                    workload: entry.workload.clone(),
                    pins: entry.pins.iter().cloned().collect(),
                    last_access_tick: entry.last_access_tick,
                },
            );
        }
        let metadata = PersistedMetadata {
            version: METADATA_VERSION,
            entries,
        };
        let bytes = serde_json::to_vec(&metadata)
            .map_err(|_| BlobError::Backend("cannot encode blob metadata"))?;
        let tmp = self.root.join("blob-metadata.json.tmp");
        fs::write(&tmp, bytes).map_err(|_| BlobError::Backend("cannot write blob metadata"))?;
        fs::rename(&tmp, self.root.join(METADATA_FILE))
            .map_err(|_| BlobError::Backend("cannot commit blob metadata"))?;
        self.metadata_dirty = false;
        Ok(())
    }

    /// Adds per-blob accounting to aggregate in-memory totals.
    fn account_add(&mut self, workload: &str, accounting: BlobAccounting) {
        self.total.data_bytes = self.total.data_bytes.saturating_add(accounting.data_bytes);
        self.total.outboard_bytes = self
            .total
            .outboard_bytes
            .saturating_add(accounting.outboard_bytes);
        self.total.bitfield_bytes = self
            .total
            .bitfield_bytes
            .saturating_add(accounting.bitfield_bytes);
        self.total.total_bytes = self
            .total
            .total_bytes
            .saturating_add(accounting.total_bytes);
        let usage = self
            .workload_bytes
            .entry(String::from(workload))
            .or_insert(0);
        *usage = usage.saturating_add(accounting.total_bytes);
    }

    /// Subtracts per-blob accounting from aggregate in-memory totals.
    fn account_remove(&mut self, workload: &str, accounting: BlobAccounting) {
        self.total.data_bytes = self.total.data_bytes.saturating_sub(accounting.data_bytes);
        self.total.outboard_bytes = self
            .total
            .outboard_bytes
            .saturating_sub(accounting.outboard_bytes);
        self.total.bitfield_bytes = self
            .total
            .bitfield_bytes
            .saturating_sub(accounting.bitfield_bytes);
        self.total.total_bytes = self
            .total
            .total_bytes
            .saturating_sub(accounting.total_bytes);
        let remove_workload = self.workload_bytes.get_mut(workload).is_some_and(|usage| {
            *usage = usage.saturating_sub(accounting.total_bytes);
            *usage == 0
        });
        if remove_workload {
            let _removed = self.workload_bytes.remove(workload);
        }
    }

    /// Returns a cached parsed tree, reloading and verifying it when needed.
    fn cached_tree(&mut self, root_hash: &Hash) -> Result<&MerkleTree, BlobError> {
        let paths = self.paths(root_hash);
        let stamp =
            file_stamp(&paths.outboard).ok_or(BlobError::Backend("outboard read failed"))?;
        let fresh = self
            .trees
            .get(root_hash)
            .is_some_and(|cached| cached.stamp == stamp);
        if !fresh {
            let bytes = fs::read(&paths.outboard)
                .map_err(|_| BlobError::Backend("outboard read failed"))?;
            let tree = MerkleTree::from_outboard_bytes(&bytes)?;
            if tree.root_hash() != *root_hash {
                return Err(BlobError::HashMismatch);
            }
            let _previous = self.trees.insert(*root_hash, CachedTree { tree, stamp });
        }
        self.trees
            .get(root_hash)
            .map(|cached| &cached.tree)
            .ok_or(BlobError::Backend("outboard cache unavailable"))
    }

    /// Reads and verifies a stored range using lazy cached tree hashes.
    fn read_verified_range(
        &mut self,
        root_hash: &Hash,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, BlobError> {
        let _paths = self.require_paths(root_hash)?;
        let paths = self.paths(root_hash);
        let tree = self.cached_tree(root_hash)?;
        let _bounds = tree.chunk_range(offset, length)?;
        let mut file =
            File::open(&paths.data).map_err(|_| BlobError::Backend("data read failed"))?;
        let data_len = file
            .metadata()
            .map_err(|_| BlobError::Backend("data read failed"))?
            .len();
        if data_len != tree.total_len() {
            return Err(BlobError::InvalidEncoding("data length mismatch"));
        }
        let range_len = usize::try_from(length).map_err(|_| BlobError::RangeOutOfBounds)?;
        let mut data = vec![0_u8; range_len];
        if range_len > 0 {
            let _position = file
                .seek(SeekFrom::Start(offset))
                .map_err(|_| BlobError::Backend("data read failed"))?;
            file.read_exact(&mut data)
                .map_err(|_| BlobError::Backend("data read failed"))?;
        }
        tree.verify_range_slice(offset, length, &data)?;
        Ok(data)
    }

    /// Removes one indexed blob and updates in-memory accounting without persisting.
    fn remove_entry(&mut self, root_hash: &Hash) -> Result<GcReport, BlobError> {
        let Some(entry) = self.entries.get(root_hash) else {
            return Err(BlobError::BlobNotFound);
        };
        let accounting = entry.accounting;
        let paths = self.paths(root_hash);
        remove_files(&paths)?;
        let Some(removed) = self.entries.remove(root_hash) else {
            return Err(BlobError::BlobNotFound);
        };
        self.account_remove(&removed.workload, removed.accounting);
        let _removed = self.trees.remove(root_hash);
        self.metadata_dirty = true;
        Ok(GcReport {
            removed: vec![*root_hash],
            reclaimed_bytes: accounting.total_bytes,
        })
    }

    /// Returns the root directory path.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Computes the three paths for a root hash.
    #[must_use]
    pub fn paths(&self, root_hash: &Hash) -> BlobPaths {
        let name = hex_encode(root_hash);
        BlobPaths {
            data: self.root.join(format!("{name}{DATA_EXT}")),
            outboard: self.root.join(format!("{name}{OUTBOARD_EXT}")),
            bitfield: self.root.join(format!("{name}{BITFIELD_EXT}")),
        }
    }

    /// Stores plaintext bytes under the deduplicated Merkle root hash.
    ///
    /// # Errors
    ///
    /// Returns quota, encoding, or backend errors.
    pub fn put(&mut self, data: &[u8], workload: &str) -> Result<StoredBlob, BlobError> {
        if workload.is_empty() {
            return Err(BlobError::InvalidConfig("workload must be non-empty"));
        }
        let tree = MerkleTree::from_data(data)?;
        let root_hash = tree.root_hash();
        if self.entries.contains_key(&root_hash) {
            self.touch(&root_hash);
            if self.root.join(METADATA_FILE).is_file() {
                self.metadata_dirty = true;
            } else {
                self.persist_metadata()?;
            }
            return self.describe(&root_hash);
        }
        let outboard = tree.outboard_bytes();
        let mut bitfield = ChunkBitfield::new(tree.chunk_count())?;
        bitfield.set_range(0, tree.chunk_count())?;
        let bitfield_bytes = bitfield.encode();
        let data_bytes = u64::try_from(data.len()).unwrap_or(0);
        let outboard_bytes = u64::try_from(outboard.len()).unwrap_or(0);
        let bitfield_bytes_len = u64::try_from(bitfield_bytes.len()).unwrap_or(0);
        let accounting = BlobAccounting {
            data_bytes,
            outboard_bytes,
            bitfield_bytes: bitfield_bytes_len,
            total_bytes: data_bytes
                .saturating_add(outboard_bytes)
                .saturating_add(bitfield_bytes_len),
        };
        let total = accounting.total_bytes;
        if total > self.quotas.global_bytes {
            return Err(BlobError::QuotaExceeded);
        }
        let evictions = self.make_room(workload, total)?;
        if !evictions.removed.is_empty() {
            self.persist_metadata()?;
        }
        let paths = self.paths(&root_hash);
        let write_result = write_triple(&paths, data, &outboard, &bitfield_bytes);
        if write_result.is_err() {
            let _ignored = remove_files(&paths);
            return Err(BlobError::Backend("failed to write blob triple"));
        }
        self.tick = self.tick.saturating_add(1);
        self.account_add(workload, accounting);
        let _previous = self.entries.insert(
            root_hash,
            StoreEntry {
                total_len: data_bytes,
                workload: String::from(workload),
                pins: BTreeSet::new(),
                last_access_tick: self.tick,
                accounting,
            },
        );
        if let Some(stamp) = file_stamp(&paths.outboard) {
            let _previous = self.trees.insert(root_hash, CachedTree { tree, stamp });
        }
        if let Err(error) = self.persist_metadata() {
            let _removed = self.entries.remove(&root_hash);
            self.account_remove(workload, accounting);
            let _removed = self.trees.remove(&root_hash);
            let _ignored = remove_files(&paths);
            return Err(error);
        }
        self.describe(&root_hash)
    }

    /// Reads and verifies a stored blob's full plaintext.
    ///
    /// # Errors
    ///
    /// Returns not-found, backend, or hash mismatch errors.
    pub fn read(&mut self, root_hash: &Hash) -> Result<Vec<u8>, BlobError> {
        let data = self.read_raw_data(root_hash)?;
        self.touch(root_hash);
        Ok(data)
    }

    /// Reads and verifies a chunk-aligned range via the stored outboard.
    ///
    /// # Errors
    ///
    /// Returns not-found, range, encoding, or hash mismatch errors.
    pub fn read_range(
        &mut self,
        root_hash: &Hash,
        offset: u64,
        length: u64,
    ) -> Result<Vec<u8>, BlobError> {
        let bytes = self.read_verified_range(root_hash, offset, length)?;
        self.touch(root_hash);
        Ok(bytes)
    }

    /// Builds a network range proof for a chunk-aligned range.
    ///
    /// # Errors
    ///
    /// Returns not-found, range, or encoding errors.
    pub fn range_proof(
        &mut self,
        root_hash: &Hash,
        offset: u64,
        length: u64,
    ) -> Result<RangeProof, BlobError> {
        let _paths = self.require_paths(root_hash)?;
        let proof = {
            let tree = self.cached_tree(root_hash)?;
            tree.range_proof(offset, length)?
        };
        self.touch(root_hash);
        Ok(proof)
    }

    /// Pins a blob for an owner, exempting it from LRU eviction.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BlobNotFound`] when missing.
    pub fn pin(&mut self, root_hash: &Hash, owner: &str) -> Result<(), BlobError> {
        if owner.is_empty() {
            return Err(BlobError::InvalidConfig("pin owner must be non-empty"));
        }
        let entry = self
            .entries
            .get_mut(root_hash)
            .ok_or(BlobError::BlobNotFound)?;
        let _inserted = entry.pins.insert(String::from(owner));
        self.persist_metadata()
    }

    /// Removes one pin owner.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BlobNotFound`] when missing.
    pub fn unpin(&mut self, root_hash: &Hash, owner: &str) -> Result<(), BlobError> {
        let entry = self
            .entries
            .get_mut(root_hash)
            .ok_or(BlobError::BlobNotFound)?;
        let _removed = entry.pins.remove(owner);
        self.persist_metadata()
    }

    /// Removes a blob and all three associated files.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BlobNotFound`] when missing.
    pub fn remove(&mut self, root_hash: &Hash) -> Result<GcReport, BlobError> {
        let report = self.remove_entry(root_hash)?;
        self.persist_metadata()?;
        Ok(report)
    }

    /// Evicts unpinned blobs by LRU order until `required_bytes` fit in quotas.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::QuotaExceeded`] if pinned blobs prevent fitting.
    pub fn evict_to_fit(&mut self, required_bytes: u64) -> Result<GcReport, BlobError> {
        let report = self.make_room("", required_bytes)?;
        if !report.removed.is_empty() {
            self.persist_metadata()?;
        }
        Ok(report)
    }

    /// Runs garbage collection, removing orphan/incomplete file triples and
    /// clearing stale index entries. Never leaves `.outboard`/`.bitfield`
    /// without their companion files.
    ///
    /// # Errors
    ///
    /// Returns backend errors if the root directory cannot be read/updated.
    pub fn gc(&mut self) -> Result<GcReport, BlobError> {
        let read_dir = fs::read_dir(&self.root)
            .map_err(|_| BlobError::Backend("cannot scan blob root for gc"))?;
        let mut by_root: BTreeMap<Hash, BTreeSet<FileKind>> = BTreeMap::new();
        let mut stray_paths: Vec<PathBuf> = Vec::new();
        for entry in read_dir.flatten() {
            let file_name = entry.file_name();
            let Some(name) = file_name.to_str() else {
                continue;
            };
            if let Some((hash, kind)) = parse_blob_filename(name) {
                by_root.entry(hash).or_default().insert(kind);
            } else if name.starts_with(".tmp-") {
                stray_paths.push(entry.path());
            }
        }
        let mut report = GcReport::default();
        for (hash, kinds) in by_root {
            let paths = self.paths(&hash);
            let complete = kinds.len() == 3 && paths_complete(&paths);
            let indexed = self.entries.contains_key(&hash);
            if !complete || !indexed {
                let accounting = file_accounting(&paths).unwrap_or_default();
                remove_files(&paths)?;
                if let Some(entry) = self.entries.remove(&hash) {
                    self.account_remove(&entry.workload, entry.accounting);
                    let _removed = self.trees.remove(&hash);
                }
                report.removed.push(hash);
                report.reclaimed_bytes = report
                    .reclaimed_bytes
                    .saturating_add(accounting.total_bytes);
            }
        }
        // Remove index entries whose files disappeared out from under us.
        let stale: Vec<Hash> = self
            .entries
            .keys()
            .copied()
            .filter(|hash| !paths_complete(&self.paths(hash)))
            .collect();
        for hash in stale {
            let paths = self.paths(&hash);
            let accounting = file_accounting(&paths).unwrap_or_default();
            remove_files(&paths)?;
            if let Some(entry) = self.entries.remove(&hash) {
                self.account_remove(&entry.workload, entry.accounting);
                let _removed = self.trees.remove(&hash);
            }
            report.removed.push(hash);
            report.reclaimed_bytes = report
                .reclaimed_bytes
                .saturating_add(accounting.total_bytes);
        }
        for path in stray_paths {
            remove_one(&path)?;
        }
        self.persist_metadata()?;
        Ok(report)
    }

    /// Returns in-memory accounting for one stored blob.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BlobNotFound`] when missing.
    pub fn accounting(&self, root_hash: &Hash) -> Result<BlobAccounting, BlobError> {
        self.entries
            .get(root_hash)
            .map(|entry| entry.accounting)
            .ok_or(BlobError::BlobNotFound)
    }

    /// Returns aggregate in-memory accounting across all indexed blobs.
    ///
    /// # Errors
    ///
    /// This accounting path is infallible; the result type is retained for API
    /// compatibility.
    pub const fn total_accounting(&self) -> Result<BlobAccounting, BlobError> {
        Ok(self.total)
    }

    /// Returns per-workload byte usage.
    #[must_use]
    pub fn workload_usage(&self, workload: &str) -> u64 {
        self.workload_bytes.get(workload).copied().unwrap_or(0)
    }

    /// Returns explain-data rows for all indexed blobs with in-memory accounting.
    ///
    /// # Errors
    ///
    /// This listing path is infallible; the result type is retained for API
    /// compatibility.
    pub fn explain(&self) -> Result<Vec<StorageExplainEntry>, BlobError> {
        let mut rows = Vec::with_capacity(self.entries.len());
        for (hash, entry) in &self.entries {
            rows.push(StorageExplainEntry {
                root_hash: *hash,
                total_len: entry.total_len,
                workload: entry.workload.clone(),
                accounting: entry.accounting,
                pin_owners: entry.pins.iter().cloned().collect(),
                last_access_tick: entry.last_access_tick,
            });
        }
        Ok(rows)
    }

    /// Returns metadata for one blob, updating its LRU access tick.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::BlobNotFound`] when missing.
    pub fn describe(&mut self, root_hash: &Hash) -> Result<StoredBlob, BlobError> {
        let accounting = self.accounting(root_hash)?;
        let entry = self.entries.get(root_hash).ok_or(BlobError::BlobNotFound)?;
        Ok(StoredBlob {
            root_hash: *root_hash,
            total_len: entry.total_len,
            workload: entry.workload.clone(),
            accounting,
            pinned: !entry.pins.is_empty(),
            last_access_tick: entry.last_access_tick,
        })
    }

    /// Returns whether a root hash is indexed.
    #[must_use]
    pub fn contains(&self, root_hash: &Hash) -> bool {
        self.entries.contains_key(root_hash)
    }

    /// Returns the number of indexed blobs.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the store is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Reads raw stored data bytes without touching the LRU tick.
    fn read_raw_data(&mut self, root_hash: &Hash) -> Result<Vec<u8>, BlobError> {
        let _paths = self.require_paths(root_hash)?;
        let paths = self.paths(root_hash);
        let tree = self.cached_tree(root_hash)?;
        let data =
            fs::read(&paths.data).map_err(|_| BlobError::Backend("data file read failed"))?;
        let data_len = u64::try_from(data.len()).unwrap_or(u64::MAX);
        let verified = tree.verified_range(&data, 0, data_len)?;
        if verified.len() != data.len() {
            return Err(BlobError::HashMismatch);
        }
        Ok(data)
    }

    /// Returns paths after confirming the blob is indexed.
    fn require_paths(&self, root_hash: &Hash) -> Result<BlobPaths, BlobError> {
        if !self.entries.contains_key(root_hash) {
            return Err(BlobError::BlobNotFound);
        }
        Ok(self.paths(root_hash))
    }

    /// Touches LRU state for an existing blob.
    fn touch(&mut self, root_hash: &Hash) {
        self.tick = self.tick.saturating_add(1);
        if let Some(entry) = self.entries.get_mut(root_hash) {
            entry.last_access_tick = self.tick;
        }
    }

    /// Best-effort flushes metadata after partial eviction before an error.
    fn finish_room_error(&mut self, error: BlobError) -> Result<GcReport, BlobError> {
        if self.metadata_dirty {
            let _ignored = self.persist_metadata();
        }
        Err(error)
    }

    /// Evicts unpinned blobs until the new blob fits global and workload quotas.
    fn make_room(&mut self, workload: &str, required: u64) -> Result<GcReport, BlobError> {
        let mut report = GcReport::default();
        loop {
            let total = self.total.total_bytes;
            let workload_used = if workload.is_empty() {
                0
            } else {
                self.workload_bytes.get(workload).copied().unwrap_or(0)
            };
            let workload_limit = self
                .quotas
                .per_workload_bytes
                .get(workload)
                .copied()
                .unwrap_or(u64::MAX);
            let global_ok = total.saturating_add(required) <= self.quotas.global_bytes;
            let workload_ok =
                workload.is_empty() || workload_used.saturating_add(required) <= workload_limit;
            if global_ok && workload_ok {
                return Ok(report);
            }
            if total == 0 {
                return self.finish_room_error(BlobError::QuotaExceeded);
            }
            let candidate = self
                .entries
                .iter()
                .filter(|(_, entry)| entry.pins.is_empty())
                .min_by_key(|(_, entry)| entry.last_access_tick)
                .map(|(hash, _)| *hash);
            let Some(victim) = candidate else {
                return self.finish_room_error(BlobError::QuotaExceeded);
            };
            let removed = match self.remove_entry(&victim) {
                Ok(removed) => removed,
                Err(error) => return self.finish_room_error(error),
            };
            report.removed.extend(removed.removed);
            report.reclaimed_bytes = report
                .reclaimed_bytes
                .saturating_add(removed.reclaimed_bytes);
        }
    }
}

/// Loads and validates the persisted metadata sidecar or returns defaults.
fn load_persisted_metadata(root: &Path) -> Result<PersistedMetadata, BlobError> {
    let metadata_path = root.join(METADATA_FILE);
    match fs::read(&metadata_path) {
        Ok(bytes) => {
            let parsed: PersistedMetadata = serde_json::from_slice(&bytes)
                .map_err(|_| BlobError::Backend("invalid blob metadata file"))?;
            if parsed.version != METADATA_VERSION {
                return Err(BlobError::Backend("unsupported blob metadata version"));
            }
            Ok(parsed)
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(PersistedMetadata {
            version: METADATA_VERSION,
            entries: BTreeMap::new(),
        }),
        Err(_) => Err(BlobError::Backend("cannot read blob metadata file")),
    }
}

impl Drop for BlobStore {
    fn drop(&mut self) {
        if self.metadata_dirty {
            let _ignored = self.persist_metadata();
        }
    }
}

/// Returns filesystem identity for a file when available.
fn file_stamp(path: &Path) -> Option<FileStamp> {
    let metadata = fs::metadata(path).ok()?;
    Some(FileStamp {
        len: metadata.len(),
        modified: metadata.modified().ok(),
    })
}

/// Validates an outboard header and declared root/length without hashing chunks.
fn validate_outboard_file(paths: &BlobPaths, root_hash: &Hash, data_len: u64) -> Option<u64> {
    let mut file = File::open(&paths.outboard).ok()?;
    let file_len = file.metadata().ok()?.len();
    let mut header = [0_u8; OUTBOARD_HEADER_LEN];
    file.read_exact(&mut header).ok()?;
    let parsed = parse_outboard_header(&header).ok()?;
    if parsed.root_hash != *root_hash || parsed.total_len != data_len {
        return None;
    }
    let expected_len = outboard_encoded_len(parsed.chunk_count)?;
    if file_len != expected_len {
        return None;
    }
    Some(file_len)
}

/// Kinds of blob sidecar files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum FileKind {
    /// `.data`
    Data,
    /// `.outboard`
    Outboard,
    /// `.bitfield`
    Bitfield,
}

/// Parses `<hex96>.{data,outboard,bitfield}` file names.
fn parse_blob_filename(name: &str) -> Option<(Hash, FileKind)> {
    let (base, kind) = if let Some(base) = name.strip_suffix(DATA_EXT) {
        (base, FileKind::Data)
    } else if let Some(base) = name.strip_suffix(OUTBOARD_EXT) {
        (base, FileKind::Outboard)
    } else {
        (name.strip_suffix(BITFIELD_EXT)?, FileKind::Bitfield)
    };
    let hash = hex_decode(base)?;
    Some((hash, kind))
}

/// Checks all three files exist.
fn paths_complete(paths: &BlobPaths) -> bool {
    paths.data.is_file() && paths.outboard.is_file() && paths.bitfield.is_file()
}

/// Writes the blob triple atomically enough for tests: cleanup on error.
fn write_triple(
    paths: &BlobPaths,
    data: &[u8],
    outboard: &[u8],
    bitfield: &[u8],
) -> Result<(), ()> {
    fs::write(&paths.data, data).map_err(|_| ())?;
    if fs::write(&paths.outboard, outboard).is_err() {
        let _ignored = remove_one(&paths.data);
        return Err(());
    }
    if fs::write(&paths.bitfield, bitfield).is_err() {
        let _ignored = remove_one(&paths.data);
        let _ignored = remove_one(&paths.outboard);
        return Err(());
    }
    Ok(())
}

/// Removes all three companion files.
fn remove_files(paths: &BlobPaths) -> Result<(), BlobError> {
    remove_one(&paths.data)?;
    remove_one(&paths.outboard)?;
    remove_one(&paths.bitfield)?;
    Ok(())
}

/// Removes one file, ignoring missing-file errors.
fn remove_one(path: &Path) -> Result<(), BlobError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(BlobError::Backend("cannot delete blob file")),
    }
}

/// Computes file accounting from disk metadata.
fn file_accounting(paths: &BlobPaths) -> Option<BlobAccounting> {
    let data = fs::metadata(&paths.data).ok()?.len();
    let outboard = fs::metadata(&paths.outboard).ok()?.len();
    let bitfield = fs::metadata(&paths.bitfield).ok()?.len();
    Some(BlobAccounting {
        data_bytes: data,
        outboard_bytes: outboard,
        bitfield_bytes: bitfield,
        total_bytes: data.saturating_add(outboard).saturating_add(bitfield),
    })
}

/// Encodes a hash as lowercase hex.
fn hex_encode(hash: &Hash) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(hash.len().saturating_mul(2));
    for byte in hash {
        let high = usize::from(byte >> 4);
        let low = usize::from(byte & 0x0f);
        if let (Some(h), Some(l)) = (HEX.get(high), HEX.get(low)) {
            out.push(char::from(*h));
            out.push(char::from(*l));
        }
    }
    out
}

/// Decodes a 96-character lowercase hex hash strictly.
fn hex_decode(text: &str) -> Option<Hash> {
    if text.len() != 96 {
        return None;
    }
    let bytes = text.as_bytes();
    let mut out = [0_u8; 48];
    for (index, byte) in out.iter_mut().enumerate() {
        let high = hex_nibble(*bytes.get(index.saturating_mul(2))?)?;
        let low = hex_nibble(*bytes.get(index.saturating_mul(2).saturating_add(1))?)?;
        *byte = (high << 4) | low;
    }
    Some(out)
}

/// Converts one ASCII hex digit into a nibble.
const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte.saturating_sub(b'0')),
        b'a'..=b'f' => Some(byte.saturating_sub(b'a').saturating_add(10)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "storage recovery and persistence regression fixtures use unwrap on deterministic temp paths"
    )]

    use core::sync::atomic::{AtomicU64, Ordering};
    use std::path::PathBuf;

    use super::*;

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_root(label: &str) -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "quantlinks-blobs-storage-{label}-{}-{id}",
            std::process::id()
        ))
    }

    fn unused_quotas() -> QuotaConfig {
        QuotaConfig::new(1024 * 1024, BTreeMap::new())
    }

    #[test]
    fn open_recovers_legacy_or_missing_metadata_entries_and_persists_sidecar() {
        let root = temp_root("legacy");
        let _ignored = fs::remove_dir_all(&root);
        let data = b"legacy blob payload";
        let mut store = BlobStore::open(&root, unused_quotas()).unwrap();
        let stored = store.put(data, "chat").unwrap();
        let metadata_path = root.join(METADATA_FILE);
        assert!(metadata_path.is_file());
        drop(store);

        // Legacy store: sidecar entirely absent while a complete triple exists.
        fs::remove_file(&metadata_path).unwrap();
        let mut reopened = BlobStore::open(&root, unused_quotas()).unwrap();
        assert_eq!(reopened.len(), 1);
        let described = reopened.describe(&stored.root_hash).unwrap();
        assert_eq!(described.workload, "unattributed");
        assert!(!described.pinned);
        assert!(metadata_path.is_file());
        drop(reopened);

        // Crash window: sidecar exists but lacks the triple's entry.
        let empty = PersistedMetadata {
            version: METADATA_VERSION,
            entries: BTreeMap::new(),
        };
        fs::write(&metadata_path, serde_json::to_vec(&empty).unwrap()).unwrap();
        let reopened_again = BlobStore::open(&root, unused_quotas()).unwrap();
        assert_eq!(reopened_again.len(), 1);
        let saved: PersistedMetadata =
            serde_json::from_slice(&fs::read(&metadata_path).unwrap()).unwrap();
        assert_eq!(
            saved
                .entries
                .get(&hex_encode(&stored.root_hash))
                .unwrap()
                .workload,
            "unattributed"
        );
        drop(reopened_again);

        // Corrupt or incompatible metadata still fails closed.
        fs::write(&metadata_path, b"not-json").unwrap();
        assert!(matches!(
            BlobStore::open(&root, unused_quotas()),
            Err(BlobError::Backend("invalid blob metadata file"))
        ));
        let future = PersistedMetadata {
            version: METADATA_VERSION.saturating_add(1),
            entries: BTreeMap::new(),
        };
        fs::write(&metadata_path, serde_json::to_vec(&future).unwrap()).unwrap();
        assert!(matches!(
            BlobStore::open(&root, unused_quotas()),
            Err(BlobError::Backend("unsupported blob metadata version"))
        ));
        let _ignored = fs::remove_dir_all(&root);
    }

    #[test]
    fn put_failure_rolls_back_and_existing_hash_retry_persists_metadata() {
        let root = temp_root("retry");
        let _ignored = fs::remove_dir_all(&root);
        let data = b"retry blob payload";
        let mut store = BlobStore::open(&root, unused_quotas()).unwrap();

        // Block the atomic sidecar temp path so the put's metadata persist fails.
        let temp_path = root.join("blob-metadata.json.tmp");
        fs::create_dir(&temp_path).unwrap();
        assert!(store.put(data, "chat").is_err());
        assert!(store.is_empty());
        fs::remove_dir(&temp_path).unwrap();

        let stored = store.put(data, "chat").unwrap();
        assert_eq!(store.len(), 1);
        assert!(root.join(METADATA_FILE).is_file());

        // Existing-hash dedup path rewrites a missing sidecar before success.
        fs::remove_file(root.join(METADATA_FILE)).unwrap();
        let retried = store.put(data, "chat").unwrap();
        assert_eq!(retried.root_hash, stored.root_hash);
        assert!(root.join(METADATA_FILE).is_file());
        drop(store);

        let reopened = BlobStore::open(&root, unused_quotas()).unwrap();
        assert_eq!(reopened.len(), 1);
        let _ignored = fs::remove_dir_all(&root);
    }
}
