// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 26 resolver ownership tests: live file-backed OS resolver
//! configuration, crash-safe backup/restore, mode switching, and daemon
//! integration through `PlatformHostNetwork`.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert crash-safe resolver ownership with temporary files"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use std::path::PathBuf;

use net_config::DnsMode;
use node_daemon::{
    CommandRunner, HostNetwork, PlatformHostNetwork, PlatformHostOps, SystemHostOps,
};

struct NoopRunner;

impl CommandRunner for NoopRunner {
    fn run(&mut self, program: &str, args: &[String]) -> Result<(), String> {
        Err(format!("unexpected host command {program} {args:?}"))
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p26-resolver-{}-{tag}",
        std::process::id()
    ));
    let _removed = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn backup_path(path: &std::path::Path) -> PathBuf {
    let mut name = path.as_os_str().to_os_string();
    name.push(".quantlinks-backup");
    PathBuf::from(name)
}

#[test]
fn file_resolver_owns_switches_and_restores_original_configuration() {
    let dir = temp_dir("file");
    let path = dir.join("resolv.conf");
    let backup = backup_path(&path);
    let original = "nameserver 192.0.2.10\nsearch corp.example\n";
    std::fs::write(&path, original).unwrap();

    let mut ops = SystemHostOps::new(NoopRunner).with_resolver_file(&path);
    ops.apply_resolver(DnsMode::LocalSplit).unwrap();
    let local = std::fs::read_to_string(&path).unwrap();
    assert!(local.contains("# quantlinks tunnel resolver"));
    assert!(local.contains("# target "));
    assert!(local.contains("search local.quantlinks"));
    assert!(local.contains("nameserver 127.0.0.53"));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);

    // Re-applying the same mode is idempotent and preserves the backup.
    ops.apply_resolver(DnsMode::LocalSplit).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), local);

    ops.apply_resolver(DnsMode::Remote).unwrap();
    let remote = std::fs::read_to_string(&path).unwrap();
    assert!(remote.contains("search remote.quantlinks"));
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);

    // Disabled restores the original file and removes the backup.
    ops.apply_resolver(DnsMode::Disabled).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert!(!backup.exists());

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn resolver_crash_backup_is_repaired_on_next_start_and_daemon_restore() {
    let dir = temp_dir("crash");
    let path = dir.join("resolv.conf");
    let backup = backup_path(&path);
    let original = "nameserver 203.0.113.53\n";
    std::fs::write(&path, original).unwrap();

    // Simulate a daemon crash while tunnel resolver ownership is active: the
    // in-memory manager is dropped without restoring the host configuration.
    {
        let mut crashed = SystemHostOps::new(NoopRunner).with_resolver_file(&path);
        crashed.apply_resolver(DnsMode::LocalSplit).unwrap();
        assert_ne!(std::fs::read_to_string(&path).unwrap(), original);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);
    }

    // A fresh daemon process repairs the orphaned configuration when it
    // reconciles to disabled resolver mode.
    let recovered = SystemHostOps::new(NoopRunner).with_resolver_file(&path);
    let mut network = PlatformHostNetwork::with_ops(Box::new(recovered));
    network.restore_resolver().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);
    assert_eq!(network.snapshot().unwrap().resolver, DnsMode::Disabled);
    assert!(!backup.exists());

    // Applying through the host network object wires resolver mode and restore.
    let ops = SystemHostOps::new(NoopRunner).with_resolver_file(&path);
    let mut active_network = PlatformHostNetwork::with_ops(Box::new(ops));
    let mut document = net_config::ConfigDocument::defaults();
    document.vpn.enabled = true;
    document.vpn.dns_mode = DnsMode::Remote;
    let intent = node_daemon::NetworkIntent::from_document(&document);
    active_network.apply_network_state(&intent).unwrap();
    assert_eq!(active_network.snapshot().unwrap().resolver, DnsMode::Remote);
    assert!(
        std::fs::read_to_string(&path)
            .unwrap()
            .contains("search remote.quantlinks")
    );
    active_network.restore_resolver().unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), original);

    std::fs::remove_dir_all(dir).unwrap();
}
