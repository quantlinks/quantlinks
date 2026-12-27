// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Pure constrained E0 header/sequence state model checks exercised under Miri
//! and normal tests without crypto/socket/FFI execution.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Miri model check exercises bounded E0 header and sequence-window state"
)]

use net_constrained::{E0_VERSION, FrameType, ParcelHeader, SchcHeader, SequenceWindow};

#[test]
fn e0_header_and_sequence_window_boundary_model_is_defined() {
    let header = ParcelHeader::new(FrameType::Data, 1, 7, 3, 0x1234, 0xbeef).unwrap();
    let encoded = header.encode();
    assert_eq!(encoded[0] >> 6, E0_VERSION);
    assert_eq!(ParcelHeader::decode(&encoded).unwrap(), header);
    let compressed = SchcHeader::from_header(&header, 9).unwrap();
    let compressed_wire = compressed.encode();
    assert_eq!(SchcHeader::decode(&compressed_wire).unwrap(), compressed);
    assert_eq!(compressed.to_header(0x1234), header);

    let mut window = SequenceWindow::new();
    window.accept(3).unwrap();
    assert!(window.accept(3).is_err());
    window.accept(4).unwrap();
    assert!(window.accept(4).is_err());
    window.accept(5).unwrap();
}
