// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 19 daemon tests: local peer/token auth, web hardening, role matrix,
//! crash reconciliation and doctor repair, emergency stop end-to-end, plan/
//! apply policy/regulatory wiring, identity custody, time confidence, and
//! headless binary startup.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic daemon/session/journal/emergency fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::net::Ipv4Addr;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use net_api::{
    ApiError, ApplyConfigRequest, EmergencyStopRequest, ExplainConfigRequest,
    GetDiagnosticsRequest, GetNodeStatusRequest, GrantTelemetryConsentRequest, NodeStatus,
    PlanConfigRequest, RevokeTelemetryConsentRequest,
};
use net_config::{ConfigDocument, NodeRoleName, PresetName, RoutingProfileName};
use net_keystore::{KeyClass, SecretBytes, UnlockPolicy};
use net_policy::{FeaturePolicy, PolicyBundle, SignedPolicyBundle, SpectrumPolicy};
use net_supervisor::EmergencyStep;
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, Doctor, FileJournal, IdentityCustody, InstanceLock,
    JournalStore, LocalCall, LocalClient, LocalEndpoint, LocalIpcError, LocalRequest,
    MemoryJournal, MockHostNetwork, NodeRole, ObservabilityEvent, ObservabilityHook,
    PeerCredentials, PeerValidator, RoleProfile, SessionToken, Surface, TimeConfidenceEstimator,
    TimeConfig, TimeSample, TimeSourceKind, WebPolicy, WebRequest,
};

/// Static test directory sequence to avoid collisions between tests.
static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

/// Creates a fresh temporary directory for one test fixture.
fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p19-{}-{seq}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Removes a temporary directory after a test completes.
fn cleanup(dir: &PathBuf) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

/// Creates a unique local endpoint for a test directory.
fn test_endpoint(dir: &Path, tag: &str) -> LocalEndpoint {
    #[cfg(unix)]
    {
        LocalEndpoint::new(dir.join(format!("netd-{tag}.sock")).display().to_string())
    }
    #[cfg(not(unix))]
    {
        let dir_hint = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default");
        LocalEndpoint::new(format!(
            "quantlinks-p19-{}-{dir_hint}-{tag}",
            std::process::id()
        ))
    }
}

/// Builds a signed policy bundle with the provided contents.
fn signed_bundle(policy: PolicyBundle) -> SignedPolicyBundle {
    let key = net_crypto::identity_from_seed(&[9_u8; 32]).unwrap();
    SignedPolicyBundle::sign(policy, &key).unwrap()
}

/// Builds a spectrum policy bundle for E0/constrained tests.
fn spectrum_bundle() -> SignedPolicyBundle {
    let mut bundle = PolicyBundle::default();
    bundle.bundle_id = String::from("field-spectrum");
    bundle.constraint_class = Some(String::from("high-duty-cycle"));
    bundle.suite_floor = Some(1);
    bundle.spectrum = Some(SpectrumPolicy {
        allowed_bands: Some(vec![String::from("lorawan-us915")]),
        max_duty_cycle_permille: Some(100),
        max_dwell_time_ms: Some(400),
        max_tx_power_dbm: Some(20),
        lbt_required: Some(true),
        max_channel_width_khz: Some(125),
    });
    signed_bundle(bundle)
}

/// Starts a headless daemon with deterministic signing seed.
fn start_daemon(
    role: NodeRole,
    host: &MockHostNetwork,
    journal: Box<dyn JournalStore>,
    bundles: Vec<SignedPolicyBundle>,
) -> Result<Daemon, DaemonError> {
    let config = DaemonConfig::new(role, Box::new(host.clone()), journal)
        .with_policy_bundles(bundles)
        .with_signing_seed([7_u8; 32]);
    Daemon::start(config)
}

/// Shared observability recorder for hook assertions.
#[derive(Clone, Default)]
struct SharedObservability {
    events: Arc<Mutex<Vec<ObservabilityEvent>>>,
}

impl SharedObservability {
    fn events(&self) -> Vec<ObservabilityEvent> {
        self.events.lock().unwrap().clone()
    }
}

impl ObservabilityHook for SharedObservability {
    fn on_event(&mut self, event: &ObservabilityEvent) {
        self.events.lock().unwrap().push(event.clone());
    }
}

