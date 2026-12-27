// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 bounded A/B upgrade, crash-restart, and rollback soak tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::collapsible_if,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "bounded file-slot soak exercises repeated upgrade/rollback and manager restart"
)]

use std::path::PathBuf;

use net_update::{
    FileArtifactHealthProbe, FileSlotManager, HealthProbe, ReleaseManifest, SlotId, SlotManager,
    UpdateChannel,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p29-update-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn digest(data: &[u8]) -> Vec<u8> {
    net_crypto::hash::sha384(data).unwrap().to_vec()
}

#[test]
fn bounded_upgrade_restart_and_rollback_soak_preserves_active_release() {
    let dir = temp_dir("soak");
    let root = dir.join("slots");
    let mut manager = FileSlotManager::new(&root).unwrap();
    let mut probe = FileArtifactHealthProbe::new(&root);
    let mut expected_active: Option<(String, u64)> = None;
    let mut previous: Option<(SlotId, ReleaseManifest)> = None;

    for cycle in 1_u64..=48 {
        let artifact =
            vec![u8::try_from(cycle % 251).unwrap(); 512 + usize::try_from(cycle).unwrap()];
        let manifest = ReleaseManifest::new_full(
            &format!("v0.{cycle}.0"),
            cycle,
            UpdateChannel::Stable,
            digest(&artifact),
            None,
        )
        .unwrap();
        let slot = manager.write_inactive(&manifest, &artifact).unwrap();
        assert!(probe.check(slot, &manifest).unwrap());

        // Simulate a crash/restart before activation.
        drop(manager);
        manager = FileSlotManager::new(&root).unwrap();
        assert_eq!(
            manager
                .active_release()
                .unwrap()
                .map(|r| (r.release_id, r.counter)),
            expected_active
        );
        manager.activate(slot, &manifest).unwrap();
        expected_active = Some((manifest.release_id.clone(), manifest.counter));

        // Simulate crash/restart after activation, then roll back periodically.
        drop(manager);
        manager = FileSlotManager::new(&root).unwrap();
        assert_eq!(
            manager
                .active_release()
                .unwrap()
                .map(|r| (r.release_id, r.counter)),
            expected_active
        );
        if cycle.is_multiple_of(7) {
            if let Some((old_slot, old_manifest)) = previous.clone() {
                manager.rollback().unwrap();
                let restored = manager.active_release().unwrap().unwrap();
                assert_eq!(restored.release_id, old_manifest.release_id);
                assert!(probe.check(old_slot, &old_manifest).unwrap());
                // Re-activate the new release so the next cycle starts current.
                manager.activate(slot, &manifest).unwrap();
                expected_active = Some((manifest.release_id.clone(), manifest.counter));
            }
        }
        previous = Some((slot, manifest));
    }
    assert_eq!(expected_active.unwrap().1, 48);
    assert!(manager.active_release().unwrap().is_some());
    std::fs::remove_dir_all(dir).unwrap();
}
