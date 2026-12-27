// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for untrusted transport control/ALPN decoders and
//! version negotiation.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness asserts arbitrary decoder inputs never panic and preserve invariants"
)]

use bolero::check;
use net_transport_proto::{ControlFrame, Plane, negotiate_versions};

#[test]
fn transport_control_decoders_never_panic_and_roundtrip_canonical_frames() {
    check!().with_type::<Vec<u8>>().for_each(|bytes| {
        let bytes = bytes.as_slice();
        let _unused = Plane::from_alpn(bytes);
        if let Ok(frame) = ControlFrame::decode(bytes) {
            let encoded = frame.encode().expect("decoded frame must re-encode");
            let decoded = ControlFrame::decode(&encoded).expect("encoded frame must decode");
            assert_eq!(decoded, frame);
        }
    });
}

#[test]
fn version_negotiation_stays_inside_overlap_and_never_downgrades_below_floor() {
    check!().with_type::<(u32, u32, u32, u32)>().for_each(
        |(policy_min, policy_max, peer_min, peer_max)| {
            let (policy_min, policy_max, peer_min, peer_max) =
                (*policy_min, *policy_max, *peer_min, *peer_max);
            if let Ok(selected) = negotiate_versions(policy_min, policy_max, peer_min, peer_max) {
                assert!(selected >= policy_min);
                assert!(selected <= policy_max);
                assert!(selected >= peer_min);
                assert!(selected <= peer_max);
            }
        },
    );
}

#[test]
fn every_alpn_plane_roundtrips_through_bytes() {
    for plane in Plane::ALL {
        let alpn = plane.alpn();
        assert_eq!(Plane::from_alpn(alpn).unwrap(), plane);
        let mut mutated = alpn.to_vec();
        mutated.push(0);
        assert!(Plane::from_alpn(&mutated).is_err());
    }
}
