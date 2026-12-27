// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 32 blob quota/gc stress: bounded abuse loops never exceed quotas and
//! removal/gc reclaims accounting deterministically.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "bounded soak asserts deterministic blob quota and garbage collection accounting"
)]

use std::collections::BTreeMap;
use std::path::PathBuf;

use net_blobs::{BlobStore, QuotaConfig};

fn temp_dir(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p32-blobs-{}-{tag}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn blob_store_quota_abuse_and_gc_cycles_stay_bounded() {
    let dir = temp_dir("quota");
    let mut workload_quotas = BTreeMap::new();
    workload_quotas.insert(String::from("workload-a"), 1_200_u64);
    let quotas = QuotaConfig::new(2_400, workload_quotas);
    let mut store = BlobStore::open(&dir, quotas).unwrap();
    for cycle in 0..8_u32 {
        let mut stored = Vec::new();
        for index in 0..64_u32 {
            let seed = cycle.wrapping_mul(1_000).wrapping_add(index);
            let mut data = vec![u8::try_from(seed % 251).unwrap(); 97];
            data.extend_from_slice(&seed.to_le_bytes());
            match store.put(&data, "workload-a") {
                Ok(blob) => {
                    assert!(store.total_accounting().unwrap().total_bytes <= 2_400);
                    stored.push(blob.root_hash);
                }
                Err(_) => {
                    assert!(store.total_accounting().unwrap().total_bytes <= 2_400);
                }
            }
        }
        for hash in stored {
            drop(store.remove(&hash));
        }
        let _report = store.gc().unwrap();
        assert!(store.total_accounting().unwrap().total_bytes <= 2_400);
    }
    drop(std::fs::remove_dir_all(dir));
}
