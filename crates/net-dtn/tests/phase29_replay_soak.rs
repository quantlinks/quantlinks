// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 bounded soak and regression tests for DTN replay windows/bundles.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "deterministic bounded soak fixtures assert monotonic replay and bundle invariants"
)]

use net_auth::DidKey;
use net_crypto::identity_from_seed;
use net_dtn::{Bundle, BundleId, BundlePriority, DtnError, LargeReplayWindow, TaiTime};

#[test]
fn replay_window_rejects_duplicate_after_initial_highest_without_eviction_bug() {
    let mut window = LargeReplayWindow::new(32).unwrap();
    window.observe(0).unwrap();
    window.observe(1).unwrap();
    assert!(matches!(
        window.observe(0),
        Err(DtnError::ReplayRejected(_))
    ));
    assert_eq!(window.highest(), Some(1));
    // Sequence 32 is allowed at the exact upper edge of the 32-wide window.
    let mut edge = LargeReplayWindow::new(32).unwrap();
    edge.observe(0).unwrap();
    edge.observe(32).unwrap();
    assert!(edge.observe(0).is_err());
    assert!(edge.observe(31).is_ok());
    assert!(edge.observe(31).is_err());
}

#[test]
fn bounded_replay_and_bundle_soak_never_accepts_replay() {
    let source = DidKey::from_verifying_key(
        identity_from_seed(&[1_u8; 32])
            .unwrap()
            .public_key()
            .clone(),
    );
    let destination = DidKey::from_verifying_key(
        identity_from_seed(&[2_u8; 32])
            .unwrap()
            .public_key()
            .clone(),
    );
    for cycle in 0..64_u64 {
        let mut window = LargeReplayWindow::new(16).unwrap();
        for step in 0..24_u64 {
            let sequence = cycle.wrapping_mul(31).wrapping_add(step * 3);
            let result = window.observe(sequence);
            if result.is_ok() {
                assert!(window.observe(sequence).is_err());
            }
        }
        if let Ok(payload_len) = usize::try_from(cycle % 32) {
            let payload = vec![u8::try_from(cycle % 251).unwrap(); payload_len + 1];
            let id = BundleId::derive("phase29-soak", &payload).unwrap();
            let bundle = Bundle::new(
                id,
                source.clone(),
                destination.clone(),
                TaiTime::new(1_000 + cycle),
                TaiTime::new(2_000 + cycle),
                BundlePriority::Normal,
                cycle % 2 == 0,
                cycle,
                payload,
            )
            .unwrap();
            let encoded = bundle.encode().unwrap();
            assert_eq!(Bundle::decode(&encoded).unwrap(), bundle);
        }
    }
}