#[test]
fn local_auth_rejects_unauthorized_peers_and_validates_launch_token_and_ipc() {
    let validator = PeerValidator::new(Some(1000), Some(42), true, true);
    validator
        .validate(&PeerCredentials::new(Some(1000), Some(42)))
        .unwrap();
    assert_eq!(
        validator
            .validate(&PeerCredentials::new(None, None))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );
    assert!(matches!(
        validator.validate(&PeerCredentials::new(Some(1001), Some(42))),
        Err(LocalIpcError::UnauthorizedPeer(_))
    ));
    assert!(matches!(
        validator.validate(&PeerCredentials::new(Some(1000), Some(43))),
        Err(LocalIpcError::UnauthorizedPeer(_))
    ));
    assert_eq!(
        validator
            .validate(&PeerCredentials::new(None, Some(42)))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );
    assert_eq!(
        PeerValidator::new(None, None, false, false)
            .validate(&PeerCredentials::new(Some(7), Some(9)))
            .unwrap_err(),
        LocalIpcError::UnauthenticatedPeer
    );

    let token = SessionToken::generate().unwrap();
    token.validate(token.expose()).unwrap();
    assert!(matches!(
        token.validate("0000000000000000000000000000000000000000000000000000000000000000"),
        Err(DaemonError::UnauthorizedSession(_))
    ));
    assert!(matches!(
        token.validate(""),
        Err(DaemonError::UnauthorizedSession(_))
    ));
    assert_eq!(format!("{token:?}"), "SessionToken([redacted])");
    assert!(SessionToken::parse("short").is_err());

    let dir = temp_dir("local-auth");
    let endpoint = test_endpoint(&dir, "auth");
    let host = MockHostNetwork::new();
    let daemon = start_daemon(
        NodeRole::HeadlessRelay,
        &host,
        Box::new(MemoryJournal::new()),
        vec![],
    )
    .unwrap();

    // Valid peer credentials, launch token, and admin chain succeed.
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
    let handle = {
        let worker_ok = Arc::clone(&server);
        std::thread::spawn(move || worker_ok.accept_one())
    };
    let request = LocalRequest::new(
        daemon.credentials().bearer_token.expose(),
        LocalCall::GetNodeStatus {
            session_chain: daemon.credentials().admin_chain.clone(),
        },
    );
    let response = LocalClient::call(&endpoint, &request).unwrap();
    handle.join().unwrap().unwrap();
    assert!(response.ok);
    assert!(response.result_json.contains("headless-relay"));

    // Wrong bearer token is rejected before dispatch on the same listener.
    let handle = {
        let worker_bad = Arc::clone(&server);
        std::thread::spawn(move || worker_bad.accept_one())
    };
    let bad_token = LocalRequest::new(
        "0000000000000000000000000000000000000000000000000000000000000000",
        LocalCall::GetNodeStatus {
            session_chain: daemon.credentials().admin_chain.clone(),
        },
    );
    let response = LocalClient::call(&endpoint, &bad_token).unwrap();
    assert!(handle.join().unwrap().is_err());
    assert!(!response.ok);
    assert!(response.error.unwrap().contains("unauthorized"));

    // Missing session chain is rejected by the API authority.
    let handle = {
        let worker_missing = Arc::clone(&server);
        std::thread::spawn(move || worker_missing.accept_one())
    };
    let missing_chain = LocalRequest::new(
        daemon.credentials().bearer_token.expose(),
        LocalCall::GetNodeStatus {
            session_chain: Vec::new(),
        },
    );
    let response = LocalClient::call(&endpoint, &missing_chain).unwrap();
    handle.join().unwrap().unwrap();
    assert!(!response.ok);
    assert!(response.error.unwrap().contains("unauthorized"));

    // Read-only chain cannot perform destructive emergency stop.
    let handle = {
        let worker_readonly = Arc::clone(&server);
        std::thread::spawn(move || worker_readonly.accept_one())
    };
    let readonly_emergency = LocalRequest::new(
        daemon.credentials().bearer_token.expose(),
        LocalCall::EmergencyStop {
            session_chain: daemon.credentials().read_only_chain.clone(),
            reason: String::from("test"),
            idempotency_key: String::from("em-readonly"),
        },
    );
    let response = LocalClient::call(&endpoint, &readonly_emergency).unwrap();
    handle.join().unwrap().unwrap();
    assert!(!response.ok);
    assert!(response.error.unwrap().contains("session:emergency"));
    assert!(host.calls().is_empty());

    // A valid request succeeds again after rejected peers/tokens.
    let handle = {
        let worker_again = Arc::clone(&server);
        std::thread::spawn(move || worker_again.accept_one())
    };
    let response = LocalClient::call(&endpoint, &request).unwrap();
    handle.join().unwrap().unwrap();
    assert!(response.ok);
    drop(server);
    cleanup(&dir);
}

