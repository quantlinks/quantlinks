// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Published protocol conformance vectors checked against implementation limits.

#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_alloc,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    reason = "vector fixture"
)]

use net_access::content::MAX_OBJECT_BYTES;
use net_access::grant::MAX_GRANT_LIFETIME_SECS;
use net_access::protocol::{MAX_CONTROL_FRAME, PROTOCOL_VERSION};
use net_access::stream::{MAX_STREAM_FRAME_BYTES, StreamFrame};

#[test]
fn published_v1_limits_and_negative_vectors_match_implementation() {
    let vectors: serde_json::Value =
        serde_json::from_str(include_str!("../../../docs/access-conformance-v1.json")).unwrap();
    assert_eq!(vectors["version"], PROTOCOL_VERSION);
    assert_eq!(
        vectors["limits"]["control_frame_bytes"],
        MAX_CONTROL_FRAME as u64
    );
    assert_eq!(
        vectors["limits"]["stream_frame_bytes"],
        MAX_STREAM_FRAME_BYTES as u64
    );
    assert_eq!(vectors["limits"]["object_bytes"], MAX_OBJECT_BYTES as u64);
    assert_eq!(
        vectors["limits"]["max_grant_lifetime_seconds"],
        MAX_GRANT_LIFETIME_SECS
    );
    assert_eq!(
        vectors["limits"]["max_transfer_ticket_seconds"],
        net_access::MAX_TRANSFER_TICKET_LIFETIME_SECS
    );
    assert_eq!(
        vectors["limits"]["max_stream_ticket_seconds"],
        net_access::MAX_STREAM_TICKET_LIFETIME_SECS
    );
    assert!(
        StreamFrame::Data {
            data: vec![0; MAX_STREAM_FRAME_BYTES + 1]
        }
        .validate()
        .is_err()
    );
    let negatives = vectors["negative_vectors"].as_array().unwrap();
    assert!(negatives.iter().any(|v| v["reason"] == "approval-required"));
    assert!(negatives.iter().any(|v| v["reason"] == "revoked"));
}
