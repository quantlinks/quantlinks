// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 real-file A/B slot, rollback, and health probe tests.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::bool_assert_comparison,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic file-slot update fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use std::path::PathBuf;

use net_update::{
    FileArtifactHealthProbe, FileSlotManager, HealthProbe, ReleaseManifest, SlotId, SlotManager,
    UpdateChannel,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p25-update-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha384(bytes: &[u8]) -> Vec<u8> {
    net_crypto::hash::sha384(bytes).unwrap().to_vec()
}

#[test]
fn file_slot_manager_writes_activates_persists_and_rolls_back_real_files() {
    let dir = temp_dir("slots");
    let mut manager = FileSlotManager::new(&dir).unwrap();
    assert!(manager.active_release().unwrap().is_none());
    let mut probe = FileArtifactHealthProbe::new(&dir);

    let artifact_one = vec![0x11_u8; 4_096];
    let manifest_one = ReleaseManifest::new_full(
        "v1.0.0",
        1,
        UpdateChannel::Stable,
        sha384(&artifact_one),
        None,
    )
    .unwrap();
    assert!(!probe.check(SlotId::B, &manifest_one).unwrap());
    let slot = manager
        .write_inactive(&manifest_one, &artifact_one)
        .unwrap();
    assert_eq!(slot, SlotId::B);
    assert_eq!(
        std::fs::read(manager.artifact_path(SlotId::B)).unwrap(),
        artifact_one
    );
    assert!(probe.check(SlotId::B, &manifest_one).unwrap());
    assert!(!manager.artifact_path(SlotId::A).exists());

    manager.activate(SlotId::B, &manifest_one).unwrap();
    assert_eq!(
        manager.active_release().unwrap().unwrap().release_id,
        "v1.0.0"
    );

    // Reopen from disk and continue A/B staging.
    drop(manager);
    let mut manager = FileSlotManager::new(&dir).unwrap();
    assert_eq!(manager.active_release().unwrap().unwrap().counter, 1);
    let artifact_two = vec![0x22_u8; 2_000];
    let manifest_two = ReleaseManifest::new_full(
        "v2.0.0",
        2,
        UpdateChannel::Stable,
        sha384(&artifact_two),
        None,
    )
    .unwrap();
    let slot_two = manager
        .write_inactive(&manifest_two, &artifact_two)
        .unwrap();
    assert_eq!(slot_two, SlotId::A);
    manager.activate(SlotId::A, &manifest_two).unwrap();
    assert_eq!(
        manager.active_release().unwrap().unwrap().release_id,
        "v2.0.0"
    );
    assert!(probe.check(SlotId::A, &manifest_two).unwrap());

    manager.rollback().unwrap();
    let restored = manager.active_release().unwrap().unwrap();
    assert_eq!(restored.release_id, "v1.0.0");
    assert_eq!(restored.slot, SlotId::B);

    // Invalid manifests/activation are rejected without touching files.
    let empty = vec![];
    assert!(manager.write_inactive(&manifest_one, &empty).is_err());
    assert!(manager.activate(SlotId::B, &manifest_one).is_ok());
    assert!(FileSlotManager::new("").is_err());
    let stale = String::from("stale");
    std::fs::write(dir.join("state.json"), stale).unwrap();
    assert!(FileSlotManager::new(&dir).is_err());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn update_engine_uses_real_slots_counter_and_health_probe_with_replay_rejection() {
    use net_crypto::{SignatureKeyPair, XmssSha256H10KeyPair, identity_from_seed};
    use net_update::{
        ApplyOutcome, FileCounterStore, ReleaseTrustRoot, SignedReleaseManifest, StatefulScheme,
        StatefulSignature, UpdateChannel, UpdateEngine, sign_manifest_ml_dsa,
    };

    fn signed(
        manifest: ReleaseManifest,
        ml_key: &SignatureKeyPair,
        xmss: &mut XmssSha256H10KeyPair,
    ) -> SignedReleaseManifest {
        let ml = sign_manifest_ml_dsa(&manifest, ml_key).unwrap();
        let payload = manifest.signing_bytes().unwrap();
        let detached = xmss.sign_detached(&payload).unwrap();
        SignedReleaseManifest::new(
            manifest,
            ml,
            StatefulSignature::new(StatefulScheme::XmssSha256H10, detached),
        )
    }

    let dir = temp_dir("engine");
    let slot_root = dir.join("slots");
    let counter_path = dir.join("outside-install").join("counter.json");
    let ml_key = identity_from_seed(&[41_u8; 32]).unwrap();
    let mut xmss = XmssSha256H10KeyPair::from_seed(&[42_u8; 96]).unwrap();
    let root = ReleaseTrustRoot::new(
        ml_key.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .unwrap();
    let state_key = identity_from_seed(&[43_u8; 32]).unwrap();
    let mut engine = UpdateEngine::new(
        root.clone(),
        UpdateChannel::Stable,
        Box::new(FileSlotManager::new(&slot_root).unwrap()),
        Box::new(FileArtifactHealthProbe::new(&slot_root)),
        Box::new(FileCounterStore::new(&counter_path)),
        state_key,
    );

    let artifact_one = vec![0x31_u8; 512];
    let manifest_one = ReleaseManifest::new_full(
        "v1.0.0",
        1,
        UpdateChannel::Stable,
        sha384(&artifact_one),
        None,
    )
    .unwrap();
    let signed_one = signed(manifest_one, &ml_key, &mut xmss);
    let outcome = engine.apply(&signed_one, &artifact_one).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Activated { .. }));
    assert!(counter_path.is_file());
    assert!(slot_root.join("slot-b/artifact.bin").is_file());

    let artifact_two = vec![0x32_u8; 768];
    let manifest_two = ReleaseManifest::new_full(
        "v2.0.0",
        2,
        UpdateChannel::Stable,
        sha384(&artifact_two),
        None,
    )
    .unwrap();
    let signed_two = signed(manifest_two, &ml_key, &mut xmss);
    let outcome = engine.apply(&signed_two, &artifact_two).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Activated { .. }));
    assert!(slot_root.join("slot-a/artifact.bin").is_file());
    assert_eq!(engine.stored_counter().unwrap(), 2);

    // A fresh engine over the same files sees the persisted slot/counter state
    // and rejects replay of the older valid signed release.
    let reopened = UpdateEngine::new(
        root,
        UpdateChannel::Stable,
        Box::new(FileSlotManager::new(&slot_root).unwrap()),
        Box::new(FileArtifactHealthProbe::new(&slot_root)),
        Box::new(FileCounterStore::new(&counter_path)),
        identity_from_seed(&[43_u8; 32]).unwrap(),
    );
    assert_eq!(reopened.stored_counter().unwrap(), 2);
    assert_eq!(
        reopened.plan(&signed_one).unwrap_err(),
        net_update::UpdateError::RollbackRejected {
            proposed: 1,
            stored: 2
        }
    );
    assert_eq!(
        reopened.plan(&signed_two).unwrap_err(),
        net_update::UpdateError::RollbackRejected {
            proposed: 2,
            stored: 2
        }
    );
    std::fs::remove_dir_all(dir).unwrap();
}
