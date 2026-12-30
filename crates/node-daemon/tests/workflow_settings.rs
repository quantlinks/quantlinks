// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Settings, presets, setup, and profile workflow tests.
#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::arbitrary_source_item_ordering,
    clippy::integer_division_remainder_used,
    clippy::too_many_lines,
    clippy::similar_names,
    reason = "integration tests drive live daemons"
)]

mod workflow_support;

use std::path::PathBuf;

use net_api::ApiStateSource;
use net_config::{ConfigDocument, PresetName, RoutingProfileName};
use net_policy::{FeaturePolicy, PolicyBundle, SignedPolicyBundle, SpectrumPolicy};
use node_daemon::{Daemon, DaemonConfig, FileJournal, MockHostNetwork, NodeRole};
use serde_json::{Value, json};
use workflow_support::Net;

/// A daemon whose configuration journal survives restarts.
struct Fixture {
    dir: PathBuf,
    daemon: Option<Daemon>,
    config: ConfigDocument,
    bundles: Vec<SignedPolicyBundle>,
}

impl Fixture {
    fn new(tag: &str) -> Self {
        Self::with(tag, ConfigDocument::defaults(), Vec::new())
    }

    fn with(tag: &str, config: ConfigDocument, bundles: Vec<SignedPolicyBundle>) -> Self {
        let dir = std::env::temp_dir().join(format!("ql-settings-{}-{tag}", std::process::id()));
        drop(std::fs::remove_dir_all(&dir));
        std::fs::create_dir_all(&dir).unwrap();
        let mut fixture = Self {
            dir,
            daemon: None,
            config,
            bundles,
        };
        fixture.start();
        fixture
    }

    fn start(&mut self) {
        let config = DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(FileJournal::new(self.dir.join("journal.json"))),
        )
        .with_document(self.config.clone())
        .with_policy_bundles(self.bundles.clone())
        .with_state_dir(&self.dir)
        .with_development_gates(true);
        self.daemon = Some(Daemon::start(config).unwrap());
    }

    fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            drop(daemon.state().shutdown_all());
        }
    }

    fn restart(&mut self) {
        self.stop();
        self.start();
    }

    fn daemon(&self) -> &Daemon {
        self.daemon.as_ref().unwrap()
    }

    fn try_call(&self, op: &str, args: Value) -> Result<Value, String> {
        self.daemon()
            .state()
            .workflow(&format!("settings.{op}"), args, &[])
            .map(|(value, _)| value)
            .map_err(|e| e.to_string())
    }

    #[track_caller]
    fn call(&self, op: &str, args: Value) -> Value {
        self.try_call(op, args)
            .unwrap_or_else(|e| panic!("{op}: {e}"))
    }

    fn set(&self, key: &str, value: Value) -> Value {
        self.call("set", json!({ "key": key, "value": value }))
    }

    fn get(&self) -> Value {
        self.call("get", json!({}))
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        self.stop();
        drop(std::fs::remove_dir_all(&self.dir));
    }
}

fn sign(bundle: PolicyBundle) -> SignedPolicyBundle {
    let key = net_crypto::identity_from_seed(&[9_u8; 32]).unwrap();
    SignedPolicyBundle::sign(bundle, &key).unwrap()
}

fn find<'a>(list: &'a Value, field: &str, id: &str) -> &'a Value {
    list.as_array()
        .unwrap()
        .iter()
        .find(|e| e[field] == id)
        .unwrap()
}

