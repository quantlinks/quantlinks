// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Kani harnesses for chunk bitfield partial transitions (run by `cargo kani -p quantlinks-net-blobs`).

use crate::ChunkBitfield;

#[kani::proof]
#[kani::unwind(24)]
fn bitfield_set_contains_clear_transition() {
    let count: u32 = kani::any();
    kani::assume(count > 0 && count <= 16);
    let index: u32 = kani::any();
    kani::assume(index < count);
    let mut bitfield = ChunkBitfield::new(count).unwrap();
    assert!(!bitfield.contains(index).unwrap());
    assert!(bitfield.set(index).unwrap());
    assert!(bitfield.contains(index).unwrap());
    assert!(!bitfield.set(index).unwrap());
    assert!(bitfield.clear(index).unwrap());
    assert!(!bitfield.contains(index).unwrap());
    assert!(!bitfield.clear(index).unwrap());
}

#[kani::proof]
#[kani::unwind(24)]
fn bitfield_union_is_monotonic() {
    let count: u32 = kani::any();
    kani::assume(count > 0 && count <= 16);
    let index: u32 = kani::any();
    kani::assume(index < count);
    let mut left = ChunkBitfield::new(count).unwrap();
    let mut right = ChunkBitfield::new(count).unwrap();
    left.set(index).unwrap();
    right.set(index).unwrap();
    left.union_with(&right).unwrap();
    assert!(left.contains(index).unwrap());
    assert!(right.contains(index).unwrap());
}
