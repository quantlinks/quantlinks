// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for SHA-384 Merkle chunk bitfield transitions.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness drives bounded bitfield transitions against a simple model"
)]

use bolero::check;
use net_blobs::ChunkBitfield;

#[test]
fn bitfield_set_clear_union_and_wire_roundtrip_match_model() {
    check!()
        .with_type::<(u8, u8, u8)>()
        .for_each(|(raw_count, raw_first, raw_second)| {
            let (raw_count, raw_first, raw_second) = (*raw_count, *raw_first, *raw_second);
            let count = u32::from(raw_count) % 256 + 1;
            let first = u32::from(raw_first) % count;
            let second = u32::from(raw_second) % count;
            let mut bitfield = ChunkBitfield::new(count).unwrap();
            let mut model = vec![false; usize::try_from(count).unwrap()];
            assert_eq!(bitfield.present_count().unwrap(), 0);
            assert!(!bitfield.contains(first).unwrap());
            assert!(bitfield.set(first).unwrap());
            model[usize::try_from(first).unwrap()] = true;
            assert!(!bitfield.set(first).unwrap());
            assert!(bitfield.contains(first).unwrap());
            assert_eq!(bitfield.present_count().unwrap(), 1);

            let mut other = ChunkBitfield::new(count).unwrap();
            other.set(second).unwrap();
            model[usize::try_from(second).unwrap()] = true;
            bitfield.union_with(&other).unwrap();
            for index in 0..count {
                assert_eq!(
                    bitfield.contains(index).unwrap(),
                    model[usize::try_from(index).unwrap()]
                );
            }
            let expected_present =
                u32::try_from(model.iter().filter(|present| **present).count()).unwrap();
            assert_eq!(bitfield.present_count().unwrap(), expected_present);
            assert_eq!(bitfield.is_complete().unwrap(), expected_present == count);
            assert_eq!(ChunkBitfield::decode(&bitfield.encode()).unwrap(), bitfield);
            assert!(bitfield.clear(first).unwrap());
            model[usize::try_from(first).unwrap()] = false;
            if first != second {
                assert!(!bitfield.contains(first).unwrap());
            }
        });
}

#[test]
fn out_of_range_indices_are_rejected() {
    check!()
        .with_type::<(u8, u8)>()
        .for_each(|(raw_count, offset)| {
            let (raw_count, offset) = (*raw_count, *offset);
            let count = u32::from(raw_count) % 64 + 1;
            let mut bitfield = ChunkBitfield::new(count).unwrap();
            let out_of_range = count + u32::from(offset);
            assert!(bitfield.set(out_of_range).is_err());
            assert!(bitfield.clear(out_of_range).is_err());
            assert!(bitfield.contains(out_of_range).is_err());
            assert_eq!(bitfield.present_count().unwrap(), 0);
        });
}
