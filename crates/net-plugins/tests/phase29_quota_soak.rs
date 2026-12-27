// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 plug-in resource quota abuse soak tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "bounded quota stress asserts fail-closed accounting across repeated abuse"
)]

use net_plugins::{PluginError, ResourceAccounting};

#[test]
fn repeated_resource_abuse_never_escapes_limits() {
    let mut accounting = ResourceAccounting::new();
    let disk_limit = 1_000_u64;
    for _ in 0..1_000 {
        let before = accounting.disk_bytes;
        match accounting.charge_disk(64, disk_limit) {
            Ok(()) => assert!(accounting.disk_bytes <= disk_limit),
            Err(PluginError::DiskQuotaExceeded) => {
                assert_eq!(accounting.disk_bytes, before);
                assert!(accounting.disk_bytes + 64 > disk_limit);
            }
            Err(other) => panic!("unexpected disk error: {other:?}"),
        }
    }
    accounting.release_disk(u64::MAX);
    assert_eq!(accounting.disk_bytes, 0);

    for step in 1..=1_000_u64 {
        let before = accounting.fuel_used;
        match accounting.record_fuel(1, 1_000) {
            Ok(()) => assert!(accounting.fuel_used < 1_000),
            Err(PluginError::FuelExhausted) => {
                assert!(before < 1_000);
                assert!(accounting.fuel_used >= 1_000);
            }
            Err(other) => panic!("unexpected fuel error: {other:?}"),
        }
        let memory = step % 2_048;
        let result = accounting.record_memory(memory, 1_024);
        if memory > 1_024 {
            assert!(matches!(result, Err(PluginError::MemoryLimitExceeded)));
        } else {
            result.unwrap();
            assert!(accounting.peak_memory_bytes >= memory);
        }
    }
}
