// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 28 self-hostable role entrypoint and telemetry collector tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests launch shipped role binaries and loopback collector fixtures"
)]

use core::time::Duration;
use std::process::{Command, Stdio};
use std::thread;

use net_api::EmergencyStopRequest;
use net_obs::{CollectorConfig, HttpOtlpTransport, TelemetryCollector};
use node_daemon::{
    Daemon, DaemonConfig, MemoryJournal, MockHostNetwork, NodeRole, ObservabilityBridge,
    SelfHostRole, check_role_surfaces, default_observability_pipeline, observability_config_otlp,
    role_table,
};
use serde_json::Value;

const fn roles() -> [SelfHostRole; 8] {
    SelfHostRole::all()
}

#[test]
fn every_self_hostable_role_has_entrypoint_asset_and_surface_guard() {
    let table = role_table();
    assert_eq!(table.len(), roles().len());
    for role in roles() {
        assert_ne!(role.entrypoint(), "");
        assert_ne!(role.service_asset(), "");
        check_role_surfaces(role).unwrap();
    }
    assert_eq!(SelfHostRole::parse("relay").unwrap(), SelfHostRole::Relay);
    assert_eq!(SelfHostRole::parse("dht").unwrap(), SelfHostRole::Bootstrap);
    assert_eq!(
        SelfHostRole::parse("custody").unwrap(),
        SelfHostRole::Propagation
    );
    assert!(SelfHostRole::parse("unknown").is_err());
    assert_eq!(
        SelfHostRole::Propagation.node_role(),
        Some(NodeRole::FieldRelay)
    );
    assert_eq!(SelfHostRole::Gateway.node_role(), Some(NodeRole::Desktop));
}

#[test]
fn role_binaries_help_and_zero_account_smoke() {
    let binaries = [
        (
            env!("CARGO_BIN_EXE_quantlinks-transport"),
            "transport",
            NodeRole::HeadlessRelay,
        ),
        (
            env!("CARGO_BIN_EXE_quantlinks-relay"),
            "relay",
            NodeRole::HeadlessRelay,
        ),
        (
            env!("CARGO_BIN_EXE_quantlinks-bootstrap"),
            "bootstrap",
            NodeRole::HeadlessRelay,
        ),
        (
            env!("CARGO_BIN_EXE_quantlinks-gateway"),
            "gateway",
            NodeRole::Desktop,
        ),
        (
            env!("CARGO_BIN_EXE_quantlinks-propagation"),
            "propagation",
            NodeRole::FieldRelay,
        ),
        (
            env!("CARGO_BIN_EXE_quantlinks-identity"),
            "identity",
            NodeRole::Desktop,
        ),
    ];
    for (binary, role_key, node_role) in binaries {
        let help = Command::new(binary).arg("--help").output().unwrap();
        assert!(help.status.success(), "{role_key} --help failed");
        let help_text = String::from_utf8_lossy(&help.stdout);
        assert!(help_text.contains("Usage: quantlinks-"), "{help_text}");
        let smoke = Command::new(binary).arg("--smoke").output().unwrap();
        assert!(
            smoke.status.success(),
            "{role_key} --smoke failed: {}",
            String::from_utf8_lossy(&smoke.stderr)
        );
        let value: Value = serde_json::from_slice(&smoke.stdout).unwrap();
        assert_eq!(value["role"], role_key);
        assert_eq!(value["status"], "ready");
        assert_eq!(value["entrypoint"], format!("quantlinks-{role_key}"));
        if role_key == "identity" {
            assert_eq!(value["role"], "identity");
        } else if role_key == "propagation" {
            assert_eq!(value["node_role"], NodeRole::FieldRelay.key());
            let workloads = value["workloads"].as_array().unwrap();
            assert!(workloads.iter().any(|item| item == "dtn-custody"));
            assert!(!workloads.iter().any(|item| item == "plugin-host"));
        } else if role_key == "gateway" {
            assert_eq!(value["node_role"], NodeRole::Desktop.key());
            assert!(value["gateway_addr"].as_str().is_some());
            assert!(
                value["workloads"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item == "site-gateway")
            );
        } else {
            assert_eq!(value["node_role"], node_role.key());
            assert!(
                value["workloads"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item == "control-plane")
            );
        }
    }
}

#[cfg(unix)]
#[test]
fn role_binary_listens_on_node_role_endpoint_for_netctl_clients() {
    let dir = std::env::temp_dir().join(format!("quantlinks-role-endpoint-{}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let session = dir.join("relay-session.json");
    let log_path = dir.join("relay.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let log_err = log.try_clone().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_quantlinks-relay"))
        .arg("--state-dir")
        .arg(&dir)
        .arg("--session-file")
        .arg(&session)
        .stdout(Stdio::from(log))
        .stderr(Stdio::from(log_err))
        .spawn()
        .unwrap();
    let expected = dir.join("netd-headless-relay.sock");
    let mut found = false;
    let mut exit_status = None;
    for _ in 0..1200 {
        if expected.exists() && session.exists() {
            found = true;
            break;
        }
        if let Some(status) = child.try_wait().unwrap() {
            exit_status = Some(status);
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }
    let _killed = child.kill();
    let _waited = child.wait();
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    let _removed = std::fs::remove_dir_all(&dir);
    assert!(
        found,
        "relay binary must bind netd-headless-relay.sock so netctl --role headless-relay can connect (exit_status={exit_status:?}); log:\n{log_text}"
    );
}

#[test]
fn daemon_opt_in_otlp_export_reaches_reference_collector_redacted() {
    let collector =
        TelemetryCollector::bind("127.0.0.1:0".parse().unwrap(), CollectorConfig::default())
            .unwrap();
    let addr = collector.local_addr().unwrap();
    let endpoint = format!("http://{addr}/v1/otlp");
    let serving = collector.clone();
    let server = thread::spawn(move || serving.serve_n(2).unwrap());

    let config = observability_config_otlp(&endpoint).unwrap();
    let pipeline = default_observability_pipeline(config).unwrap();
    let transport = HttpOtlpTransport::new(2_000).unwrap();
    let bridge = ObservabilityBridge::with_transport(pipeline, Box::new(transport));
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_observability(Box::new(bridge))
        .with_signing_seed([28_u8; 32]),
    )
    .unwrap();
    let secret = "Bearer supersecretvalue123456";
    let response = daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from(secret),
            idempotency_key: String::from("phase28-otlp"),
        })
        .unwrap();
    assert!(response.completed);
    server.join().unwrap();
    let received = collector.received();
    assert_eq!(received.len(), 2);
    let combined = received
        .iter()
        .map(|item| String::from_utf8_lossy(&item.payload).into_owned())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(combined.contains("quantlinks.node"));
    assert!(combined.contains("headless-relay"), "{combined}");
    assert!(combined.contains("\"level\":\"warn\""));
    assert!(!combined.contains("supersecretvalue123456"));
    assert!(combined.contains("REDACTED"));
    assert_eq!(received[0].path, "/v1/otlp");
}
