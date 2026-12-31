// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Harness for multi-daemon workflow tests over loopback UDP.
#![allow(
    dead_code,
    unreachable_pub,
    missing_debug_implementations,
    clippy::arbitrary_source_item_ordering,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::missing_const_for_fn,
    clippy::arithmetic_side_effects,
    clippy::as_conversions,
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::panic_in_result_fn,
    clippy::wildcard_imports,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::assert_is_empty,
    reason = "each test binary uses part of the harness"
)]

use std::path::PathBuf;
use std::time::{Duration, Instant};

use net_config::ConfigDocument;
use net_keystore::{MemoryOsStore, UnlockPolicy};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, DaemonState, IdentityBackend, IdentityCustody,
    MemoryJournal, MockHostNetwork, NodeRole,
};
use serde_json::{Value, json};

pub struct Node {
    pub daemon: Option<Daemon>,
    pub id: String,
    pub dir: PathBuf,
    pub config: ConfigDocument,
    store: MemoryOsStore,
    pub gates: bool,
}

pub struct Net {
    pub nodes: Vec<Node>,
    root: PathBuf,
}

fn identity() -> (MemoryOsStore, String) {
    let store = MemoryOsStore::new();
    let custody = IdentityCustody::bootstrap_with_backend(
        NodeRole::Desktop,
        UnlockPolicy::default(),
        1_000_000,
        None,
        IdentityBackend::MemoryStore(store.clone()),
    )
    .unwrap();
    let key = custody.node_public_key_bytes().unwrap();
    let id = net_mesh::EndpointId::from_public_key(&key)
        .unwrap()
        .to_string();
    (store, id)
}

impl Net {
    /// Starts `count` fully meshed nodes that know each other as contacts.
    pub fn start(tag: &str, count: usize) -> Self {
        let net = Self::start_with(tag, count, |_| {});
        net.befriend();
        net
    }

    /// Starts `count` fully meshed nodes without contacts.
    pub fn start_with(tag: &str, count: usize, tweak: impl Fn(&mut ConfigDocument)) -> Self {
        let root = std::env::temp_dir().join(format!("ql-wf-{}-{tag}", std::process::id()));
        let _removed = std::fs::remove_dir_all(&root);
        // Generate identities while holding each UDP port reservation, then
        // release only the port the next node is about to bind. This prevents
        // parallel test binaries from being handed the same ephemeral port.
        let ids: Vec<_> = (0..count).map(|_| identity()).collect();
        let mut sockets: Vec<_> = (0..count)
            .map(|_| std::net::UdpSocket::bind("127.0.0.1:0").unwrap())
            .collect();
        let ports: Vec<u16> = sockets
            .iter()
            .map(|s| s.local_addr().unwrap().port())
            .collect();
        let mut nodes = Vec::new();
        for index in 0..count {
            let dir = root.join(format!("n{index}"));
            std::fs::create_dir_all(&dir).unwrap();
            let mut config = ConfigDocument::defaults();
            config.node.role = NodeRole::Desktop.to_config_role();
            config.node.display_name = Some(format!("node{index}"));
            config.store_forward.location = Some(dir.join("store-forward").display().to_string());
            if count > 1 {
                config.messaging.udp_bind = Some(format!("127.0.0.1:{}", ports[index]));
                config.messaging.poll_interval_ms = 10;
                for other in (0..count).filter(|o| *o != index) {
                    config
                        .messaging
                        .udp_peers
                        .push(format!("127.0.0.1:{}", ports[other]));
                    config.messaging.udp_peer_ids.push(ids[other].1.clone());
                }
            }
            tweak(&mut config);
            drop(sockets.remove(0));
            let mut node = Node {
                daemon: None,
                id: ids[index].1.clone(),
                dir,
                config,
                store: ids[index].0.clone(),
                gates: true,
            };
            node.start();
            nodes.push(node);
        }
        let net = Self { nodes, root };
        net.wait_online();
        net
    }

