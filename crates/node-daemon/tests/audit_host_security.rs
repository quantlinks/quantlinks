// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Regression tests for audit fixes: secure pf rules temp files, live host
//! observation, resolver sandbox paths, log-tail redaction, and ingest packaging.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::significant_drop_tightening,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests exercise deterministic fake host command runners and temporary files"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use std::path::PathBuf;
use std::sync::Mutex;

use net_api::{ApplyConfigRequest, EmergencyStopRequest, LeakTestRequest, LogTailRequest};
use net_config::{ConfigDocument, DnsMode};
use node_daemon::{
    CommandRunner, Daemon, DaemonConfig, Doctor, FileJournal, HostNetwork, MemoryJournal,
    NetworkIntent, NodeRole, PlatformHostNetwork, SystemHostOps,
};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-audit-host-{}-{tag}",
        std::process::id()
    ));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[derive(Default)]
struct FakeHostState {
    firewall_enabled: bool,
    route_present: bool,
    fail_queries: bool,
    route: String,
    commands: Vec<(String, Vec<String>)>,
}

struct FakeHostRunner {
    state: Arc<Mutex<FakeHostState>>,
}

impl CommandRunner for FakeHostRunner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| String::from("fake host state lock poisoned"))?;
        state.commands.push((String::from(program), args.to_vec()));
        Ok(())
    }

    fn query(&mut self, program: &str, args: &[String]) -> Result<Option<String>, String> {
        let mut state = self
            .state
            .lock()
            .map_err(|_| String::from("fake host state lock poisoned"))?;
        state.commands.push((String::from(program), args.to_vec()));
        if state.fail_queries {
            return Err(String::from("scripted host query failure"));
        }
        let output = match program {
            "iptables" | "ip6tables" => {
                if state.firewall_enabled {
                    String::from(
                        "-N QUANTLINKS_KS\n-A QUANTLINKS_KS -j DROP\n-A OUTPUT -j QUANTLINKS_KS\n-A FORWARD -j QUANTLINKS_KS\n-P OUTPUT ACCEPT\n",
                    )
                } else {
                    String::from("-P OUTPUT ACCEPT\n-P FORWARD ACCEPT\n")
                }
            }
            "pfctl" => {
                if state.firewall_enabled {
                    String::from("block drop all\npass quick on lo0 all\npass quick on utun all\n")
                } else {
                    String::new()
                }
            }
            "ip" => {
                if args.iter().any(|arg| arg == "-6") {
                    if state.route_present && state.route.contains(':') {
                        format!("{} via fe80::1 dev tun0\n", state.route)
                    } else {
                        String::new()
                    }
                } else if state.route_present && state.route.contains('.') {
                    format!("{} via 192.0.2.1 dev tun0\n", state.route)
                } else {
                    String::new()
                }
            }
            "netstat" => {
                let v6 = args.iter().any(|arg| arg == "inet6");
                if state.route_present && v6 == state.route.contains(':') {
                    format!("{} 192.0.2.1 UGSc tun0\n", state.route)
                } else {
                    String::from("default 192.168.1.1 UGScg en0\n")
                }
            }
            "powershell.exe" => {
                if args.iter().any(|arg| arg.contains("Get-NetFirewallRule")) {
                    if state.firewall_enabled {
                        String::from("enabled\n")
                    } else {
                        String::from("disabled\n")
                    }
                } else if args.iter().any(|arg| arg.contains("Get-NetRoute")) {
                    if state.route_present {
                        format!("{}\n", state.route)
                    } else {
                        String::new()
                    }
                } else {
                    String::new()
                }
            }
            _ => String::new(),
        };
        Ok(Some(output))
    }
}

