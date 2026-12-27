// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for E0 parcel headers and framing budgets.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks E0 fixed-header encoding and invalid-input rejection"
)]

use bolero::check;
use net_constrained::{
    E0_MAX_MTU, E0_MAX_PAYLOAD, E0_METADATA_HEADER_LEN, E0_PARCEL_OVERHEAD, FrameType,
    ParcelHeader, SchcHeader,
};

#[test]
fn parcel_header_encode_decode_roundtrips_for_valid_inputs() {
    check!()
        .with_type::<(u8, u8, u8, u8, u16, u16)>()
        .for_each(|(raw_type, raw_flags, raw_ttl, raw_hop, label, sequence)| {
            let frame_type = match *raw_type % 4 {
                0 => FrameType::Data,
                1 => FrameType::Ack,
                2 => FrameType::PathRequest,
                _ => FrameType::PathResponse,
            };
            let flags = raw_flags & 0x07;
            let ttl = raw_ttl & 0x0f;
            let hop = raw_hop & 0x0f;
            let header = ParcelHeader::new(frame_type, flags, ttl, hop, *label, *sequence)
                .expect("bounded nibble header validates");
            let encoded = header.encode();
            assert_eq!(encoded.len(), E0_METADATA_HEADER_LEN);
            assert_eq!(ParcelHeader::decode(&encoded).unwrap(), header);
            let compressed = SchcHeader::from_header(&header, *label).unwrap();
            let encoded = compressed.encode();
            assert_eq!(SchcHeader::decode(&encoded).unwrap(), compressed);
            assert_eq!(compressed.to_header(*label), header);
        });
}

#[test]
fn arbitrary_parcel_bytes_never_panic_and_reserved_flags_fail_closed() {
    check!().with_type::<Vec<u8>>().for_each(|bytes| {
        let sample = bytes.get(..bytes.len().min(16)).unwrap_or(bytes);
        if let Ok(header) = ParcelHeader::decode(sample) {
            assert!(header.version == 1);
            assert_eq!(header.flags & 0x08, 0);
            assert_eq!(ParcelHeader::decode(&header.encode()).unwrap(), header);
        }
        if let Ok(header) = SchcHeader::decode(sample) {
            assert_eq!(header.flags & 0x08, 0);
            assert_eq!(SchcHeader::decode(&header.encode()).unwrap(), header);
        }
    });
    assert_eq!(E0_MAX_PAYLOAD + E0_PARCEL_OVERHEAD, E0_MAX_MTU);
}
