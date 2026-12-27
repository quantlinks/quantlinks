// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
// Kani harnesses for transport control-frame canonical encoding and version
// negotiation (run by `cargo kani -p quantlinks-net-transport-proto` via Phase 24 CI).

use crate::{ControlFrame, TransportError, negotiate_versions};

#[kani::proof]
fn version_offer_roundtrip_for_arbitrary_versions() {
    let min_version: u32 = kani::any();
    let max_version: u32 = kani::any();
    let frame = ControlFrame::VersionOffer {
        min_version,
        max_version,
    };
    let encoded = frame.encode().expect("version offer always encodes");
    assert_eq!(encoded.len(), 9);
    assert_eq!(encoded[0], 1);
    let decoded = ControlFrame::decode(&encoded).expect("version offer decodes");
    assert_eq!(decoded, frame);
}

#[kani::proof]
fn version_select_roundtrip_for_arbitrary_version() {
    let version: u32 = kani::any();
    let frame = ControlFrame::VersionSelect { version };
    let encoded = frame.encode().expect("version select always encodes");
    assert_eq!(encoded.len(), 5);
    assert_eq!(encoded[0], 2);
    let decoded = ControlFrame::decode(&encoded).expect("version select decodes");
    assert_eq!(decoded, frame);
}

#[kani::proof]
fn version_negotiation_never_downgrades_below_policy_floor() {
    let policy_min: u32 = kani::any();
    let policy_max: u32 = kani::any();
    let peer_min: u32 = kani::any();
    let peer_max: u32 = kani::any();
    kani::assume(policy_min >= 1);
    kani::assume(policy_min <= policy_max);
    kani::assume(peer_min <= peer_max);
    match negotiate_versions(policy_min, policy_max, peer_min, peer_max) {
        Ok(selected) => {
            kani::assert(selected >= policy_min, "selected below policy floor");
            kani::assert(selected <= policy_max, "selected above policy ceiling");
            kani::assert(selected >= peer_min, "selected below peer minimum");
            kani::assert(selected <= peer_max, "selected above peer maximum");
        }
        Err(TransportError::VersionMismatch) => {}
        Err(_error) => {
            kani::assert(false, "valid bounds returned a non-version error");
        }
    }
}

#[kani::proof]
fn decode_rejects_invalid_control_frame_tag() {
    let tag: u8 = kani::any();
    kani::assume(tag == 0 || tag > 3);
    let bytes = [tag, 0, 0, 0, 0, 0, 0, 0, 0];
    let result = ControlFrame::decode(&bytes);
    kani::assert(result.is_err(), "unknown tag must fail closed");
}