#[test]
fn platform_host_observes_live_state_and_fails_closed() {
    let dir = temp_dir("observe");
    let resolver_path = dir.join("resolv.conf");
    let original = "nameserver 192.0.2.53\n";
    std::fs::write(&resolver_path, original).unwrap();
    let state = Arc::new(Mutex::new(FakeHostState {
        route: String::from("10.1.0.0/16"),
        ..FakeHostState::default()
    }));
    let ops = SystemHostOps::new(FakeHostRunner {
        state: Arc::clone(&state),
    })
    .with_resolver_file(&resolver_path);
    let mut network = PlatformHostNetwork::with_ops(Box::new(ops));
    let mut document = ConfigDocument::defaults();
    document.vpn.enabled = true;
    document.vpn.routes = vec![String::from("10.1.0.0/16")];
    document.vpn.dns_mode = DnsMode::LocalSplit;
    document.vpn.kill_switch = true;
    let intent = NetworkIntent::from_document(&document);
    network.apply_network_state(&intent).unwrap();
    {
        let mut guard = state.lock().unwrap();
        guard.firewall_enabled = true;
        guard.route_present = true;
    }

    let live = network.snapshot().unwrap();
    assert_eq!(live.routes, intent.routes);
    assert_eq!(live.resolver, DnsMode::LocalSplit);
    assert!(live.firewall_enabled);

    let journal_path = dir.join("network-journal.json");
    let journal_json = serde_json::json!({
        "generation": 1,
        "intent": intent,
    });
    std::fs::write(&journal_path, serde_json::to_vec(&journal_json).unwrap()).unwrap();
    let journal = FileJournal::new(&journal_path);
    assert!(Doctor::inspect(&network, &journal).unwrap().healthy);

    // Simulate external removal/flush of the programmed host state.
    {
        let mut guard = state.lock().unwrap();
        guard.firewall_enabled = false;
        guard.route_present = false;
    }
    std::fs::write(&resolver_path, original).unwrap();
    let flushed = network.snapshot().unwrap();
    assert!(flushed.routes.is_empty());
    assert_eq!(flushed.resolver, DnsMode::Disabled);
    assert!(!flushed.firewall_enabled);
    assert!(!Doctor::inspect(&network, &journal).unwrap().healthy);

    // Query failures must fail closed instead of falling back to in-memory state.
    state.lock().unwrap().fail_queries = true;
    assert!(network.snapshot().is_err());
    assert!(Doctor::inspect(&network, &journal).is_err());
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn unarmed_host_tolerates_unavailable_firewall_query() {
    let dir = temp_dir("unarmed");
    let resolver_path = dir.join("resolv.conf");
    std::fs::write(&resolver_path, b"nameserver 192.0.2.55\n").unwrap();
    let state = Arc::new(Mutex::new(FakeHostState {
        fail_queries: true,
        ..FakeHostState::default()
    }));
    let ops = SystemHostOps::new(FakeHostRunner {
        state: Arc::clone(&state),
    })
    .with_resolver_file(&resolver_path);
    let mut network = PlatformHostNetwork::with_ops(Box::new(ops));
    let intent = NetworkIntent::from_document(&ConfigDocument::defaults());
    network.apply_network_state(&intent).unwrap();
    let snapshot = network.snapshot().unwrap();
    assert!(!snapshot.firewall_enabled);
    assert!(snapshot.routes.is_empty());
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn daemon_leak_test_uses_live_host_state() {
    let dir = temp_dir("leak");
    let resolver_path = dir.join("resolv.conf");
    let original = "nameserver 192.0.2.54\n";
    std::fs::write(&resolver_path, original).unwrap();
    let state = Arc::new(Mutex::new(FakeHostState {
        route: String::from("10.2.0.0/16"),
        ..FakeHostState::default()
    }));
    let ops = SystemHostOps::new(FakeHostRunner {
        state: Arc::clone(&state),
    })
    .with_resolver_file(&resolver_path);
    let host = PlatformHostNetwork::with_ops(Box::new(ops));
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([41_u8; 32]),
    )
    .unwrap();
    daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from(
                "[vpn]\nenabled = true\nroutes = [\"10.2.0.0/16\"]\ndns_mode = \"remote\"\nkill_switch = true\n",
            ),
            idempotency_key: String::from("audit-live-leak"),
        })
        .unwrap();
    {
        let mut guard = state.lock().unwrap();
        guard.firewall_enabled = true;
        guard.route_present = true;
    }
    let live = daemon
        .api()
        .leak_test(LeakTestRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(live.checks.iter().all(|check| check.passed));

    {
        let mut guard = state.lock().unwrap();
        guard.firewall_enabled = false;
        guard.route_present = false;
    }
    std::fs::write(&resolver_path, original).unwrap();
    let flushed = daemon
        .api()
        .leak_test(LeakTestRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    assert!(!flushed.passed);
    for name in [
        "kill_switch_firewall",
        "route_isolation",
        "resolver_scoping",
    ] {
        let check = flushed
            .checks
            .iter()
            .find(|check| check.name == name)
            .unwrap();
        assert!(!check.passed, "{name} should fail after external flush");
        if name == "resolver_scoping" {
            assert!(
                check.detail.contains("not active on the host"),
                "unexpected resolver failure detail: {}",
                check.detail
            );
        }
    }

    state.lock().unwrap().fail_queries = true;
    assert!(
        daemon
            .api()
            .leak_test(LeakTestRequest {
                session_chain: daemon.credentials().read_only_chain.clone(),
            })
            .is_err()
    );
    drop(daemon);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn daemon_leak_test_requires_configured_matching_resolver() {
    let dir = temp_dir("leak-resolver-config");
    let resolver_path = dir.join("resolv.conf");
    std::fs::write(&resolver_path, b"nameserver 192.0.2.56\n").unwrap();
    let state = Arc::new(Mutex::new(FakeHostState::default()));
    let ops = SystemHostOps::new(FakeHostRunner {
        state: Arc::clone(&state),
    })
    .with_resolver_file(&resolver_path);
    let host = PlatformHostNetwork::with_ops(Box::new(ops));
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([43_u8; 32]),
    )
    .unwrap();
    daemon
        .api()
        .apply_config(ApplyConfigRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            expected_generation: 0,
            desired_toml: String::from(
                "[vpn]\nenabled = true\ndns_mode = \"disabled\"\nkill_switch = false\n",
            ),
            idempotency_key: String::from("audit-live-leak-disabled-dns"),
        })
        .unwrap();
    let report = daemon
        .api()
        .leak_test(LeakTestRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
        })
        .unwrap();
    let resolver = report
        .checks
        .iter()
        .find(|check| check.name == "resolver_scoping")
        .unwrap();
    assert!(!resolver.passed);
    assert!(
        resolver.detail.contains("vpn.dns_mode is disabled"),
        "unexpected disabled-dns detail: {}",
        resolver.detail
    );
    drop(daemon);
    let _removed = std::fs::remove_dir_all(&dir);
}

