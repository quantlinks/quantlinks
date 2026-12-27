// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 25 daemon runtime tests: platform host programming, durable config
//! journal reload, persisted identity backend, live API streaming, and
//! observability pipeline bridge.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::items_after_statements,
    clippy::manual_assert,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::type_complexity,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon runtime and platform-host fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use std::path::PathBuf;
use std::sync::Mutex;

use net_api::{ApplyConfigRequest, EventClass, EventStream, SubscribeRequest};
use net_config::{ConfigDocument, ConfigLayerPaths, DnsMode};
use net_keystore::{MemoryOsStore, SecretBytes, UnlockPolicy};
use net_obs::{
    ObsError, ObservabilityConfig, ObservabilityPipeline, OtlpTransport, QlogStore, QlogStoreConfig,
};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, FileJournal, HostNetwork, IdentityBackend, IdentityCustody,
    MemoryJournal, MockHostNetwork, NetworkIntent, NodeRole, ObservabilityBridge,
    ObservabilityEvent, ObservabilityHook, PlatformHostNetwork, PlatformHostOps,
    default_observability_pipeline,
};
use tokio_stream::StreamExt;

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p25-daemon-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default)]
struct RecordingOps {
    calls: Vec<String>,
}

impl PlatformHostOps for RecordingOps {
    fn add_route(&mut self, route: &str) -> Result<(), DaemonError> {
        self.calls.push(format!("add:{route}"));
        Ok(())
    }

    fn remove_route(&mut self, route: &str) -> Result<(), DaemonError> {
        self.calls.push(format!("remove:{route}"));
        Ok(())
    }

    fn apply_resolver(&mut self, mode: DnsMode) -> Result<(), DaemonError> {
        self.calls.push(format!("resolver:{mode:?}"));
        Ok(())
    }

    fn apply_firewall(&mut self, enabled: bool) -> Result<(), DaemonError> {
        self.calls.push(format!("firewall:{enabled}"));
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), DaemonError> {
        self.calls.push(String::from("clear_queue"));
        Ok(())
    }
}

struct SharedOps(Arc<Mutex<RecordingOps>>);

impl PlatformHostOps for SharedOps {
    fn add_route(&mut self, route: &str) -> Result<(), DaemonError> {
        self.0.lock().unwrap().add_route(route)
    }
    fn remove_route(&mut self, route: &str) -> Result<(), DaemonError> {
        self.0.lock().unwrap().remove_route(route)
    }
    fn apply_resolver(&mut self, mode: DnsMode) -> Result<(), DaemonError> {
        self.0.lock().unwrap().apply_resolver(mode)
    }
    fn apply_firewall(&mut self, enabled: bool) -> Result<(), DaemonError> {
        self.0.lock().unwrap().apply_firewall(enabled)
    }
    fn clear_transmit_queue(&mut self) -> Result<(), DaemonError> {
        self.0.lock().unwrap().clear_transmit_queue()
    }
}

#[test]
fn platform_host_network_programs_routes_resolver_firewall_and_emergency_restore() {
    let ops = Arc::new(Mutex::new(RecordingOps::default()));
    let mut host = PlatformHostNetwork::with_ops(Box::new(SharedOps(Arc::clone(&ops))));
    let mut doc = ConfigDocument::defaults();
    doc.vpn.enabled = true;
    doc.vpn.routes = vec![String::from("10.0.0.0/8"), String::from("fd00::/8")];
    doc.vpn.dns_mode = DnsMode::LocalSplit;
    doc.vpn.kill_switch = true;
    let intent = NetworkIntent::from_document(&doc);
    host.apply_network_state(&intent).unwrap();
    let snapshot = host.snapshot().unwrap();
    assert_eq!(snapshot.routes, intent.routes);
    assert_eq!(snapshot.resolver, DnsMode::LocalSplit);
    assert!(snapshot.firewall_enabled);
    assert_eq!(
        ops.lock().unwrap().calls,
        vec![
            String::from("add:10.0.0.0/8"),
            String::from("add:fd00::/8"),
            String::from("resolver:LocalSplit"),
            String::from("firewall:true")
        ]
    );

    // Differential update only removes/adds changed routes and firewall state.
    let mut next_doc = doc.clone();
    next_doc.vpn.routes = vec![String::from("10.0.0.0/8")];
    next_doc.vpn.kill_switch = false;
    let next = NetworkIntent::from_document(&next_doc);
    host.apply_network_state(&next).unwrap();
    assert_eq!(
        ops.lock().unwrap().calls[4..],
        [
            String::from("remove:fd00::/8"),
            String::from("firewall:false")
        ]
    );
    host.restore_host_routing().unwrap();
    assert_eq!(
        ops.lock().unwrap().calls.last().unwrap(),
        "remove:10.0.0.0/8"
    );
    host.seed_runtime_activity(2, &["tun0"], 3, true);
    let snapshot = host.snapshot().unwrap();
    assert_eq!(snapshot.active_transfers, 2);
    assert_eq!(snapshot.transmit_queue_depth, 3);
    host.abort_transfers().unwrap();
    host.teardown_tunnels().unwrap();
    host.unannounce().unwrap();
    host.restore_resolver().unwrap();
    host.restore_firewall().unwrap();
    host.clear_transmit_queue().unwrap();
    let final_snapshot = host.snapshot().unwrap();
    assert_eq!(final_snapshot.active_transfers, 0);
    assert!(final_snapshot.tunnels.is_empty());
    assert!(!final_snapshot.announced);
    assert_eq!(final_snapshot.resolver, DnsMode::Disabled);
    assert!(!final_snapshot.firewall_enabled);
    assert_eq!(final_snapshot.transmit_queue_depth, 0);

    // Production constructor exposes the same concrete backend path.
    let production = PlatformHostNetwork::new();
    let empty = production.snapshot().unwrap();
    assert!(empty.routes.is_empty());
    assert_eq!(empty.resolver, DnsMode::Disabled);

    struct FailingOps;
    impl PlatformHostOps for FailingOps {
        fn add_route(&mut self, _route: &str) -> Result<(), DaemonError> {
            Err(DaemonError::Io(String::from("route add failed")))
        }
        fn remove_route(&mut self, _route: &str) -> Result<(), DaemonError> {
            Ok(())
        }
        fn apply_resolver(&mut self, _mode: DnsMode) -> Result<(), DaemonError> {
            Ok(())
        }
        fn apply_firewall(&mut self, _enabled: bool) -> Result<(), DaemonError> {
            Ok(())
        }
        fn clear_transmit_queue(&mut self) -> Result<(), DaemonError> {
            Ok(())
        }
    }
    let mut failing = PlatformHostNetwork::with_ops(Box::new(FailingOps));
    assert!(failing.apply_network_state(&intent).is_err());
}

