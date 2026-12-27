// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 32 qlog retention/redaction soak: burst traffic stays within the byte
//! budget, anomalies survive sampling, and secret fields never reach snapshots.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "bounded soak asserts deterministic qlog retention and redaction invariants"
)]

use std::collections::BTreeMap;

use net_obs::{QlogAnomaly, QlogPushOutcome, QlogRecord, QlogStore, QlogStoreConfig};

#[test]
fn qlog_burst_stays_within_budget_keeps_anomalies_and_redacts_secrets() {
    let config = QlogStoreConfig::new(4_096, 3).unwrap();
    let mut store = QlogStore::new(config);
    for sequence in 0..800_u64 {
        let mut fields = BTreeMap::new();
        fields.insert(String::from("path"), format!("path-{sequence}"));
        fields.insert(
            String::from("authorization"),
            String::from("Bearer super-secret-token-value"),
        );
        let anomaly = (sequence % 97 == 0).then_some(QlogAnomaly::PathMigration);
        let outcome = store
            .push(QlogRecord::new(
                sequence,
                sequence * 10,
                "path_event",
                anomaly,
                fields,
            ))
            .unwrap();
        assert!(matches!(
            outcome,
            QlogPushOutcome::Retained { .. } | QlogPushOutcome::SampledOut
        ));
    }
    let retention = store.retention();
    assert!(retention.retained_bytes <= config.byte_budget);
    assert!(retention.retained_records > 0);
    assert!(retention.anomaly_records >= 8);
    assert!(retention.dropped > 0 || retention.sampled_out > 0);
    let snapshot = String::from_utf8(store.snapshot_bytes()).unwrap();
    assert!(!snapshot.contains("super-secret-token-value"));
    assert!(snapshot.len() <= config.byte_budget + retention.retained_records + 8);

    let mut oversized = BTreeMap::new();
    oversized.insert(String::from("blob"), "x".repeat(8_192));
    let outcome = store
        .push(QlogRecord::new(9_000, 9_000, "oversized", None, oversized))
        .unwrap();
    assert!(matches!(outcome, QlogPushOutcome::DroppedTooLarge));
    let after = store.retention();
    assert!(after.retained_bytes <= config.byte_budget);
    assert!(after.dropped >= retention.dropped);
}