#[test]
fn log_tail_returns_redacted_lines_and_preserves_bound() {
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(node_daemon::MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([42_u8; 32]),
    )
    .unwrap();
    daemon
        .api()
        .emergency_stop(EmergencyStopRequest {
            session_chain: daemon.credentials().admin_chain.clone(),
            reason: String::from("leak Bearer launch-secret"),
            idempotency_key: String::from("audit-log-redact"),
        })
        .unwrap();
    let response = daemon
        .api()
        .log_tail(LogTailRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
            max_lines: 1,
        })
        .unwrap();
    assert_eq!(response.lines.len(), 1);
    assert!(response.dropped_lines >= 1);
    let joined = response
        .lines
        .iter()
        .map(|line| line.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        !joined.contains("launch-secret"),
        "log tail leaked: {joined}"
    );
    assert!(
        joined.contains("REDACTED"),
        "expected redaction marker: {joined}"
    );
    let all = daemon
        .api()
        .log_tail(LogTailRequest {
            session_chain: daemon.credentials().read_only_chain.clone(),
            max_lines: 100,
        })
        .unwrap();
    let joined_all = all
        .lines
        .iter()
        .map(|line| line.message.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(!joined_all.contains("launch-secret"));
}

#[test]
fn netd_systemd_unit_scopes_resolver_paths_without_writable_etc() {
    let unit = include_str!("../../../packaging/systemd/quantlinks-netd.service");
    let read_write = unit
        .lines()
        .find(|line| line.starts_with("ReadWritePaths="))
        .expect("systemd unit must declare ReadWritePaths");
    for required in ["/etc/resolv.conf", "/etc/resolv.conf.quantlinks-backup"] {
        assert!(
            read_write.split_whitespace().any(|path| path == required),
            "ReadWritePaths missing resolver path {required}: {read_write}"
        );
    }
    assert!(
        !read_write.split_whitespace().any(|path| path == "/etc"),
        "ReadWritePaths must not expose all of /etc: {read_write}"
    );
    let linux = include_str!("../../../packaging/linux/build-release.sh");
    assert!(
        linux.contains(
            "chown quantlinks:quantlinks /etc/resolv.conf /etc/resolv.conf.quantlinks-backup"
        ),
        "Linux packaging must provision scoped resolver file ownership"
    );
}

