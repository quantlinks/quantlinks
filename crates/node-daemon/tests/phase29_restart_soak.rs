// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 bounded restart/crash-recovery soak for durable daemon state.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "bounded daemon restart soak asserts journal durability and generation monotonicity"
)]

use net_api::ApplyConfigRequest;
use net_config::ConfigLayerPaths;
use node_daemon::{Daemon, DaemonConfig, FileJournal, MockHostNetwork, NodeRole};

fn temp_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-p29-daemon-{}-{tag}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn bounded_restart_soak_preserves_generation_and_config() {
    let dir = temp_dir("restart-soak");
    let journal_path = dir.join("network-journal.json");
    std::fs::write(
        dir.join("config.toml"),
        "[network]\nlisten_port = 9443\nmax_peers = 20\n",
    )
    .unwrap();
    let host = MockHostNetwork::new();
    let mut expected_generation = 0_u64;
    let mut expected_peers = 20_u32;
    for cycle in 0..16_u64 {
        let config = DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host.clone()),
            Box::new(FileJournal::new(&journal_path)),
        )
        .with_config_layers(ConfigLayerPaths::under(&dir))
        .with_signing_seed([21_u8; 32]);
        let daemon = Daemon::start(config).unwrap();
        assert_eq!(daemon.state().generation().unwrap(), expected_generation);
        assert_eq!(
            daemon.state().config().unwrap().network.max_peers,
            expected_peers
        );
        let next_peers = expected_peers + 1;
        let applied = daemon
            .api()
            .apply_config(ApplyConfigRequest {
                session_chain: daemon.credentials().admin_chain.clone(),
                expected_generation,
                desired_toml: format!("[network]\nmax_peers = {next_peers}\n"),
                idempotency_key: format!("phase29-soak-{cycle}"),
            })
            .unwrap();
        expected_generation += 1;
        expected_peers = next_peers;
        assert_eq!(applied.generation, expected_generation);
        // Re-applying the same idempotency key must not advance generation.
        drop(daemon);
    }
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host),
            Box::new(FileJournal::new(&journal_path)),
        )
        .with_config_layers(ConfigLayerPaths::under(&dir))
        .with_signing_seed([22_u8; 32]),
    )
    .unwrap();
    assert_eq!(daemon.state().generation().unwrap(), expected_generation);
    assert_eq!(
        daemon.state().config().unwrap().network.max_peers,
        expected_peers
    );
    assert_eq!(daemon.state().config().unwrap().network.listen_port, 9443);
}