#[test]
fn web_mode_hardening_blocks_dns_rebinding_csrf_cookies_and_bad_tokens() {
    let token = SessionToken::generate().unwrap();
    let disabled = WebPolicy::disabled(token.clone());
    let request = WebRequest::new(
        "GET",
        Some("127.0.0.1:8443"),
        Some("http://127.0.0.1:8443"),
        None,
        Some(&format!("Bearer {}", token.expose())),
    );
    assert!(matches!(
        disabled.authorize(&request),
        Err(DaemonError::WebDisabled)
    ));
    assert!(!disabled.is_enabled());

    assert!(matches!(
        WebPolicy::for_loopback(0, token.clone()),
        Err(DaemonError::WebHardening(_))
    ));
    assert!(matches!(
        WebPolicy::bind(Ipv4Addr::UNSPECIFIED, 8443, token.clone()),
        Err(DaemonError::WebHardening(_))
    ));
    let policy = WebPolicy::for_loopback(8443, token.clone()).unwrap();
    assert!(policy.is_enabled());
    assert_eq!(policy.expected_host(), "127.0.0.1:8443");
    assert_eq!(policy.expected_origin(), "http://127.0.0.1:8443");

    let bearer = format!("Bearer {}", token.expose());
    let good_post = WebRequest::new(
        "POST",
        Some("127.0.0.1:8443"),
        Some("http://127.0.0.1:8443"),
        None,
        Some(&bearer),
    );
    policy.authorize(&good_post).unwrap();
    let good_get = WebRequest::new("GET", Some("127.0.0.1:8443"), None, None, Some(&bearer));
    policy.authorize(&good_get).unwrap();
    let localhost_get = WebRequest::new(
        "GET",
        Some("localhost:8443"),
        Some("http://localhost:8443"),
        None,
        Some(&bearer),
    );
    policy.authorize(&localhost_get).unwrap();
    let ipv6_get = WebRequest::new("GET", Some("[::1]:8443"), None, None, Some(&bearer));
    policy.authorize(&ipv6_get).unwrap();

    // DNS rebinding: wrong Host denied even with good token/origin.
    let bad_host = WebRequest::new(
        "GET",
        Some("evil.example:8443"),
        Some("http://127.0.0.1:8443"),
        None,
        Some(&bearer),
    );
    assert!(matches!(
        policy.authorize(&bad_host),
        Err(DaemonError::WebHardening(_))
    ));
    // CSRF: state-changing request with missing or wrong Origin denied.
    let missing_origin = WebRequest::new("POST", Some("127.0.0.1:8443"), None, None, Some(&bearer));
    assert!(matches!(
        policy.authorize(&missing_origin),
        Err(DaemonError::WebHardening(_))
    ));
    let bad_origin = WebRequest::new(
        "POST",
        Some("127.0.0.1:8443"),
        Some("http://evil.example"),
        None,
        Some(&bearer),
    );
    assert!(matches!(
        policy.authorize(&bad_origin),
        Err(DaemonError::WebHardening(_))
    ));
    // Cookie sessions are never accepted.
    let cookie = WebRequest::new(
        "GET",
        Some("127.0.0.1:8443"),
        Some("http://127.0.0.1:8443"),
        Some("session=forged"),
        Some(&bearer),
    );
    assert!(matches!(
        policy.authorize(&cookie),
        Err(DaemonError::WebHardening(_))
    ));
    // Token scheme and value are validated.
    let missing = WebRequest::new("GET", Some("127.0.0.1:8443"), None, None, None);
    assert!(matches!(
        policy.authorize(&missing),
        Err(DaemonError::WebHardening(_))
    ));
    let basic = WebRequest::new("GET", Some("127.0.0.1:8443"), None, None, Some("Basic abc"));
    assert!(matches!(
        policy.authorize(&basic),
        Err(DaemonError::WebHardening(_))
    ));
    let wrong_token = WebRequest::new(
        "GET",
        Some("127.0.0.1:8443"),
        None,
        None,
        Some("Bearer 0000000000000000000000000000000000000000000000000000000000000000"),
    );
    assert!(matches!(
        policy.authorize(&wrong_token),
        Err(DaemonError::WebHardening(_))
    ));
}

#[test]
fn role_matrix_denies_wrong_role_surfaces_and_identity_custody_policy() {
    let expected: [(NodeRole, Vec<Surface>); 5] = [
        (NodeRole::Desktop, Surface::all().to_vec()),
        (
            NodeRole::HeadlessRelay,
            vec![
                Surface::LocalApi,
                Surface::WebAdmin,
                Surface::TunVpn,
                Surface::Relay,
                Surface::ParcelE0,
                Surface::Broadband,
                Surface::PersistentIdentity,
            ],
        ),
        (
            NodeRole::FieldRelay,
            vec![
                Surface::LocalApi,
                Surface::ParcelE0,
                Surface::PersistentIdentity,
            ],
        ),
        (
            NodeRole::Appliance,
            vec![
                Surface::LocalApi,
                Surface::WebAdmin,
                Surface::TunVpn,
                Surface::Relay,
                Surface::ParcelE0,
                Surface::Broadband,
                Surface::PersistentIdentity,
            ],
        ),
        (NodeRole::Ci, vec![Surface::LocalApi]),
    ];
    for (role, surfaces) in expected {
        let profile = RoleProfile::for_role(role);
        for surface in Surface::all() {
            assert_eq!(
                profile.supports(surface),
                surfaces.contains(&surface),
                "role {} surface {}",
                role.key(),
                surface.key()
            );
        }
    }
    let field = RoleProfile::for_role(NodeRole::FieldRelay);
    assert!(field.e0_only);
    assert!(!field.broadband_allowed());
    assert!(matches!(
        field.authorize_surface(Surface::Plugins),
        Err(DaemonError::RoleDenied(_))
    ));
    assert!(matches!(
        field.authorize_surface(Surface::SiteBackend),
        Err(DaemonError::RoleDenied(_))
    ));
    assert!(matches!(
        field.authorize_surface(Surface::TunVpn),
        Err(DaemonError::RoleDenied(_))
    ));
    let desktop = RoleProfile::for_role(NodeRole::Desktop);
    assert!(!desktop.e0_only);
    assert!(desktop.authorize_surface(Surface::Plugins).is_ok());
    assert!(!RoleProfile::for_role(NodeRole::Ci).has_persistent_identity());

    // Wrong-role configuration content is denied by FieldRelay's profile.
    let mut field_doc = ConfigDocument::defaults();
    field_doc.node.role = NodeRoleName::FieldRelay;
    field_doc.node.preset = PresetName::Field;
    field_doc.routing.default_profile = RoutingProfileName::ConstrainedParcel;
    field_doc.network.allowed_routing_profiles = vec![RoutingProfileName::ConstrainedParcel];
    field_doc.plugins.enabled = true;
    assert!(matches!(
        field.check_document(&field_doc),
        Err(DaemonError::RoleDenied(_))
    ));
    field_doc.plugins.enabled = false;
    field.check_document(&field_doc).unwrap();
    field_doc.node.preset = PresetName::FastTransfer;
    assert!(matches!(
        field.check_document(&field_doc),
        Err(DaemonError::RoleDenied(_))
    ));

    // Identity custody respects role requirements and unlock policy.
    let passphrase = SecretBytes::new(b"correct horse battery staple".to_vec());
    let ci = IdentityCustody::bootstrap(NodeRole::Ci, UnlockPolicy::default(), 0, None).unwrap();
    assert!(!ci.has_persistent_identity());
    assert!(ci.node_metadata().is_none());
    assert!(ci.key_classes().is_empty());
    let headless =
        IdentityCustody::bootstrap(NodeRole::HeadlessRelay, UnlockPolicy::default(), 0, None)
            .unwrap();
    assert!(headless.has_persistent_identity());
    assert!(headless.is_node_unlocked());
    assert!(!headless.is_user_unlocked());
    assert_eq!(headless.key_classes(), vec![KeyClass::Node]);
    let desktop = IdentityCustody::bootstrap(
        NodeRole::Desktop,
        UnlockPolicy::default(),
        0,
        Some(&passphrase),
    )
    .unwrap();
    assert!(desktop.is_node_unlocked());
    assert!(desktop.is_user_unlocked());
    assert!(desktop.key_classes().contains(&KeyClass::UserIdentity));
    let short_policy = UnlockPolicy::new(1_000, 500, Some(10)).unwrap();
    let mut expiring =
        IdentityCustody::bootstrap(NodeRole::Appliance, short_policy, 0, None).unwrap();
    assert!(expiring.is_node_unlocked());
    let relocked = expiring.relock_expired(20);
    assert!(relocked.contains(&String::from("node")));
    assert!(!expiring.is_node_unlocked());

    let host = MockHostNetwork::new();
    let daemon = start_daemon(NodeRole::Ci, &host, Box::new(MemoryJournal::new()), vec![]).unwrap();
    daemon.state().authorize_surface(Surface::LocalApi).unwrap();
    assert!(matches!(
        daemon.state().authorize_surface(Surface::Plugins),
        Err(DaemonError::RoleDenied(_))
    ));
}

