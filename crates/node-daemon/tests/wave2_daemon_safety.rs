// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Wave-2 daemon safety tests: emergency-stop journal durability, mutating RPC
//! latch, journal-before-host apply, diagnostics redaction, support-bundle
//! names, and CLI doctor repair locking.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::assert_is_empty,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon safety fixtures"
)]

extern crate alloc;

use alloc::string::String;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::PathBuf;
use std::process::Command;

use net_api::{
    ApplyConfigRequest, EmergencyStopRequest, GetDiagnosticsRequest, GetOperationRequest,
    PrepareSupportBundleRequest, WorkloadActionRequest,
};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, FileJournal, HostNetwork, HostNetworkSnapshot, InstanceLock,
    JournalStore, MemoryJournal, MockHostNetwork, NetworkIntent, NodeRole,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-wave2-{}-{seq}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &PathBuf) {
    let _removed = std::fs::remove_dir_all(dir);
}

struct ScriptedHost {
    inner: MockHostNetwork,
    fail_apply: bool,
    fail_restore_firewall: bool,
}

impl ScriptedHost {
    const fn new(inner: MockHostNetwork) -> Self {
        Self {
            inner,
            fail_apply: false,
            fail_restore_firewall: false,
        }
    }
}

impl HostNetwork for ScriptedHost {
    fn apply_network_state(&mut self, intent: &NetworkIntent) -> Result<(), DaemonError> {
        if self.fail_apply {
            return Err(DaemonError::Io(String::from("scripted host apply failed")));
        }
        self.inner.apply_network_state(intent)
    }

    fn snapshot(&self) -> Result<HostNetworkSnapshot, DaemonError> {
        self.inner.snapshot()
    }

    fn abort_transfers(&mut self) -> Result<(), String> {
        self.inner.abort_transfers()
    }

    fn teardown_tunnels(&mut self) -> Result<(), String> {
        self.inner.teardown_tunnels()
    }

    fn unannounce(&mut self) -> Result<(), String> {
        self.inner.unannounce()
    }

    fn restore_host_routing(&mut self) -> Result<(), String> {
        self.inner.restore_host_routing()
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        self.inner.restore_resolver()
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        if self.fail_restore_firewall {
            return Err(String::from("scripted firewall restore failed"));
        }
        self.inner.restore_firewall()
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        self.inner.clear_transmit_queue()
    }
}

fn start_with_journal(host: Box<dyn HostNetwork>, journal: Box<dyn JournalStore>) -> Daemon {
    Daemon::start(
        DaemonConfig::new(NodeRole::HeadlessRelay, host, journal).with_signing_seed([7_u8; 32]),
    )
    .unwrap()
}

fn vpn_toml() -> String {
    String::from(
        "[vpn]\nenabled = true\nroutes = [\"10.1.0.0/16\"]\ndns_mode = \"remote\"\nkill_switch = true\n",
    )
}

#[test]
fn emergency_stop_journals_empty_intent_and_blocks_mutating_rpcs() {
    let dir = temp_dir("estop-journal");
    let journal_path = dir.join("network-journal.json");
    let host = MockHostNetwork::new();
    let daemon = start_with_journal(
        Box::new(host.clone()),
        Box::new(FileJournal::new(&journal_path)),
    );
    daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: vpn_toml(),
            idempotency_key: String::from("apply-vpn"),
        })
        .unwrap();
    let response = daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from("leak Bearer launch-secret"),
            idempotency_key: String::from("em-journal"),
        })
        .unwrap();
    assert!(response.completed);
    let operation = daemon
        .api()
        .get_operation(GetOperationRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            operation_id: String::from("emergency-2"),
        })
        .unwrap();
    assert_eq!(operation.operation.unwrap().state, "completed");

    let journal = FileJournal::new(&journal_path);
    let entry = journal.read().unwrap().unwrap();
    assert!(entry.intent.routes.is_empty());
    assert!(!entry.intent.firewall_enabled);
    assert_eq!(entry.generation, 1);
    let persisted = entry.config.unwrap();
    assert!(!persisted.vpn.enabled);
    assert!(!persisted.vpn.kill_switch);
    assert!(!daemon.state().config().unwrap().vpn.enabled);

    assert!(
        daemon
            .api()
            .apply_config(ApplyConfigRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                expected_generation: 1,
                desired_toml: vpn_toml(),
                idempotency_key: String::from("apply-after-stop"),
            })
            .is_err()
    );
    assert!(
        daemon
            .api()
            .workload_action(WorkloadActionRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                workload_id: String::from("relay-core"),
                action: String::from("start"),
                idempotency_key: String::from("start-after-stop"),
            })
            .is_err()
    );

    let diagnostics = daemon
        .api()
        .get_diagnostics(GetDiagnosticsRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    let joined = diagnostics
        .logs
        .iter()
        .map(|line| line.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!joined.contains("launch-secret"));

    drop(daemon);
    let host2 = MockHostNetwork::new();
    host2.inject_orphan_route("10.1.0.0/16").unwrap();
    let restarted = start_with_journal(
        Box::new(host2.clone()),
        Box::new(FileJournal::new(&journal_path)),
    );
    let restored = host2.snapshot_state().unwrap();
    assert!(restored.routes.is_empty());
    assert!(!restored.firewall_enabled);
    assert!(!restarted.state().config().unwrap().vpn.enabled);
    let repaired = node_daemon::Doctor::repair(&mut host2.clone(), &journal).unwrap();
    assert!(repaired.healthy);
    let after_repair = host2.snapshot_state().unwrap();
    assert!(after_repair.routes.is_empty());
    assert!(!after_repair.firewall_enabled);
    cleanup(&dir);
}

