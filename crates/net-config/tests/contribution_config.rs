// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Contribution configuration tests: traffic-shaping limits, storage
//! contribution bounds, patch planning, and effective-value provenance.
#![allow(
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic contribution config fixtures"
)]

use net_config::{
    ChangeClass, ConfigDocument, ConfigLayer, ConfigPatch, ConfigPlanner, ConfigResolver,
    ContributionPatch,
};

#[test]
fn contribution_defaults_schema_roundtrip_and_validation() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    assert_eq!(defaults.contribution.upload_limit_kbps, 0);
    assert_eq!(defaults.contribution.download_limit_kbps, 0);
    assert_eq!(defaults.contribution.storage_limit_mib, 0);

    let parsed = ConfigDocument::from_toml(
        "
[contribution]
upload_limit_kbps = 2500
download_limit_kbps = 5000
storage_limit_mib = 2048
",
    )
    .unwrap();
    assert_eq!(parsed.contribution.upload_limit_kbps, 2500);
    assert_eq!(parsed.contribution.download_limit_kbps, 5000);
    assert_eq!(parsed.contribution.storage_limit_mib, 2048);
    assert_eq!(
        ConfigDocument::from_toml(&parsed.to_toml().unwrap()).unwrap(),
        parsed
    );

    let schema = serde_json::to_value(ConfigDocument::json_schema()).unwrap();
    assert!(schema["properties"].get("contribution").is_some());
    assert_eq!(
        schema["$defs"]["ContributionConfig"]["properties"]["upload_limit_kbps"]["maximum"],
        10_000_000
    );
    for bad in [
        "[contribution]\nupload_limit_kbps = 10000001\n",
        "[contribution]\ndownload_limit_kbps = 10000001\n",
        "[contribution]\nstorage_limit_mib = 1048577\n",
        "[contribution]\nunknown_key = 1\n",
    ] {
        assert!(ConfigDocument::from_toml(bad).is_err(), "{bad:?}");
    }
}

#[test]
fn contribution_patch_plan_and_provenance() {
    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut patch = ConfigPatch::default();
    patch.contribution = Some(ContributionPatch {
        upload_limit_kbps: Some(1200),
        download_limit_kbps: Some(2400),
        storage_limit_mib: Some(512),
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch.clone())
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&current, &desired, 1, 1).unwrap();
    assert!(plan.blast_radius.contribution_changed);
    assert!(!plan.blast_radius.restart_required);
    assert!(plan.changes.iter().any(|change| {
        change.class == ChangeClass::Contribution && change.key == "contribution.storage_limit_mib"
    }));
    let entry = desired
        .explain("contribution.upload_limit_kbps")
        .unwrap()
        .unwrap();
    assert_eq!(entry.value, "1200");
    assert_eq!(entry.provenance[0].layer, ConfigLayer::CompiledDefaults);
    assert!(
        entry
            .provenance
            .iter()
            .any(|item| item.layer == ConfigLayer::UserConfiguration)
    );
    let mut doc = ConfigDocument::defaults();
    let touched = patch.apply_to(&mut doc).unwrap();
    assert!(touched.contains(&String::from("contribution.storage_limit_mib")));
    assert_eq!(doc.contribution, desired.document().contribution);
}