#[test]
fn crash_reconcile_restores_journaled_network_state_and_doctor_repairs_orphans() {
    let dir = temp_dir("reconcile");
    let journal_path = dir.join("network-journal.json");
    let host = MockHostNetwork::new();
    let daemon = start_daemon(
        NodeRole::HeadlessRelay,
        &host,
        Box::new(FileJournal::new(&journal_path)),
        vec![],
    )
    .unwrap();
    let desired_toml = String::from(
        "[vpn]\nenabled = true\nsplit_tunnel = true\nroutes = [\"10.0.0.0/8\", \"fd00::/8\"]\ndns_mode = \"local-split\"\nkill_switch = true\n",
    );
    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml,
            idempotency_key: String::from("apply-vpn"),
        })
        .unwrap();
    assert_eq!(applied.generation, 1);
    let snapshot = host.snapshot_state().unwrap();
    assert_eq!(
        snapshot.routes,
        vec![String::from("10.0.0.0/8"), String::from("fd00::/8")]
    );
    assert_eq!(snapshot.resolver, net_config::DnsMode::LocalSplit);
    assert!(snapshot.firewall_enabled);
    let journal = FileJournal::new(&journal_path);
    let entry = journal.read().unwrap().unwrap();
    assert_eq!(entry.generation, 1);
    assert_eq!(entry.intent.routes, snapshot.routes);
    drop(daemon);

    // Simulate a crash that left the host with an orphan route and stale
    // resolver/firewall state. Booting restores the journaled intent.
    let host2 = MockHostNetwork::new();
    host2.inject_orphan_route("192.0.2.0/24").unwrap();
    let daemon2 = start_daemon(
        NodeRole::HeadlessRelay,
        &host2,
        Box::new(FileJournal::new(&journal_path)),
        vec![],
    )
    .unwrap();
    let report = daemon2.state().boot_report().unwrap();
    assert!(report.restored_from_journal);
    assert_eq!(report.restored_generation, 1);
    assert_eq!(
        report.orphan_routes_removed,
        vec![String::from("192.0.2.0/24")]
    );
    assert!(report.resolver_repaired);
    assert!(report.firewall_repaired);
    let restored = host2.snapshot_state().unwrap();
    assert_eq!(restored.routes, snapshot.routes);
    assert_eq!(restored.resolver, net_config::DnsMode::LocalSplit);
    assert!(restored.firewall_enabled);
    assert_eq!(daemon2.state().generation().unwrap(), 1);
    assert!(
        host2
            .calls()
            .iter()
            .any(|call| call == "apply_network_state")
    );

    // Doctor inspect detects drift, repair restores journaled state.
    let host3 = MockHostNetwork::new();
    host3.inject_orphan_route("198.51.100.0/24").unwrap();
    let inspect = Doctor::inspect(&host3, &journal).unwrap();
    assert!(!inspect.healthy);
    assert_eq!(
        inspect.reconcile.orphan_routes_removed,
        vec![String::from("198.51.100.0/24")]
    );
    let mut host3_mut = host3.clone();
    let repaired = Doctor::repair(&mut host3_mut, &journal).unwrap();
    assert!(repaired.healthy);
    assert!(repaired.reconcile.changed_host_state);
    let repaired_snapshot = host3.snapshot_state().unwrap();
    assert_eq!(repaired_snapshot.routes, snapshot.routes);
    assert_eq!(repaired_snapshot.resolver, net_config::DnsMode::LocalSplit);

    // Repairing with no journal cleans orphaned host state to empty intent.
    let empty_journal = MemoryJournal::new();
    let host4 = MockHostNetwork::new();
    host4.inject_orphan_route("203.0.113.0/24").unwrap();
    let mut host4_mut = host4.clone();
    let report = Doctor::repair(&mut host4_mut, &empty_journal).unwrap();
    assert!(report.healthy);
    assert!(!report.reconcile.restored_from_journal);
    let clean = host4.snapshot_state().unwrap();
    assert!(clean.routes.is_empty());
    assert_eq!(clean.resolver, net_config::DnsMode::Disabled);
    assert!(!clean.firewall_enabled);

    // Single-instance lock rejects a second daemon and releases on drop.
    let lock_path = dir.join("netd.lock");
    let first = InstanceLock::acquire(&lock_path).unwrap();
    assert!(matches!(
        InstanceLock::acquire(&lock_path),
        Err(DaemonError::AlreadyRunning(_))
    ));
    drop(first);
    assert!(lock_path.exists());
    let _second = InstanceLock::acquire(&lock_path).unwrap();
    cleanup(&dir);
}

