// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Kani harnesses for E0 parcel/SCHC header encoding and invalid-input
// rejection (run by `cargo kani -p quantlinks-net-constrained` via Phase 29 CI).

use crate::{FrameType, ParcelHeader, SchcHeader};

#[kani::proof]
fn parcel_and_schc_header_roundtrip_for_valid_fields() {
    let raw_type: u8 = kani::any();
    kani::assume(raw_type < 4);
    let frame_type = match raw_type {
        0 => FrameType::Data,
        1 => FrameType::Ack,
        2 => FrameType::PathRequest,
        _ => FrameType::PathResponse,
    };
    let flags: u8 = kani::any();
    kani::assume(flags <= 0x07);
    let ttl: u8 = kani::any();
    let hop: u8 = kani::any();
    kani::assume(ttl <= 15 && hop <= 15);
    let label: u16 = kani::any();
    let sequence: u16 = kani::any();
    let header = ParcelHeader::new(frame_type, flags, ttl, hop, label, sequence)
        .expect("bounded valid header encodes");
    let encoded = header.encode();
    let decoded = ParcelHeader::decode(&encoded).expect("encoded header decodes");
    assert_eq!(decoded, header);
    let compressed = SchcHeader::from_header(&header, label).expect("header compresses");
    let compressed_wire = compressed.encode();
    let decompressed = SchcHeader::decode(&compressed_wire).expect("SCHC header decodes");
    assert_eq!(decompressed, compressed);
    assert_eq!(decompressed.to_header(label), header);
}

#[kani::proof]
fn reserved_parcel_flags_fail_closed_on_encode_and_decode() {
    let flags: u8 = kani::any();
    kani::assume(flags & !0x07 != 0);
    assert!(ParcelHeader::new(FrameType::Data, flags, 1, 1, 1, 1).is_err());
    let reserve_flag: u8 = kani::any();
    kani::assume(reserve_flag & 0x08 != 0);
    let mut wire = [0_u8; 6];
    wire[0] = (1 << 6) | (reserve_flag & 0x0f);
    assert!(ParcelHeader::decode(&wire).is_err());
}
