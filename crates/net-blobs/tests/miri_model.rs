// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pure-state bitfield boundary model checks exercised under Miri and normal tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Miri model check exercises bounded chunk-bitfield transitions without FFI"
)]

use net_blobs::ChunkBitfield;

#[test]
fn bitfield_boundary_model_roundtrips_without_ffi() {
    let mut bitfield = ChunkBitfield::new(17).unwrap();
    bitfield.set_range(2, 7).unwrap();
    assert_eq!(bitfield.present_count().unwrap(), 7);
    assert_eq!(bitfield.first_missing().unwrap(), Some(0));
    assert!(bitfield.set(17).is_err());
    assert!(bitfield.contains(17).is_err());
    let encoded = bitfield.encode();
    let decoded = ChunkBitfield::decode(&encoded).unwrap();
    assert_eq!(decoded, bitfield);
    let mut other = ChunkBitfield::new(17).unwrap();
    other.set(16).unwrap();
    bitfield.union_with(&other).unwrap();
    assert_eq!(bitfield.present_count().unwrap(), 8);
    assert!(bitfield.clear(2).unwrap());
    assert!(!bitfield.contains(2).unwrap());
}