#[test]
fn instance_lock_recovers_stale_lock_file() {
    let dir = temp_dir("stale-lock");
    let lock_path = dir.join("netd.lock");
    std::fs::write(&lock_path, b"999999999\n").unwrap();
    let lock = InstanceLock::acquire(&lock_path).unwrap();
    assert!(lock_path.exists());
    assert!(matches!(
        InstanceLock::acquire(&lock_path),
        Err(DaemonError::AlreadyRunning(_))
    ));
    drop(lock);
    let _reacquired = InstanceLock::acquire(&lock_path).unwrap();
    cleanup(&dir);
}

#[test]
fn emergency_stop_end_to_end_with_mock_interfaces_is_ordered_and_idempotent() {
    let host = MockHostNetwork::new();
    host.seed_runtime_activity(2, &["tunnel-a", "tunnel-b"], 5, true)
        .unwrap();
    let daemon = start_daemon(
        NodeRole::HeadlessRelay,
        &host,
        Box::new(MemoryJournal::new()),
        vec![],
    )
    .unwrap();
    let applied = daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from(
                "[vpn]\nenabled = true\nroutes = [\"10.1.0.0/16\"]\ndns_mode = \"remote\"\nkill_switch = true\n",
            ),
            idempotency_key: String::from("apply-emergency"),
        })
        .unwrap();
    assert_eq!(applied.generation, 1);
    let before = host.snapshot_state().unwrap();
    assert_eq!(before.routes, vec![String::from("10.1.0.0/16")]);
    assert_eq!(before.resolver, net_config::DnsMode::Remote);
    assert!(before.firewall_enabled);
    assert_eq!(before.active_transfers, 2);
    assert_eq!(before.transmit_queue_depth, 5);

    let request = EmergencyStopRequest {
        session_chain: daemon.credentials().admin_chain.clone(),
        reason: String::from("operator test"),
        idempotency_key: String::from("em-1"),
    };
    let response = daemon.api().emergency_stop(request.clone()).unwrap();
    let expected_steps: Vec<String> = EmergencyStep::ordered()
        .into_iter()
        .map(|step| step.name().to_string())
        .collect();
    assert!(response.completed);
    assert_eq!(response.steps, expected_steps);
    assert!(response.identity_preserved);
    assert!(response.ledger_preserved);

    let after = host.snapshot_state().unwrap();
    assert!(after.routes.is_empty());
    assert_eq!(after.resolver, net_config::DnsMode::Disabled);
    assert!(!after.firewall_enabled);
    assert_eq!(after.active_transfers, 0);
    assert!(after.tunnels.is_empty());
    assert!(!after.announced);
    assert_eq!(after.transmit_queue_depth, 0);
    let calls = host.calls();
    assert!(calls.ends_with(&expected_steps));
    for workload in daemon.state().native_workloads().unwrap() {
        assert!(workload.state.is_stopped());
    }

    // Replaying the idempotent emergency stop does not re-run hooks.
    let call_count = host.calls().len();
    let replay = daemon.api().emergency_stop(request).unwrap();
    assert_eq!(replay, response);
    assert_eq!(host.calls().len(), call_count);
    cleanup(&temp_dir("unused"));
}

