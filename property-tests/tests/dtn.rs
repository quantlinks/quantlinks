// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Bolero property tests for DTN bundle identity and replay windows.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks deterministic bundle ids and monotonic replay windows"
)]

use bolero::check;
use net_dtn::{Bundle, BundleId, DtnError, LargeReplayWindow};

#[test]
fn bundle_id_derivation_is_deterministic_and_domain_separated() {
    check!().with_type::<(String, Vec<u8>)>().for_each(|(label, payload)| {
        let label = label.get(..label.len().min(64)).unwrap_or(label);
        let payload = payload.get(..payload.len().min(256)).unwrap_or(payload);
        let first = BundleId::derive(label, payload).expect("bundle id derives");
        let second = BundleId::derive(label, payload).expect("bundle id derives");
        assert_eq!(first, second);
        assert_eq!(first.as_bytes().len(), 16);
        let other_label = if label == "domain" {
            "domain-separated"
        } else {
            "domain"
        };
        let separated = BundleId::derive(other_label, payload).expect("bundle id derives");
        assert_ne!(separated, first);
    });
    let mut bytes = vec![0_u8; 64];
    let _ = Bundle::decode(&bytes);
    if let Some(first) = bytes.first_mut() {
        *first = 0xff;
    }
    let _ = Bundle::decode(&bytes);
}

#[test]
fn large_replay_window_accepts_new_sequences_and_rejects_duplicates() {
    check!().with_type::<Vec<u16>>().for_each(|raw| {
        let mut window = LargeReplayWindow::new(32).expect("window size valid");
        let mut accepted = std::collections::BTreeSet::new();
        for value in raw.iter().take(24) {
            let sequence = u64::from(value % 128);
            let was_accepted = accepted.contains(&sequence);
            match window.observe(sequence) {
                Ok(()) => {
                    assert!(!was_accepted, "duplicate {sequence} was accepted");
                    accepted.insert(sequence);
                    assert_eq!(window.highest(), Some(window.highest().unwrap_or(sequence).max(sequence)));
                }
                Err(DtnError::ReplayRejected(_)) => {
                    assert!(
                        was_accepted || window.highest().is_some_and(|h| sequence.saturating_add(32) <= h),
                        "unexpected replay rejection for fresh in-window sequence"
                    );
                }
                Err(other) => panic!("unexpected replay window error: {other}"),
            }
        }
    });
}
