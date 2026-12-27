// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Radio configuration schema validation, patch planning, and provenance tests.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::missing_docs_in_private_items,
    reason = "configuration tests assert deterministic schema, patch, and plan fixtures"
)]

use net_config::{
    ConfigDocument, ConfigPatch, ConfigPlanner, ConfigResolver, RadioConfig, RadioKind,
};

fn enabled_toml() -> String {
    String::from(
        r#"
version = 1

[radio]
enabled = true
kind = "kiss"
device = "/dev/ttyUSB0"
baud = 115200
mtu = 255
frequency_hz = 915000000
bandwidth_khz = 125
spreading_factor = 9
coding_rate = 5
tx_power_dbm = 14
"#,
    )
}

#[test]
fn radio_schema_defaults_and_validation() {
    let defaults = ConfigDocument::defaults();
    assert!(!defaults.radio.enabled);
    assert_eq!(defaults.radio.kind, RadioKind::Rnode);
    assert_eq!(defaults.radio.baud, 115_200);
    assert_eq!(defaults.radio.mtu, 255);
    assert_eq!(RadioKind::Rnode.key(), "rnode");
    assert_eq!(RadioKind::Kiss.key(), "kiss");

    let document = ConfigDocument::from_toml(&enabled_toml()).unwrap();
    assert!(document.radio.enabled);
    assert_eq!(document.radio.kind, RadioKind::Kiss);
    assert_eq!(document.radio.device.as_deref(), Some("/dev/ttyUSB0"));
    let toml = document.to_toml().unwrap();
    assert!(toml.contains("frequency_hz = 915000000"));

    assert!(ConfigDocument::from_toml("[radio]\nenabled = true\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\nbaud = 0\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\nmtu = 256\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\nspreading_factor = 6\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\ncoding_rate = 9\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\ntx_power_dbm = 40\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\ndevice = \"bad\\npath\"\n").is_err());
    assert!(ConfigDocument::from_toml("[radio]\nunknown_key = 1\n").is_err());
}

#[test]
fn radio_patch_plan_and_provenance() {
    let defaults = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let patch = ConfigPatch::from_toml(
        r#"
[radio]
enabled = true
kind = "rnode"
device = "/dev/cu.usbmodem1101"
frequency_hz = 868000000
bandwidth_khz = 125
spreading_factor = 9
coding_rate = 5
tx_power_dbm = 14
"#,
    )
    .unwrap();
    let mut document = ConfigDocument::defaults();
    let touched = patch.apply_to(&mut document).unwrap();
    assert!(touched.contains(&String::from("radio.enabled")));
    assert!(touched.contains(&String::from("radio.device")));
    assert_eq!(document.radio.frequency_hz, Some(868_000_000));
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch)
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&defaults, &desired, 0, 0).unwrap();
    assert!(plan.blast_radius.radio_changed);
    assert!(plan.blast_radius.restart_required);
    assert!(
        plan.changes
            .iter()
            .any(|change| change.key == "radio.frequency_hz")
    );
    let explained = desired.explain("radio.frequency_hz").unwrap().unwrap();
    assert_eq!(explained.value, "868000000");
}

#[test]
fn radio_config_default_serializes_disabled() {
    assert_eq!(RadioConfig::default().device, None);
    assert_eq!(RadioConfig::default().frequency_hz, None);
}