#[test]
fn plan_apply_generation_policy_regulatory_time_and_observability() {
    let mut policy = PolicyBundle::default();
    policy.bundle_id = String::from("disable-plugins");
    policy.features = Some(FeaturePolicy {
        disabled_features: Some(vec![String::from("plugins")]),
        ..FeaturePolicy::default()
    });
    let bundle = signed_bundle(policy);

    let host = MockHostNetwork::new();
    let obs = SharedObservability::default();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(host.clone()),
            Box::new(MemoryJournal::new()),
        )
        .with_policy_bundles(vec![bundle])
        .with_observability(Box::new(obs.clone()))
        .with_signing_seed([7_u8; 32]),
    )
    .unwrap();
    let chain = daemon.credentials().admin_chain.clone();
    assert!(
        daemon
            .state()
            .mesh_diagnostics_detail()
            .unwrap()
            .contains("local_configured=true")
    );

    // Policy refusal: plugins are disabled by signed policy.
    let refused = daemon
        .api()
        .plan_config(PlanConfigRequest {
            session_chain: chain.clone(),
            expected_generation: 0,
            desired_toml: String::from("[plugins]\nenabled = true\n"),
        })
        .unwrap_err();
    assert!(matches!(refused, ApiError::InvalidRequest(_)));
    assert!(
        refused
            .to_string()
            .contains("feature plugins is disabled by policy"),
        "unexpected refusal: {refused}"
    );

    // Generation mismatch on plan and apply.
    assert_eq!(
        daemon
            .api()
            .plan_config(PlanConfigRequest {
                session_chain: chain.clone(),
                expected_generation: 5,
                desired_toml: String::from("[network]\nmax_peers = 32\n"),
            })
            .unwrap_err(),
        ApiError::GenerationMismatch {
            expected: 5,
            actual: 0
        }
    );
    assert_eq!(
        daemon
            .api()
            .apply_config(ApplyConfigRequest {
                session_chain: chain.clone(),
                expected_generation: 5,
                desired_toml: String::from("[network]\nmax_peers = 32\n"),
                idempotency_key: String::from("bad-generation"),
            })
            .unwrap_err(),
        ApiError::GenerationMismatch {
            expected: 5,
            actual: 0
        }
    );

    // Plan/apply succeeds; idempotent replay works and conflicts are rejected.
    let apply_request = ApplyConfigRequest {
        session_chain: chain.clone(),
        expected_generation: 0,
        desired_toml: String::from("[network]\nmax_peers = 32\n"),
        idempotency_key: String::from("apply-1"),
    };
    let applied = daemon.api().apply_config(apply_request.clone()).unwrap();
    assert_eq!(applied.generation, 1);
    assert_eq!(
        applied.changed_keys,
        vec![String::from("network.max_peers")]
    );
    let replay = daemon.api().apply_config(apply_request.clone()).unwrap();
    assert_eq!(replay, applied);
    let audit = daemon.state().control_audit_entries().unwrap();
    assert!(
        audit.iter().any(|entry| {
            entry.action == "config.apply.completed"
                && entry.scope == "session:config"
                && entry.outcome == "success"
        }),
        "missing completed config apply audit entry: {audit:?}"
    );
    assert!(
        audit
            .iter()
            .all(|entry| !entry.detail.contains("max_peers = 32")),
        "audit detail must not include configuration bodies: {audit:?}"
    );
    assert_eq!(
        daemon
            .api()
            .apply_config(ApplyConfigRequest {
                desired_toml: String::from("[network]\nmax_peers = 16\n"),
                ..apply_request
            })
            .unwrap_err(),
        ApiError::IdempotencyConflict(String::from("apply-1"))
    );
    let status = daemon
        .api()
        .get_node_status(GetNodeStatusRequest {
            session_chain: chain.clone(),
        })
        .unwrap();
    assert_eq!(status.generation, 1);
    assert!(
        status
            .policy_provenance
            .iter()
            .any(|event| event.key == "policy.bundle")
    );
    let tail = daemon
        .api()
        .log_tail(net_api::LogTailRequest {
            session_chain: chain.clone(),
            max_lines: 10,
        })
        .unwrap();
    assert!(!tail.lines.is_empty());
    assert!(obs.events().iter().any(|event| matches!(
        event,
        ObservabilityEvent::ConfigApplied { generation: 1, .. }
    )));

    let explain = daemon
        .api()
        .explain_config(ExplainConfigRequest {
            session_chain: chain.clone(),
        })
        .unwrap();
    assert!(!explain.entries.is_empty());
    for entry in &explain.entries {
        assert!(
            entry
                .layers
                .iter()
                .any(|layer| layer.starts_with("compiled_defaults:")),
            "missing resolver provenance for {}: {:?}",
            entry.key,
            entry.layers
        );
        assert!(
            !entry
                .layers
                .iter()
                .any(|layer| layer == "user_configuration:node-config"),
            "synthetic user_configuration:node-config must not appear on {}: {:?}",
            entry.key,
            entry.layers
        );
        assert!(
            !entry
                .layers
                .iter()
                .any(|layer| layer.starts_with("signed_policy:")),
            "signed policy provenance must not be attached to {}: {:?}",
            entry.key,
            entry.layers
        );
    }
    let max_peers = explain
        .entries
        .iter()
        .find(|entry| entry.key == "network.max_peers")
        .unwrap();
    assert_eq!(max_peers.value, "32");

    // Airtime/regulatory refusal: E0/Field preset without spectrum policy.
    let regulatory = daemon
        .api()
        .plan_config(PlanConfigRequest {
            session_chain: chain.clone(),
            expected_generation: 1,
            desired_toml: String::from(
                "[node]\npreset = \"field\"\n[routing]\ndefault_profile = \"constrained-parcel\"\n[network]\nallowed_routing_profiles = [\"constrained-parcel\"]\n",
            ),
        })
        .unwrap_err();
    assert!(
        regulatory
            .to_string()
            .contains("airtime/regulatory refusal")
    );

    // FieldRelay starts with a signed spectrum bundle, and refuses without one.
    let host_field = MockHostNetwork::new();
    assert!(matches!(
        start_daemon(
            NodeRole::FieldRelay,
            &host_field,
            Box::new(MemoryJournal::new()),
            vec![],
        ),
        Err(DaemonError::RegulatoryRefused(_))
    ));
    let field_daemon = start_daemon(
        NodeRole::FieldRelay,
        &host_field,
        Box::new(MemoryJournal::new()),
        vec![spectrum_bundle()],
    )
    .unwrap();
    let field_status: NodeStatus = field_daemon
        .api()
        .get_node_status(GetNodeStatusRequest {
            session_chain: field_daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    assert_eq!(field_status.role, "field-relay");
    assert_eq!(field_status.envelope, "e0");
    let field_applied = field_daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: field_daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from("[network]\nmax_peers = 8\n"),
            idempotency_key: String::from("field-apply"),
        })
        .unwrap();
    assert_eq!(field_applied.generation, 1);

    // Time confidence: NTS/Roughtime anchors plus peer median offset.
    let samples = vec![
        TimeSample::new(TimeSourceKind::Nts, 1_000, 100),
        TimeSample::new(TimeSourceKind::Roughtime, 1_000, 100),
        TimeSample::new(TimeSourceKind::Peer, -2_000, 50),
        TimeSample::new(TimeSourceKind::Peer, 0, 50),
        TimeSample::new(TimeSourceKind::Peer, 2_000, 50),
    ];
    let estimator = TimeConfidenceEstimator::from_samples(&samples);
    assert_eq!(estimator.authenticated_count(), 2);
    assert_eq!(estimator.peer_count(), 3);
    let confidence = estimator.estimate(1_000_000).unwrap();
    assert!(confidence.earliest() <= 1_001);
    assert!(confidence.latest() >= 1_001);
    assert!(confidence.earliest() < confidence.latest());
    assert!(
        TimeConfidenceEstimator::default()
            .estimate(1_000_000)
            .is_err()
    );
    let outlier = vec![
        TimeSample::new(TimeSourceKind::Nts, 0, 10),
        TimeSample::new(TimeSourceKind::Peer, 120_000, 10),
    ];
    assert!(
        TimeConfidenceEstimator::from_samples(&outlier)
            .estimate(1_000_000)
            .is_err()
    );
    let resolved = TimeConfig::Samples {
        local_unix_ms: 1_000_000,
        samples,
    }
    .resolve()
    .unwrap();
    assert_eq!(resolved, confidence);
}