#[test]
fn journal_persists_active_config_and_file_layers_apply_on_boot() {
    let dir = temp_dir("config");
    let journal_path = dir.join("network-journal.json");
    std::fs::write(
        dir.join("config.toml"),
        "[network]\nlisten_port = 9443\nmax_peers = 20\n",
    )
    .unwrap();
    let host = MockHostNetwork::new();
    let config = DaemonConfig::new(
        NodeRole::HeadlessRelay,
        Box::new(host.clone()),
        Box::new(FileJournal::new(&journal_path)),
    )
    .with_config_layers(ConfigLayerPaths::under(&dir))
    .with_signing_seed([21_u8; 32]);
    let daemon = Daemon::start(config).unwrap();
    let loaded = daemon.state().config().unwrap();
    assert_eq!(loaded.network.listen_port, 9443);
    assert_eq!(loaded.network.max_peers, 20);
    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from(
                "[network]\nmax_peers = 24\n[vpn]\nenabled = true\nroutes = [\"10.0.0.0/8\"]\n",
            ),
            idempotency_key: String::from("phase25-config"),
        })
        .unwrap();
    assert_eq!(applied.generation, 1);
    drop(daemon);

    // Restart from the journal: config document and generation are restored,
    // even though the file layer still contains the original values.
    let restarted = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host.clone()),
            Box::new(FileJournal::new(&journal_path)),
        )
        .with_config_layers(ConfigLayerPaths::under(&dir))
        .with_signing_seed([22_u8; 32]),
    )
    .unwrap();
    let restored = restarted.state().config().unwrap();
    assert_eq!(restarted.state().generation().unwrap(), 1);
    assert_eq!(restored.network.max_peers, 24);
    assert_eq!(restored.network.listen_port, 9443);
    assert!(restored.vpn.enabled);
    assert_eq!(restored.vpn.routes, vec![String::from("10.0.0.0/8")]);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn identity_custody_reopens_persisted_memory_backend_keys() {
    let backend = MemoryOsStore::new();
    let pass = SecretBytes::from_slice(b"desktop user passphrase");
    let policy = UnlockPolicy::default();
    let first = IdentityCustody::bootstrap_with_backend(
        NodeRole::Desktop,
        policy,
        10,
        Some(&pass),
        IdentityBackend::MemoryStore(backend.clone()),
    )
    .unwrap();
    let node_meta = first.node_metadata().unwrap();
    let user_meta = first.user_metadata().unwrap();
    assert!(first.is_node_unlocked());
    assert!(first.is_user_unlocked());
    drop(first);
    let second = IdentityCustody::bootstrap_with_backend(
        NodeRole::Desktop,
        policy,
        20,
        Some(&pass),
        IdentityBackend::MemoryStore(backend.clone()),
    )
    .unwrap();
    assert_eq!(
        second.node_metadata().unwrap().public_key_hex,
        node_meta.public_key_hex
    );
    assert_eq!(
        second.user_metadata().unwrap().public_key_hex,
        user_meta.public_key_hex
    );
    assert!(second.is_node_unlocked());
    assert!(second.is_user_unlocked());
    assert_eq!(second.key_classes().len(), 2);
    // A CI node with no persisted requirement ignores the backend.
    let ci = IdentityCustody::bootstrap_with_backend(
        NodeRole::Ci,
        policy,
        30,
        None,
        IdentityBackend::MemoryStore(backend),
    )
    .unwrap();
    assert!(!ci.has_persistent_identity());
}