#[test]
fn apply_config_writes_journal_before_host_and_restores_on_host_failure() {
    let journal = MemoryJournal::new();
    let host = MockHostNetwork::new();
    let daemon = start_with_journal(Box::new(host.clone()), Box::new(journal.clone()));
    daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: vpn_toml(),
            idempotency_key: String::from("apply-ok"),
        })
        .unwrap();
    let before = journal.read().unwrap().unwrap();
    assert_eq!(before.generation, 1);
    drop(daemon);

    let mut failing = ScriptedHost::new(host.clone());
    failing.fail_apply = true;
    let daemon = start_with_journal(Box::new(failing), Box::new(journal.clone()));
    let failed = daemon.api().apply_config(ApplyConfigRequest {
        session_chain: daemon.credentials().admin_chain.clone(),
        expected_generation: 1,
        desired_toml: String::from(
            "[vpn]\nenabled = true\nroutes = [\"10.2.0.0/16\"]\ndns_mode = \"remote\"\nkill_switch = true\n",
        ),
        idempotency_key: String::from("apply-fail"),
    });
    assert!(failed.is_err());
    let after = journal.read().unwrap().unwrap();
    assert_eq!(after.generation, 1);
    assert_eq!(after.intent.routes, before.intent.routes);
}

#[test]
fn incomplete_emergency_stop_marks_operation_failed() {
    let host = MockHostNetwork::new();
    let mut scripted = ScriptedHost::new(host);
    scripted.fail_restore_firewall = true;
    let daemon = start_with_journal(Box::new(scripted), Box::new(MemoryJournal::new()));
    let response = daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from("partial"),
            idempotency_key: String::from("em-fail"),
        })
        .unwrap();
    assert!(!response.completed);
    let operation = daemon
        .api()
        .get_operation(GetOperationRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            operation_id: String::from("emergency-1"),
        })
        .unwrap();
    assert_eq!(operation.operation.unwrap().state, "failed");
}

#[test]
fn support_bundle_artifact_names_match_payloads() {
    let daemon = start_with_journal(
        Box::new(MockHostNetwork::new()),
        Box::new(MemoryJournal::new()),
    );
    let preview = daemon
        .api()
        .prepare_support_bundle(PrepareSupportBundleRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    assert!(
        preview
            .artifact_names
            .contains(&String::from("diagnostics.json"))
    );
    assert!(
        preview
            .artifact_names
            .contains(&String::from("service.json"))
    );
    assert!(
        preview
            .artifact_names
            .contains(&String::from("workloads.json"))
    );
    assert!(
        !preview
            .artifact_names
            .contains(&String::from("supervisor.json"))
    );
}

#[test]
fn doctor_repair_refuses_to_race_a_live_instance_lock() {
    let dir = temp_dir("doctor-lock");
    let lock = InstanceLock::acquire(dir.join("netd.lock")).unwrap();
    let blocked = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--doctor")
        .arg("--repair")
        .arg("--state-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(!blocked.status.success());
    let stderr = String::from_utf8_lossy(&blocked.stderr);
    assert!(
        stderr.contains("another netd instance is running"),
        "stderr: {stderr}"
    );
    drop(lock);
    let repaired = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--doctor")
        .arg("--repair")
        .arg("--state-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        repaired.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&repaired.stderr)
    );
    cleanup(&dir);
}