#[test]
fn field_relay_binary_accepts_repeatable_policy_bundles_and_rejects_tampering() {
    #[cfg(unix)]
    let dir = {
        let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
        PathBuf::from(format!("/tmp/quantlinks-p19-{}-{seq}", std::process::id()))
    };
    #[cfg(not(unix))]
    let dir = temp_dir("policy");
    std::fs::create_dir_all(&dir).unwrap();
    let bundle_path = dir.join("spectrum-policy.json");
    let bundle = spectrum_bundle();
    std::fs::write(&bundle_path, serde_json::to_string_pretty(&bundle).unwrap()).unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--role")
        .arg("field-relay")
        .arg("--state-dir")
        .arg(&dir)
        .arg("--policy-bundle")
        .arg(&bundle_path)
        .arg("--policy-bundle")
        .arg(&bundle_path)
        .arg("--once")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("field-relay"));

    let tampered_path = dir.join("tampered-policy.json");
    let mut tampered_text = serde_json::to_string_pretty(&bundle).unwrap();
    let replacement = if tampered_text.contains("\"signature_hex\": \"0") {
        "1"
    } else {
        "0"
    };
    if let Some(index) = tampered_text.find("\"signature_hex\": \"") {
        let start = index + "\"signature_hex\": \"".len();
        tampered_text.replace_range(start..=start, replacement);
    }
    std::fs::write(&tampered_path, tampered_text).unwrap();
    let rejected = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--role")
        .arg("field-relay")
        .arg("--state-dir")
        .arg(&dir)
        .arg("--policy-bundle")
        .arg(&tampered_path)
        .arg("--once")
        .output()
        .unwrap();
    assert!(!rejected.status.success());
    let stderr = String::from_utf8_lossy(&rejected.stderr);
    assert!(
        stderr.contains("policy") || stderr.contains("signature"),
        "stderr: {stderr}"
    );
    cleanup(&dir);
}

#[test]
fn headless_daemon_binary_starts_and_runs_local_smoke_and_doctor() {
    let dir = temp_dir("binary");
    let output = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--headless")
        .arg("--once")
        .arg("--role")
        .arg("headless-relay")
        .arg("--state-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("headless-relay"));
    assert!(stdout.contains("generation"));

    let doctor = Command::new(env!("CARGO_BIN_EXE_netd"))
        .arg("--doctor")
        .arg("--repair")
        .arg("--state-dir")
        .arg(&dir)
        .output()
        .unwrap();
    assert!(
        doctor.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&doctor.stderr)
    );
    let doctor_stdout = String::from_utf8_lossy(&doctor.stdout);
    assert!(doctor_stdout.contains("\"healthy\": true"));
    cleanup(&dir);
}

