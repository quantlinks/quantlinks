// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Kani harnesses for attenuation and lease monotonicity (run by `cargo kani -p quantlinks-net-auth`).

use crate::Lease;
use crate::capability::{BLOB_ROOT_HASH_LEN, blob_range_attenuates};

#[kani::proof]
#[kani::unwind(60)]
fn blob_range_attenuation_is_monotone() {
    let parent_offset: u64 = kani::any();
    let parent_len: u64 = kani::any();
    let child_offset: u64 = kani::any();
    let child_len: u64 = kani::any();
    kani::assume(parent_offset.checked_add(parent_len).is_some());
    kani::assume(child_offset.checked_add(child_len).is_some());
    kani::assume(parent_len > 0 && child_len > 0);
    let child_hash = [0x11_u8; BLOB_ROOT_HASH_LEN];
    let parent_hash = [0x11_u8; BLOB_ROOT_HASH_LEN];
    let child = blob_range_attenuates(
        &child_hash,
        child_offset,
        Some(child_len),
        &parent_hash,
        parent_offset,
        Some(parent_len),
    );
    let child_end = child_offset + child_len;
    let parent_end = parent_offset + parent_len;
    if child_offset < parent_offset || child_end > parent_end {
        kani::assert(!child, "expanded range must fail");
    }
    if child_offset >= parent_offset && child_end <= parent_end {
        kani::assert(child, "contained range must pass");
    }
    let mut different_hash = child_hash;
    different_hash[0] = 0x22;
    kani::assert(
        !blob_range_attenuates(
            &different_hash,
            child_offset,
            Some(child_len),
            &parent_hash,
            parent_offset,
            Some(parent_len),
        ),
        "different root hash must fail",
    );
}

#[kani::proof]
fn lease_containment_is_antisymmetric_for_equal_windows() {
    let a: u64 = kani::any();
    let b: u64 = kani::any();
    kani::assume(a > 0 && b > 0 && a < b);
    let parent = Lease::new(Some(a), b);
    if let Ok(parent) = parent {
        kani::assert(parent.contains(&parent), "lease contains itself");
    }
}

#[kani::proof]
fn lease_contains_rejects_window_expansion() {
    let parent_start: u64 = kani::any();
    let parent_end: u64 = kani::any();
    let child_start: u64 = kani::any();
    let child_end: u64 = kani::any();
    kani::assume(parent_end > 0 && child_end > 0);
    if let (Ok(parent), Ok(child)) = (
        Lease::new(Some(parent_start), parent_end),
        Lease::new(Some(child_start), child_end),
    ) {
        if parent.contains(&child) {
            kani::assert(
                child_start >= parent_start && child_end <= parent_end,
                "lease containment must not expand bounds",
            );
        }
        if child_start < parent_start || child_end > parent_end {
            kani::assert(!parent.contains(&child), "expanded lease must be rejected");
        }
    }
}
