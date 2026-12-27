// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for air fragmentation and reassembly.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks fragment framing and reassembly over bounded MTUs"
)]

use bolero::check;
use net_air::{
    FRAGMENT_HEADER_LEN, Fragment, FragmentReassembler, MAX_FRAGMENTS, MAX_FRAGMENT_PAYLOAD,
    PassthroughFec, fragment_payload,
};

#[test]
fn fragment_encode_decode_roundtrips_for_valid_fields() {
    check!()
        .with_type::<(u16, u16, Vec<u8>)>()
        .for_each(|(raw_total, raw_index, payload)| {
            let total = u32::from(*raw_total % 16) + 1;
            let index = u32::from(*raw_index) % total;
            let payload = payload.get(..payload.len().min(256)).unwrap_or(payload);
            let fragment = Fragment {
                index,
                total,
                payload: payload.to_vec(),
            };
            let encoded = fragment.encode().expect("bounded fragment encodes");
            assert_eq!(encoded.len(), FRAGMENT_HEADER_LEN + payload.len());
            assert_eq!(Fragment::decode(&encoded).unwrap(), fragment);
        });
}

#[test]
fn fragment_payload_roundtrips_through_reassembler() {
    check!()
        .with_type::<(Vec<u8>, u8)>()
        .for_each(|(payload, raw_mtu)| {
            let payload = payload.get(..payload.len().min(1_024)).unwrap_or(payload);
            let mtu = usize::from(*raw_mtu).clamp(FRAGMENT_HEADER_LEN + 1, 256);
            let fragments = fragment_payload(payload, mtu, &mut PassthroughFec)
                .expect("valid mtu fragments payload");
            assert!(fragments.len() <= MAX_FRAGMENTS);
            let mut reassembler = FragmentReassembler::new();
            let mut rebuilt = None;
            for fragment in &fragments {
                assert!(fragment.len() <= mtu);
                assert!(fragment.len() <= FRAGMENT_HEADER_LEN + MAX_FRAGMENT_PAYLOAD);
                rebuilt = reassembler
                    .add(fragment, &mut PassthroughFec)
                    .expect("fragment reassembles");
            }
            assert_eq!(rebuilt.as_deref(), Some(payload));
        });
}