    pub fn befriend(&self) {
        for a in &self.nodes {
            for (index, b) in self.nodes.iter().enumerate() {
                if a.id != b.id {
                    a.state()
                        .upsert_contact(&b.id, &format!("node{index}"), "", &b.id, 1_000)
                        .unwrap();
                }
            }
        }
    }

    pub fn wait_online(&self) {
        for a in &self.nodes {
            for b in &self.nodes {
                if a.id != b.id {
                    a.wait_online(&b.id);
                }
            }
        }
    }
}

impl std::ops::Index<usize> for Net {
    type Output = Node;
    fn index(&self, index: usize) -> &Node {
        &self.nodes[index]
    }
}

impl std::ops::IndexMut<usize> for Net {
    fn index_mut(&mut self, index: usize) -> &mut Node {
        &mut self.nodes[index]
    }
}

impl Drop for Net {
    fn drop(&mut self) {
        for node in &mut self.nodes {
            node.stop();
        }
        let _removed = std::fs::remove_dir_all(&self.root);
    }
}

impl Node {
    pub fn start(&mut self) {
        let config = DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_document(self.config.clone())
        .with_identity_backend(IdentityBackend::MemoryStore(self.store.clone()))
        .with_state_dir(&self.dir)
        .with_live_clock()
        .with_development_gates(self.gates);
        self.daemon = Some(Daemon::start(config).unwrap());
    }

    pub fn stop(&mut self) {
        if let Some(daemon) = self.daemon.take() {
            let _steps = daemon.state().shutdown_all();
        }
    }

    pub fn restart(&mut self) {
        self.stop();
        self.start();
    }

    pub fn daemon(&self) -> &Daemon {
        self.daemon.as_ref().unwrap()
    }

    pub fn state(&self) -> &DaemonState {
        self.daemon().state()
    }

    pub fn try_call(&self, op: &str, args: Value) -> Result<Value, DaemonError> {
        self.state().workflow(op, args, &[]).map(|(value, _)| value)
    }

    #[track_caller]
    pub fn call(&self, op: &str, args: Value) -> Value {
        match self.try_call(op, args) {
            Ok(value) => value,
            Err(error) => panic!("{op} failed: {error}"),
        }
    }

    #[track_caller]
    pub fn call_bytes(&self, op: &str, args: Value, payload: &[u8]) -> (Value, Vec<u8>) {
        match self.state().workflow(op, args, payload) {
            Ok(value) => value,
            Err(error) => panic!("{op} failed: {error}"),
        }
    }

    pub fn wait_online(&self, peer: &str) {
        let deadline = Instant::now() + Duration::from_secs(40);
        loop {
            let status = self.call("system.status", json!({}));
            if status["peers"]
                .as_array()
                .unwrap()
                .iter()
                .any(|p| p["peer"] == peer && p["state"] == "online")
            {
                return;
            }
            assert!(
                Instant::now() < deadline,
                "timed out waiting for peer {peer} online; me={} status={status} diagnostics={}",
                self.id,
                self.state().diagnostics_snapshot().map_or_else(
                    |error| error.to_string(),
                    |snapshot| format!("{snapshot:?}"),
                )
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub fn requests(&self) -> Vec<Value> {
        self.call("requests.list", json!({}))["requests"]
            .as_array()
            .unwrap()
            .clone()
    }

    /// Waits for a pending request of `kind`.
    pub fn wait_request(&self, kind: &str) -> Value {
        wait(kind, || {
            self.requests()
                .into_iter()
                .find(|r| r["kind"] == kind && r["state"] == "pending")
        })
    }

    pub fn accept(&self, kind: &str) {
        let request = self.wait_request(kind);
        self.call("requests.accept", json!({ "id": request["id"] }));
    }

    pub fn decline(&self, kind: &str) {
        let request = self.wait_request(kind);
        self.call("requests.decline", json!({ "id": request["id"] }));
    }
}

#[track_caller]
pub fn wait<T>(what: &str, mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(40);
    loop {
        if let Some(value) = probe() {
            return value;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}