struct CaptureTransport {
    sends: Arc<Mutex<Vec<(String, Vec<u8>)>>>,
}

impl OtlpTransport for CaptureTransport {
    fn send(&mut self, endpoint: &str, payload: &[u8]) -> Result<(), ObsError> {
        self.sends
            .lock()
            .unwrap()
            .push((String::from(endpoint), payload.to_vec()));
        Ok(())
    }
}

#[test]
fn observability_bridge_records_redacted_events_and_exports_opt_in() {
    let sends = Arc::new(Mutex::new(Vec::new()));
    let config = ObservabilityConfig::otlp("http://127.0.0.1:4318/v1/otlp").unwrap();
    let pipeline = default_observability_pipeline(config).unwrap();
    let mut bridge = ObservabilityBridge::with_transport(
        pipeline,
        Box::new(CaptureTransport {
            sends: Arc::clone(&sends),
        }),
    );
    bridge.on_event(&ObservabilityEvent::Started {
        role: String::from("headless-relay"),
        restored_from_journal: true,
    });
    bridge.on_event(&ObservabilityEvent::ConfigApplied {
        generation: 3,
        changed_keys: 2,
    });
    let captured = sends.lock().unwrap();
    assert_eq!(captured.len(), 2);
    assert_eq!(captured[0].0, "http://127.0.0.1:4318/v1/otlp");
    let payload = String::from_utf8_lossy(&captured[0].1);
    assert!(payload.contains("headless-relay"));
    assert!(!payload.contains("secret"));
    let handle = bridge.pipeline_handle();
    let locked = handle.lock().unwrap();
    assert_eq!(locked.logs().len(), 2);
    assert!(locked.qlog().retention().retained_records >= 2);
    drop(locked);
    drop(captured);

    let disabled = ObservabilityConfig::disabled();
    let pipeline = ObservabilityPipeline::new(
        disabled,
        QlogStore::new(QlogStoreConfig::new(1024, 1).unwrap()),
    );
    let mut silent = ObservabilityBridge::new(pipeline);
    silent.on_event(&ObservabilityEvent::DoctorRepair {
        restored_from_journal: false,
        orphan_routes_removed: 0,
    });
    assert_eq!(silent.pipeline_handle().lock().unwrap().logs().len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn subscribe_streams_events_pushed_after_subscription() {
    let host = MockHostNetwork::new();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([33_u8; 32]),
    )
    .unwrap();
    let mut stream: EventStream = daemon
        .api()
        .subscribe(SubscribeRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            after_sequence: 0,
        })
        .unwrap();
    daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from("[network]\nlisten_port = 9555\n"),
            idempotency_key: String::from("phase25-stream"),
        })
        .unwrap();
    let event = tokio::time::timeout(core::time::Duration::from_secs(2), stream.next())
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(event.class, EventClass::PolicyProvenance.code());
    assert!(event.sequence >= 1);
}

#[test]
fn observability_bridge_uses_injected_clock() {
    let pipeline = default_observability_pipeline(ObservabilityConfig::disabled()).unwrap();
    let mut bridge = ObservabilityBridge::new(pipeline);
    bridge.set_clock_ms(1_700_000_000_123);
    bridge.on_event(&ObservabilityEvent::Started {
        role: String::from("headless-relay"),
        restored_from_journal: false,
    });
    let locked = bridge.pipeline_handle();
    let logs = locked.lock().unwrap();
    assert_eq!(logs.logs()[0].timestamp_ms, 1_700_000_000_123);
}

#[test]
fn system_host_ops_reports_unsupported_transmit_queue_clear() {
    let mut ops = node_daemon::SystemHostOps::new(node_daemon::SystemCommandRunner);
    let error = ops.clear_transmit_queue().unwrap_err();
    assert!(matches!(error, DaemonError::Unsupported(_)));
}

#[test]
fn production_platform_host_clears_empty_transmit_queue() {
    let mut host = PlatformHostNetwork::new();
    host.clear_transmit_queue().unwrap();
    assert_eq!(host.snapshot().unwrap().transmit_queue_depth, 0);
}

#[test]
fn daemon_start_succeeds_when_memory_protection_is_restricted() {
    let host = MockHostNetwork::new();
    let daemon = Daemon::start(DaemonConfig::new(
        NodeRole::HeadlessRelay,
        Box::new(host),
        Box::new(MemoryJournal::new()),
    ))
    .unwrap();
    let listed = daemon
        .api()
        .list_delegations(net_api::ListDelegationsRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(listed.delegations.is_empty());
    let leak = daemon
        .api()
        .leak_test(net_api::LeakTestRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(!leak.checks.is_empty());
}
