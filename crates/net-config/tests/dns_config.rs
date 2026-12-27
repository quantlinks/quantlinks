// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! DNS stub configuration tests: defaults, bounds, patch planning, and
//! restart-required classification.
#![allow(
    clippy::field_reassign_with_default,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic DNS config fixtures"
)]

use net_config::{
    ChangeClass, ConfigDocument, ConfigPatch, ConfigPlanner, ConfigResolver, DnsPatch,
};

#[test]
fn dns_defaults_roundtrip_validation_and_patch_plan() {
    let defaults = ConfigDocument::defaults();
    defaults.validate().unwrap();
    assert!(!defaults.dns.stub_enabled);
    assert_eq!(defaults.dns.stub_listen, "127.0.0.1:5353");
    assert_eq!(defaults.dns.upstream, None);

    let parsed = ConfigDocument::from_toml(
        "[dns]\nstub_enabled = true\nstub_listen = \"127.0.0.1:5354\"\nupstream = \"9.9.9.9:53\"\n",
    )
    .unwrap();
    assert!(parsed.dns.stub_enabled);
    assert_eq!(parsed.dns.stub_listen, "127.0.0.1:5354");
    assert_eq!(parsed.dns.upstream.as_deref(), Some("9.9.9.9:53"));
    assert_eq!(
        ConfigDocument::from_toml(&parsed.to_toml().unwrap()).unwrap(),
        parsed
    );
    for bad in [
        "[dns]\nstub_listen = \"\"\n",
        "[dns]\nupstream = \"\"\n",
        "[dns]\nunknown_key = 1\n",
    ] {
        assert!(ConfigDocument::from_toml(bad).is_err(), "{bad:?}");
    }

    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();
    let mut patch = ConfigPatch::default();
    patch.dns = Some(DnsPatch {
        stub_enabled: Some(true),
        stub_listen: Some(String::from("127.0.0.1:5355")),
        upstream: Some(String::from("1.1.1.1:53")),
    });
    let desired = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .with_user_patch(patch)
        .resolve()
        .unwrap();
    let plan = ConfigPlanner::plan(&current, &desired, 1, 1).unwrap();
    assert!(plan.blast_radius.dns_changed);
    assert!(plan.blast_radius.restart_required);
    assert!(
        plan.changes
            .iter()
            .any(|change| change.class == ChangeClass::Dns && change.key == "dns.stub_enabled")
    );
}

#[test]
fn telemetry_and_network_interfaces_changes_require_restart() {
    let current = ConfigResolver::new(ConfigDocument::defaults())
        .unwrap()
        .resolve()
        .unwrap();

    let mut telemetry_doc = ConfigDocument::defaults();
    telemetry_doc.telemetry.ingest_window_ms = 60_000;
    telemetry_doc.validate().unwrap();
    let telemetry = ConfigResolver::new(telemetry_doc)
        .unwrap()
        .resolve()
        .unwrap();
    let telemetry_plan = ConfigPlanner::plan(&current, &telemetry, 1, 1).unwrap();
    assert!(telemetry_plan.blast_radius.restart_required);
    assert!(telemetry_plan.changes.iter().any(|change| {
        change.class == ChangeClass::Telemetry && change.key == "telemetry.ingest_window_ms"
    }));

    let mut interface_doc = ConfigDocument::defaults();
    interface_doc
        .network
        .interfaces
        .push(net_config::MeshInterfaceConfig {
            name: String::from("mesh-extra"),
            kind: net_config::MeshInterfaceKindConfig::Udp,
            role: net_config::MeshInterfaceRoleConfig::Local,
            enabled: false,
            mtu: 255,
            device: None,
            baud: 115_200,
        });
    interface_doc.validate().unwrap();
    let interfaces = ConfigResolver::new(interface_doc)
        .unwrap()
        .resolve()
        .unwrap();
    let interface_plan = ConfigPlanner::plan(&current, &interfaces, 1, 1).unwrap();
    assert!(interface_plan.blast_radius.restart_required);
    assert!(
        interface_plan
            .changes
            .iter()
            .any(|change| change.key == "network.interfaces")
    );

    let mut enabled = ConfigDocument::defaults();
    enabled
        .network
        .interfaces
        .push(net_config::MeshInterfaceConfig {
            enabled: true,
            ..net_config::MeshInterfaceConfig::default()
        });
    assert!(enabled.validate().is_err());
}

#[test]
fn telemetry_ingest_listen_requires_socket_address() {
    assert!(
        ConfigDocument::from_toml("[telemetry]\ningest_listen = \"localhost:4319\"\n").is_err()
    );
    assert!(ConfigDocument::from_toml("[telemetry]\ningest_listen = \"a:b:c\"\n").is_err());
    let parsed =
        ConfigDocument::from_toml("[telemetry]\ningest_listen = \"127.0.0.1:4319\"\n").unwrap();
    assert_eq!(parsed.telemetry.ingest_listen, "127.0.0.1:4319");
}