#[test]
fn telemetry_consent_api_grant_revoke_uses_owner_scope_and_persists() {
    let dir = temp_dir("telemetry-consent");
    let host = MockHostNetwork::new();
    let journal = FileJournal::new(dir.join("journal.json"));
    let mut config = DaemonConfig::new(NodeRole::HeadlessRelay, Box::new(host), Box::new(journal))
        .with_signing_seed([7_u8; 32]);
    config = config.with_state_dir(dir.clone());
    let daemon = Daemon::start(config).unwrap();
    let api = daemon.api();
    api.state().set_clock_ms(1_000).unwrap();
    assert!(!api.state().telemetry_consent_status(1_000).unwrap().active);

    let grant = api.grant_telemetry_consent(GrantTelemetryConsentRequest {
        session_chain: daemon.credentials().read_only_chain.clone(),
        private_export: true,
        public_publish: false,
        public_fields: Vec::new(),
        expires_at_ms: 9_000,
        owner_step_up: true,
        authorization_expires_at_ms: 2_000,
    });
    assert!(matches!(grant, Err(ApiError::Unauthorized(_))));

    // A boolean flag alone is not a step-up. Enroll a passphrase and verify it
    // before redeeming the legacy compatibility RPC.
    let passphrase = "correct horse battery staple";
    daemon
        .state()
        .workflow(
            "telemetry.enroll",
            serde_json::json!({ "passphrase": passphrase }),
            &[],
        )
        .unwrap();
    daemon
        .state()
        .workflow(
            "telemetry.step_up",
            serde_json::json!({
                "passphrase": passphrase,
                "private_export": true,
                "public_publish": true,
                "public_fields": ["protocol_version"],
                "duration_secs": 3600,
            }),
            &[],
        )
        .unwrap();
    let grant = api
        .grant_telemetry_consent(GrantTelemetryConsentRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            private_export: true,
            public_publish: true,
            public_fields: vec![String::from("protocol_version")],
            expires_at_ms: 9_000,
            owner_step_up: true,
            authorization_expires_at_ms: 2_000,
        })
        .unwrap();
    assert!(grant.active);
    assert!(grant.private_export);
    assert!(grant.public_publish);
    assert_eq!(grant.public_fields, vec![String::from("protocol_version")]);
    assert!(!grant.digest_hex.is_empty());

    let snapshot = api
        .get_diagnostics(GetDiagnosticsRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(snapshot.telemetry_consent.as_ref().unwrap().active);
    let persisted = std::fs::read_to_string(dir.join("telemetry-consent.json")).unwrap();
    assert!(persisted.contains("protocol_version"));

    let bad_field = api.grant_telemetry_consent(GrantTelemetryConsentRequest {
        session_chain: daemon.credentials().admin_chain.clone(),
        private_export: false,
        public_publish: true,
        public_fields: vec![String::from("node_id")],
        expires_at_ms: 9_000,
        owner_step_up: true,
        authorization_expires_at_ms: 2_000,
    });
    assert!(matches!(bad_field, Err(ApiError::InvalidRequest(_))));

    let read_only_revoke = api.revoke_telemetry_consent(RevokeTelemetryConsentRequest {
        session_chain: daemon.credentials().read_only_chain.clone(),
    });
    assert!(matches!(read_only_revoke, Err(ApiError::Unauthorized(_))));

    let revoked = api
        .revoke_telemetry_consent(RevokeTelemetryConsentRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
        })
        .unwrap();
    assert!(!revoked.active);
    assert!(!revoked.private_export);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn daemon_fast_path_session_lifecycle_and_diagnostics_subsystem() {
    let host = MockHostNetwork::new();
    let daemon = start_daemon(
        NodeRole::HeadlessRelay,
        &host,
        Box::new(MemoryJournal::new()),
        vec![],
    )
    .unwrap();
    let handshake = net_fastpath::AuthHandshake {
        session: [0x5a; 16],
        peer_public_key: vec![0x11; 32],
        transcript: net_fastpath::AuthTranscript {
            client_nonce: [1; 32],
            server_nonce: [2; 32],
            client_public_key: vec![0x11; 32],
            server_public_key: vec![0x22; 32],
        },
    };
    let remote = core::net::SocketAddr::from((Ipv4Addr::LOCALHOST, 5555));
    let id = daemon
        .state()
        .register_fast_path_session(&handshake, remote, false, true)
        .unwrap();
    assert_eq!(id, "5a".repeat(16));
    daemon
        .state()
        .update_fast_path_path(&id, true, false)
        .unwrap();
    let rows = daemon.state().fast_path_sessions().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].path, "direct");
    assert_eq!(rows[0].remote, "127.0.0.1:5555");
    let status = daemon
        .api()
        .get_node_status(GetNodeStatusRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(status.active_peers, 1);
    let snapshot = daemon.state().diagnostics_snapshot().unwrap();
    let subsystem = snapshot
        .subsystems
        .iter()
        .find(|subsystem| subsystem.name == "fast-path")
        .unwrap();
    assert_eq!(subsystem.status, "ok");
    assert!(subsystem.detail.contains("sessions=1"));
    assert_eq!(daemon.state().stop_all_fast_path_sessions().unwrap(), 1);
    daemon.state().stop_fast_path_session(&id).unwrap();
    assert!(daemon.state().remove_fast_path_session(&id).unwrap());
    assert!(!daemon.state().remove_fast_path_session(&id).unwrap());
    let status = daemon
        .api()
        .get_node_status(GetNodeStatusRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert_eq!(status.active_peers, 0);
    let snapshot = daemon.state().diagnostics_snapshot().unwrap();
    let subsystem = snapshot
        .subsystems
        .iter()
        .find(|subsystem| subsystem.name == "fast-path")
        .unwrap();
    assert_eq!(subsystem.status, "disabled");
}