#[test]
fn release_packaging_includes_telemetry_ingest_binary() {
    let linux = include_str!("../../../packaging/linux/build-release.sh");
    let macos = include_str!("../../../packaging/macos/build-universal.sh");
    let windows = include_str!("../../../packaging/windows/build-release.ps1");
    let smoke = include_str!("../../../scripts/release/smoke-package.sh");
    let reproducible = include_str!("../../../scripts/release/verify-reproducible.sh");
    for (name, script) in [
        ("linux", linux),
        ("macos", macos),
        ("windows", windows),
        ("verify-reproducible", reproducible),
    ] {
        assert!(
            script.contains("-p") && script.contains("net-telemetry-collector"),
            "{name} script must build net-telemetry-collector"
        );
    }
    for (name, script) in [
        ("linux", linux),
        ("macos", macos),
        ("windows", windows),
        ("smoke", smoke),
        ("verify-reproducible", reproducible),
    ] {
        let binary = if name == "windows" {
            "quantlinks-telemetry-ingest.exe"
        } else {
            "quantlinks-telemetry-ingest"
        };
        assert!(
            script.contains(binary),
            "{name} script must stage/check {binary}"
        );
    }
    assert!(
        smoke.contains("telemetry-ingest"),
        "smoke script must smoke-test telemetry-ingest"
    );
    assert!(
        reproducible.contains("net-telemetry-collector"),
        "reproducibility script must include net-telemetry-collector by default"
    );
}

#[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
#[test]
fn pf_kill_switch_rules_avoid_predictable_temp_symlink() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    use node_daemon::PlatformHostOps;

    #[derive(Default)]
    struct PfState {
        rules_path: Option<PathBuf>,
        file_mode: u32,
        dir_mode: u32,
        contents: String,
    }

    struct PfRunner {
        state: Arc<Mutex<PfState>>,
    }

    impl CommandRunner for PfRunner {
        fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
            if program != "pfctl" {
                return Ok(());
            }
            if let Some(index) = args.iter().position(|arg| arg == "-f") {
                let path_arg = args
                    .get(index + 1)
                    .ok_or_else(|| String::from("missing pf rules path"))?;
                let path = PathBuf::from(path_arg);
                let metadata = std::fs::metadata(&path)
                    .map_err(|error| format!("pf rules file missing: {error}"))?;
                let parent = path
                    .parent()
                    .ok_or_else(|| String::from("pf rules path has no parent"))?;
                let parent_metadata = std::fs::metadata(parent)
                    .map_err(|error| format!("pf rules dir missing: {error}"))?;
                let contents = std::fs::read_to_string(&path)
                    .map_err(|error| format!("cannot read rules: {error}"))?;
                let mut state = self
                    .state
                    .lock()
                    .map_err(|_| String::from("pf state lock poisoned"))?;
                state.rules_path = Some(path);
                state.file_mode = metadata.permissions().mode() & 0o777;
                state.dir_mode = parent_metadata.permissions().mode() & 0o777;
                state.contents = contents;
            }
            Ok(())
        }
    }

    let dir = temp_dir("pf");
    let resolver_path = dir.join("resolv.conf");
    let victim = dir.join("victim.conf");
    std::fs::write(&victim, b"original-root-owned-file\n").unwrap();
    let legacy_path = std::env::temp_dir().join(format!(
        "quantlinks-pf-killswitch-{}.conf",
        std::process::id()
    ));
    let _removed_legacy = std::fs::remove_file(&legacy_path);
    symlink(&victim, &legacy_path).unwrap();
    let state = Arc::new(Mutex::new(PfState::default()));
    let mut ops = SystemHostOps::new(PfRunner {
        state: Arc::clone(&state),
    })
    .with_resolver_file(&resolver_path);
    ops.apply_firewall(true).unwrap();
    assert_eq!(
        std::fs::read_to_string(&victim).unwrap(),
        "original-root-owned-file\n",
        "pf rule write must not follow a predictable temp symlink"
    );
    let snapshot = {
        let guard = state.lock().unwrap();
        assert_eq!(guard.file_mode, 0o600);
        assert_eq!(guard.dir_mode, 0o700);
        assert!(guard.contents.contains("block drop all"));
        let dir_name = guard
            .rules_path
            .as_ref()
            .and_then(|path| path.parent())
            .and_then(|parent| parent.file_name())
            .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
        assert!(
            dir_name.starts_with("quantlinks-pf-"),
            "rules must live in a private child directory: {dir_name}"
        );
        guard.rules_path.clone().unwrap()
    };
    assert!(
        !snapshot.exists(),
        "pf rules file must be cleaned up after apply"
    );
    if let Some(parent) = snapshot.parent() {
        assert!(
            !parent.exists(),
            "private pf rules directory must be cleaned up after apply"
        );
    }
    let _removed_link = std::fs::remove_file(&legacy_path);
    let _removed_dir = std::fs::remove_dir_all(&dir);
}