fn free_port() -> u16 {
    std::net::UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

#[test]
fn typed_settings_set_clear_and_batch() {
    let f = Fixture::new("typed");
    let out = f.set("node.display_name", json!("alpha"));
    assert_eq!(out["values"]["node.display_name"], "alpha");
    assert_eq!(out["generation"], 1);
    assert_eq!(out["changes"][0]["apply"], "live");
    assert_eq!(
        f.set("node.display_name", Value::Null)["values"]["node.display_name"],
        Value::Null
    );

    let exit = "ab".repeat(16);
    let out = f.call(
        "set_many",
        json!({ "changes": {
        "vpn.enabled": true, "vpn.kill_switch": true, "vpn.exit_node": exit,
        "vpn.routes": [" 10.0.0.0/8 "], "vpn.dns_mode": "remote" } }),
    );
    assert_eq!(out["values"]["vpn.routes"], json!(["10.0.0.0/8"]));
    assert_eq!(out["effective"]["host"]["kill_switch_armed"], true);
    let out = f.call(
        "set_many",
        json!({ "changes": { "vpn.exit_node": null, "vpn.routes": null } }),
    );
    assert_eq!(out["values"]["vpn.exit_node"], "");
    assert_eq!(out["values"]["vpn.routes"], json!([]));

    // A failing batch changes nothing.
    let before = f.get()["generation"].clone();
    assert!(
        f.try_call(
            "set_many",
            json!({ "changes": { "network.max_peers": 5, "routing.max_hop_count": 99 } })
        )
        .is_err()
    );
    assert_eq!(f.get()["generation"], before);
    assert_eq!(
        f.call("get", json!({ "key": "network.max_peers" }))["value"],
        64
    );

    for (key, value) in [
        ("node.role", json!("ci")),
        ("vpn.nope", json!(true)),
        ("vpn.enabled", json!("yes")),
        ("vpn.routes", json!(["0.0.0.0/0"])),
        ("routing.default_profile", json!("garlic-mixnet")),
    ] {
        assert!(
            f.try_call("set", json!({ "key": key, "value": value }))
                .is_err(),
            "{key}"
        );
    }
    assert!(f.try_call("set", json!({ "key": "vpn.enabled" })).is_err());
    assert!(
        f.try_call(
            "set",
            json!({ "key": "network.max_peers", "value": 3, "expected_generation": 0 })
        )
        .is_err()
    );

    // Coupled routing switches move together.
    assert_eq!(
        f.set("routing.allow_garlic", json!(true))["values"]["routing.allow_relay"],
        true
    );
    assert_eq!(
        f.set("routing.allow_relay", json!(false))["values"]["routing.allow_garlic"],
        false
    );

    let blocked = "cd".repeat(16);
    f.daemon()
        .state()
        .workflow("policy.block", json!({ "peer": blocked }), &[])
        .unwrap();
    assert!(
        f.try_call("set", json!({ "key": "vpn.exit_node", "value": blocked }))
            .is_err()
    );

    let preview = f.call("preview", json!({ "changes": { "network.max_peers": 0 } }));
    assert_eq!(preview["valid"], false);
    let preview = f.call("preview", json!({ "toml": "[network]\nmax_peers = 7" }));
    assert_eq!(preview["changes"][0]["new"], 7);
    assert_eq!(
        f.call("apply_toml", json!({ "toml": "[network]\nmax_peers = 7" }))["values"]["network.max_peers"],
        7
    );

    let list = f.call("list", json!({}));
    assert_eq!(
        find(&list["settings"], "key", "messaging.udp_bind")["apply"],
        "restart"
    );
    assert_eq!(
        find(&list["settings"], "key", "store_forward.max_entries")["apply"],
        "live"
    );
    assert_eq!(
        find(&list["settings"], "key", "routing.default_profile")["options"],
        json!(["direct-multipath"])
    );
    assert_eq!(list["limits"]["max_profile_description_bytes"], 160);

    // Read-only sessions may look but not change.
    let request = |op: &str| net_api::WorkflowCallRequest {
        session_chain: f.daemon().credentials().read_only_chain.clone(),
        operation: op.into(),
        args_json: "{}".into(),
        idempotency_key: "k".into(),
        ..Default::default()
    };
    assert!(
        f.daemon()
            .api()
            .workflow_call(request("settings.get"))
            .is_ok()
    );
    assert!(
        f.daemon()
            .api()
            .workflow_call(request("settings.setup"))
            .is_err()
    );
}

#[test]
fn presets_expand_and_report_availability() {
    let mut config = ConfigDocument::defaults();
    config.node.link_rate_bps = Some(10_000_000_000);
    config.media.video_enabled = true;
    let f = Fixture::with("presets", config, Vec::new());
    let list = f.call("presets.list", json!({}));
    let anon = find(&list["presets"], "id", "anonymous");
    assert_eq!(anon["available"], true);
    assert_eq!(
        anon["protects"],
        net_envelope::IntentPreset::Anonymous.protects()
    );
    assert_eq!(
        anon["exposes"],
        net_envelope::IntentPreset::Anonymous.exposes()
    );
    let field = find(&list["presets"], "id", "field");
    assert_eq!(field["available"], false);
    assert!(
        field["unavailable_reason"]
            .as_str()
            .unwrap()
            .contains("spectrum")
    );
    assert!(
        f.try_call("preset.apply", json!({ "preset": "field" }))
            .is_err()
    );

    let out = f.call("preset.apply", json!({ "preset": "anonymous" }));
    let v = &out["values"];
    assert_eq!(v["routing.default_profile"], "garlic-mixnet");
    assert_eq!(
        v["network.allowed_routing_profiles"],
        json!(["garlic-mixnet"])
    );
    assert_eq!(v["routing.allow_garlic"], true);
    assert_eq!(v["node.link_rate_bps"], Value::Null);
    assert_eq!(v["media.video_enabled"], false);
    assert_eq!(out["warnings"].as_array().unwrap().len(), 2);
    assert!(
        f.try_call(
            "set",
            json!({ "key": "routing.allow_relay", "value": false })
        )
        .is_err()
    );
    assert!(
        f.try_call(
            "set",
            json!({ "key": "media.video_enabled", "value": true })
        )
        .is_err()
    );

    // The raw apply path holds the same pairing.
    let state = f.daemon().state();
    let generation = state.generation().unwrap();
    assert!(
        state
            .apply_config(
                generation,
                "[routing]\ndefault_profile = \"direct-multipath\""
            )
            .is_err()
    );
    state
        .apply_config(generation, "[node]\npreset = \"lan-mesh\"")
        .unwrap();
    assert_eq!(
        state.config().unwrap().routing.default_profile,
        RoutingProfileName::CompactSpanningMesh
    );
}

#[test]
fn policy_and_legacy_configs() {
    let bundle = PolicyBundle {
        bundle_id: "limits".into(),
        constraint_class: Some("high-duty-cycle".into()),
        suite_floor: Some(1),
        features: Some(FeaturePolicy {
            disabled_features: Some(vec!["relay".into(), "plugins".into()]),
            ..FeaturePolicy::default()
        }),
        spectrum: Some(SpectrumPolicy {
            allowed_bands: Some(vec!["lorawan-us915".into()]),
            max_duty_cycle_permille: Some(100),
            max_dwell_time_ms: Some(400),
            max_tx_power_dbm: Some(20),
            lbt_required: Some(true),
            max_channel_width_khz: Some(125),
        }),
        ..PolicyBundle::default()
    };
    // What the old wizard wrote for an anonymous node.
    let mut config = ConfigDocument::defaults();
    config.node.preset = PresetName::PrivateBrowse;
    config
        .network
        .allowed_routing_profiles
        .push(RoutingProfileName::CompactSpanningMesh);
    let f = Fixture::with("policy", config, vec![sign(bundle)]);
    let view = f.get();
    assert_eq!(view["consistent"], false);
    assert_eq!(view["onboarding"]["source"], "existing");
    f.set("network.max_peers", json!(12));

    assert!(
        f.try_call("set", json!({ "key": "plugins.enabled", "value": true }))
            .is_err()
    );
    let list = f.call("presets.list", json!({}));
    assert_eq!(
        find(&list["presets"], "id", "anonymous")["available"],
        false
    );
    assert_eq!(
        find(&list["presets"], "id", "fast-transfer")["allow_relay"],
        false
    );
    let out = f.call("preset.apply", json!({ "preset": "fast-transfer" }));
    assert_eq!(out["consistent"], true);
    assert_eq!(out["values"]["routing.allow_relay"], false);

    assert!(
        f.try_call(
            "set_many",
            json!({ "changes": {
        "radio.enabled": true, "radio.device": "/dev/null", "radio.region_preset": "us915",
        "radio.tx_power_dbm": 25 } })
        )
        .is_err()
    );
    let out = f.call("setup", json!({ "network_mode": "constrained" }));
    assert_eq!(out["preset"], "field");
    assert_eq!(out["values"]["network.enable_dht"], false);
    assert!(
        f.try_call("set", json!({ "key": "vpn.enabled", "value": true }))
            .is_err()
    );
}

#[test]
fn setup_starts_from_current_and_records_completion() {
    let mut f = Fixture::new("setup");
    let view = f.call("setup.get", json!({}));
    assert_eq!(view["onboarding"]["needed"], true);
    assert_eq!(view["defaults"]["relay"], true);
    assert!(
        view["defaults"]["storage_location"]
            .as_str()
            .unwrap()
            .ends_with("dtn")
    );
    assert_eq!(
        find(&view["network_modes"], "id", "constrained")["available"],
        false
    );

    // An unrelated edit before setup does not count as onboarding.
    f.set("network.max_peers", json!(20));
    f.restart();
    assert_eq!(f.get()["onboarding"]["completed"], false);
    assert_eq!(
        f.call("setup.dismiss", json!({}))["onboarding"]["needed"],
        false
    );

    assert!(
        f.try_call("setup", json!({ "network_mode": "constrained" }))
            .is_err()
    );
    assert!(
        f.try_call("setup", json!({ "display_name": "x".repeat(65) }))
            .is_err()
    );
    assert_eq!(f.get()["onboarding"]["completed"], false);

    let preview = f.call("setup.preview", json!({ "network_mode": "lan" }));
    assert_eq!(preview["resolved"]["preset"], "lan-mesh");

    let exit = "ab".repeat(16);
    let out = f.call(
        "setup",
        json!({
        "display_name": "home", "network_mode": "internet", "discovery": false,
        "storage_location": view["defaults"]["storage_location"],
        "vpn": { "enabled": true, "routing_mode": "split", "exit_node": exit } }),
    );
    let v = &out["values"];
    assert_eq!(v["network.max_peers"], 20);
    assert_eq!(v["routing.allow_relay"], true);
    assert_eq!(v["network.enable_dht"], false);
    assert_eq!(v["store_forward.location"], Value::Null);
    assert_eq!(v["node.link_rate_bps"], Value::Null);
    assert_eq!(v["vpn.dns_mode"], "remote");
    assert_eq!(out["onboarding"]["source"], "setup");
    assert_eq!(out["profile"], "Guided setup");

    f.restart();
    assert_eq!(f.get()["onboarding"]["completed"], true);
    let view = f.call("setup.get", json!({}));
    assert_eq!(view["defaults"]["discovery"], false);
    // Echoing the defaults back changes nothing.
    let again = f.call("setup", view["defaults"].clone());
    assert_eq!(again["changes"], json!([]));
    let out = f.call("setup", json!({ "vpn": { "exit_node": null } }));
    assert_eq!(out["values"]["vpn.exit_node"], "");
    let saved = f.call("profiles.list", json!({}));
    assert!(
        !saved["profiles"][0]["toml"]
            .as_str()
            .unwrap()
            .contains(&exit)
    );
    let snapshot = f
        .daemon()
        .state()
        .workflow("system.snapshot", json!({}), &[])
        .unwrap()
        .0;
    assert_eq!(snapshot["settings"]["onboarding"]["completed"], true);
}

#[test]
fn configured_nodes_and_interrupted_setup() {
    let mut f = Fixture::new("existing");
    f.daemon()
        .state()
        .apply_config(0, "[network]\nmax_peers = 9")
        .unwrap();
    f.restart();
    assert_eq!(f.get()["onboarding"]["source"], "existing");
    f.stop();

    // A crash between the apply and the completion record.
    let config = {
        let mut c = ConfigDocument::defaults();
        c.network.max_peers = 9;
        c
    };
    let digest: String = net_crypto::hash::sha384(&serde_json::to_vec(&config).unwrap())
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    std::fs::create_dir_all(f.dir.join("workflows")).unwrap();
    let record = json!({ "onboarding": { "completed": false },
        "pending_setup": { "generation": 1, "digest": digest, "at_ms": 5 } });
    std::fs::write(f.dir.join("workflows/settings.json"), record.to_string()).unwrap();
    f.start();
    assert_eq!(f.get()["onboarding"]["source"], "setup");
}

#[test]
fn restart_settings_persist_and_recover() {
    let mut f = Fixture::new("restart");
    let bind = format!("127.0.0.1:{}", free_port());
    let out = f.set("messaging.udp_bind", json!(bind));
    assert_eq!(out["restart_required"], true);
    assert_eq!(out["values"]["messaging.udp_bind"], Value::Null);
    assert_eq!(out["pending"]["messaging.udp_bind"], bind.as_str());
    assert_eq!(
        f.call("get", json!({ "key": "messaging.udp_bind" }))["pending"],
        true
    );
    assert_eq!(
        f.call("restart.discard", json!({}))["restart_required"],
        false
    );

    assert!(
        f.try_call(
            "set",
            json!({ "key": "messaging.udp_bind", "value": "nope:port" })
        )
        .is_err()
    );
    assert!(
        f.try_call("set", json!({ "key": "radio.enabled", "value": true }))
            .is_err()
    );
    assert!(
        f.try_call(
            "set_many",
            json!({ "changes": {
        "telemetry.ingest_enabled": true, "telemetry.ingest_admin_token_file": "/missing/token" } })
        )
        .is_err()
    );
    // The raw path keeps refusing live transport edits.
    let state = f.daemon().state();
    assert!(
        state
            .apply_config(
                state.generation().unwrap(),
                "[messaging]\npoll_interval_ms = 50"
            )
            .is_err()
    );

    f.call(
        "set_many",
        json!({ "changes": { "messaging.udp_bind": bind, "dns.upstream": "127.0.0.1:53" } }),
    );
    f.restart();
    let view = f.get();
    assert_eq!(view["restart_required"], false);
    assert_eq!(view["values"]["messaging.udp_bind"], bind.as_str());
    assert_eq!(view["effective"]["udp_bound"], bind.as_str());

    // A port taken before the restart does not keep the node down.
    let taken = format!("127.0.0.1:{}", free_port());
    f.set("messaging.udp_bind", json!(taken));
    f.stop();
    let _hold = std::net::UdpSocket::bind(&taken).unwrap();
    f.start();
    let view = f.get();
    assert_eq!(view["values"]["messaging.udp_bind"], bind.as_str());
    assert_eq!(
        view["restart_failure"]["keys"],
        json!(["messaging.udp_bind"])
    );
}

#[test]
fn profiles_are_parsed_and_applied() {
    let net = Net::start("settings-profiles", 1);
    let node = &net[0];
    let long = "d".repeat(160);
    let out = node.call("settings.profile.save", json!({ "name": "Travel", "description": long,
        "toml": "[node]\npreset = \"anonymous\"\n[network]\nallowed_routing_profiles = [\n \"direct-multipath\",\n \"garlic-mixnet\",\n]\n" }));
    assert_eq!(out["profiles"][0]["valid"], true);
    for bad in [
        "node = { role = \"ci\" }",
        "[vpn]\nenabled = maybe",
        "secrets = {}",
    ] {
        assert!(
            node.try_call(
                "settings.profile.save",
                json!({ "name": "Bad", "toml": bad })
            )
            .is_err()
        );
    }
    assert!(
        node.try_call(
            "settings.profile.save",
            json!({ "name": "Bad", "description": "d".repeat(161) })
        )
        .is_err()
    );
    let out = node.call("settings.profile.apply", json!({ "name": "Travel" }));
    assert_eq!(
        out["values"]["network.allowed_routing_profiles"],
        json!(["garlic-mixnet"])
    );
    node.call("settings.profile.save", json!({ "name": "Now" }));
    node.call("settings.profile.delete", json!({ "name": "Travel" }));
    assert!(
        node.try_call("settings.profile.apply", json!({ "name": "Travel" }))
            .is_err()
    );
}
