// Kani harnesses for chunk bitfield partial transitions (run by Phase 24 CI).
// Run with: kani crates/net-blobs/kani/bitfield.rs (after wiring `kani` dev tooling).

use net_blobs::ChunkBitfield;

#[kani::proof]
fn bitfield_set_contains_clear_transition() {
    let count: u32 = kani::any();
    kani::assume(count > 0 && count <= 256);
    let index: u32 = kani::any();
    kani::assume(index < count);
    let mut bitfield = ChunkBitfield::new(count).unwrap();
    assert!(!bitfield.contains(index).unwrap());
    assert_eq!(bitfield.present_count().unwrap(), 0);
    assert!(bitfield.set(index).unwrap());
    assert!(bitfield.contains(index).unwrap());
    assert_eq!(bitfield.present_count().unwrap(), 1);
    assert!(!bitfield.set(index).unwrap());
    assert_eq!(bitfield.present_count().unwrap(), 1);
    assert!(bitfield.clear(index).unwrap());
    assert!(!bitfield.contains(index).unwrap());
    assert_eq!(bitfield.present_count().unwrap(), 0);
}

#[kani::proof]
fn bitfield_union_is_monotonic() {
    let count: u32 = kani::any();
    kani::assume(count > 0 && count <= 256);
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
