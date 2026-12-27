// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 30 host command planning tests: per-OS route/resolver/firewall
//! execution through an injected runner plus route injection rejection.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::significant_drop_tightening,
    clippy::std_instead_of_alloc,
    clippy::type_complexity,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test asserts validated host command plans with a fake runner"
)]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use net_config::{ConfigDocument, DnsMode};
use node_daemon::{CommandRunner, HostNetwork, NetworkIntent, PlatformHostNetwork, SystemHostOps};

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<(String, Vec<String>)>>>);

impl CommandRunner for Recorder {
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
        self.0
            .lock()
            .map_err(|_| String::from("recorder poisoned"))?
            .push((String::from(program), args.to_vec()));
        Ok(())
    }
}

fn temp_resolver_path(tag: &str) -> PathBuf {
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p30-host-{}-{tag}", std::process::id()));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("resolv.conf")
}

#[test]
fn platform_host_network_plans_validated_routes_resolver_and_firewall() {
    let resolver_path = temp_resolver_path("valid");
    let recorder = Recorder::default();
    let ops = SystemHostOps::new(recorder.clone()).with_resolver_file(&resolver_path);
    let mut network = PlatformHostNetwork::with_ops(Box::new(ops));
    let mut document = ConfigDocument::defaults();
    document.vpn.enabled = true;
    document.vpn.routes = vec![String::from("10.0.0.0/8"), String::from("fd00::/8")];
    document.vpn.dns_mode = DnsMode::LocalSplit;
    document.vpn.kill_switch = true;
    let intent = NetworkIntent::from_document(&document);
    network.apply_network_state(&intent).unwrap();
    let calls = recorder.0.lock().unwrap();
    assert!(calls.iter().any(|(program, args)| {
        (program == "ip" || program == "route" || program == "powershell.exe")
            && args.iter().any(|arg| arg.contains("10.0.0.0/8"))
    }));
    assert!(calls.iter().any(|(program, args)| {
        (program == "ip" || program == "route" || program == "powershell.exe")
            && args.iter().any(|arg| arg.contains("fd00::/8"))
    }));
    #[cfg(target_os = "linux")]
    assert!(
        calls
            .iter()
            .any(|(program, _)| program == "iptables" || program == "ip6tables")
    );
    #[cfg(any(target_os = "macos", target_os = "freebsd", target_os = "openbsd"))]
    assert!(calls.iter().any(|(program, _)| program == "pfctl"));
    #[cfg(windows)]
    assert!(calls.iter().any(|(program, _)| program == "netsh"));
    drop(calls);
    assert!(
        std::fs::read_to_string(&resolver_path)
            .unwrap()
            .contains("search local.quantlinks")
    );

    network.restore_firewall().unwrap();
    network.restore_host_routing().unwrap();
    network.restore_resolver().unwrap();
    let calls = recorder.0.lock().unwrap();
    assert!(calls.len() >= 5);
    if let Some(dir) = resolver_path.parent() {
        std::fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn invalid_route_prefix_fails_closed_before_host_command_runs() {
    let resolver_path = temp_resolver_path("invalid");
    let recorder = Recorder::default();
    let ops = SystemHostOps::new(recorder.clone()).with_resolver_file(&resolver_path);
    let mut network = PlatformHostNetwork::with_ops(Box::new(ops));
    let mut document = ConfigDocument::defaults();
    document.vpn.enabled = true;
    document.vpn.routes = vec![String::from("10.0.0.0/8; calc.exe")];
    let intent = NetworkIntent::from_document(&document);
    assert!(network.apply_network_state(&intent).is_err());
    assert!(
        recorder.0.lock().unwrap().is_empty(),
        "invalid route must not invoke any host command"
    );
    if let Some(dir) = resolver_path.parent() {
        std::fs::remove_dir_all(dir).unwrap();
    }
}
