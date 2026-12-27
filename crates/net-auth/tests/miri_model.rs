// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pure-state model boundary checks exercised under Miri and normal tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Miri model check exercises bounded capability/lease state without FFI"
)]

use net_auth::{Capability, Lease, TimeConfidence};

#[test]
fn capability_and_lease_boundary_model_is_defined() {
    let parent = Capability::BlobRead {
        root_hash: [0x22; 48],
        offset: 100,
        length: Some(1_000),
    };
    let child = Capability::BlobRead {
        root_hash: [0x22; 48],
        offset: 200,
        length: Some(500),
    };
    child.check_attenuates(&parent).unwrap();
    let expanded = Capability::BlobRead {
        root_hash: [0x22; 48],
        offset: 200,
        length: Some(1_000),
    };
    assert!(expanded.check_attenuates(&parent).is_err());

    let parent_lease = Lease::new(Some(100), 200).unwrap();
    let child_lease = Lease::new(Some(120), 180).unwrap();
    assert!(parent_lease.contains(&child_lease));
    assert!(
        parent_lease
            .check_time(&TimeConfidence::new(150, 0).unwrap())
            .is_ok()
    );
    assert!(
        parent_lease
            .check_time(&TimeConfidence::new(150, 60).unwrap())
            .is_err()
    );
}
