// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Host network programming abstraction and deterministic mock interface.

use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt;
use std::sync::Mutex;

use net_config::{ConfigDocument, DnsMode};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Intended host network state derived from configuration.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NetworkIntent {
    /// VPN route prefixes to install.
    pub routes: Vec<String>,
    /// Resolver mode to configure.
    pub resolver: DnsMode,
    /// Whether the VPN kill-switch firewall should be active.
    pub firewall_enabled: bool,
    /// Preferred VPN exit-node mesh endpoint (empty lets the daemon choose).
    #[serde(default)]
    pub exit_node: String,
}

impl NetworkIntent {
    /// Builds the desired host intent from a validated configuration document.
    #[must_use]
    pub fn from_document(document: &ConfigDocument) -> Self {
        if document.vpn.enabled {
            let mut routes = document.vpn.routes.clone();
            routes.sort_unstable();
            routes.dedup();
            Self {
                routes,
                resolver: document.vpn.dns_mode,
                firewall_enabled: document.vpn.kill_switch,
                exit_node: document.vpn.exit_node.clone(),
            }
        } else {
            Self {
                routes: Vec::new(),
                resolver: DnsMode::Disabled,
                firewall_enabled: false,
                exit_node: String::new(),
            }
        }
    }

    /// Returns an empty host intent.
    #[must_use]
    pub const fn empty() -> Self {
        Self {
            routes: Vec::new(),
            resolver: DnsMode::Disabled,
            firewall_enabled: false,
            exit_node: String::new(),
        }
    }
}

/// Snapshot of current host network and runtime interface state.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HostNetworkSnapshot {
    /// Installed routes.
    pub routes: Vec<String>,
    /// Active resolver mode.
    pub resolver: DnsMode,
    /// Firewall kill-switch state.
    pub firewall_enabled: bool,
    /// Preferred VPN exit-node mesh endpoint observed from the last apply.
    #[serde(default)]
    pub exit_node: String,
    /// Active transfer count.
    pub active_transfers: usize,
    /// Active tunnel identifiers.
    pub tunnels: Vec<String>,
    /// Whether services/addresses are announced.
    pub announced: bool,
    /// Transmit queue depth.
    pub transmit_queue_depth: usize,
}

impl HostNetworkSnapshot {
    /// Compares only host network programming fields with an intent.
    #[must_use]
    pub fn network_matches(&self, intent: &NetworkIntent) -> bool {
        self.routes == intent.routes
            && self.resolver == intent.resolver
            && self.firewall_enabled == intent.firewall_enabled
            && self.exit_node == intent.exit_node
    }
}

/// Privileged host network interface used by plan/apply, reconciliation, and
/// emergency stop. Tests inject [`MockHostNetwork`].
pub trait HostNetwork: Send {
    /// Programs routes, resolver, and firewall to match the intent.
    ///
    /// # Errors
    ///
    /// Returns an error if the host programming operation fails.
    fn apply_network_state(&mut self, intent: &NetworkIntent) -> Result<(), DaemonError>;
    /// Returns a snapshot of host/runtime interface state.
    ///
    /// # Errors
    ///
    /// Returns an error if host state cannot be read.
    fn snapshot(&self) -> Result<HostNetworkSnapshot, DaemonError>;
    /// Aborts active transfers.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn abort_transfers(&mut self) -> Result<(), String>;
    /// Requests teardown of tunnels.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn teardown_tunnels(&mut self) -> Result<(), String>;
    /// Unannounces services and addresses.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn unannounce(&mut self) -> Result<(), String>;
    /// Restores host routing table state.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn restore_host_routing(&mut self) -> Result<(), String>;
    /// Restores resolver configuration.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn restore_resolver(&mut self) -> Result<(), String>;
    /// Restores firewall rules.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn restore_firewall(&mut self) -> Result<(), String>;
    /// Clears the transmit queue.
    ///
    /// # Errors
    ///
    /// Returns a hook error string on failure.
    fn clear_transmit_queue(&mut self) -> Result<(), String>;

    /// Removes host-level orphan state that cannot be observed from an
    /// in-memory snapshot (for example stale firewall rules after a crash).
    ///
    /// # Errors
    ///
    /// Returns an error if host cleanup fails.
    fn cleanup_orphan_host_state(&mut self, _firewall_desired: bool) -> Result<(), DaemonError> {
        Ok(())
    }
}

/// Deterministic mock network interface for tests and headless simulation.
#[derive(Clone, Default)]
pub struct MockHostNetwork {
    /// Shared mock state.
    inner: Arc<Mutex<MockHostInner>>,
}

/// Shared mock host state.
struct MockHostInner {
    /// Installed routes.
    routes: BTreeSet<String>,
    /// Resolver mode.
    resolver: DnsMode,
    /// Firewall state.
    firewall_enabled: bool,
    /// Preferred VPN exit-node mesh endpoint.
    exit_node: String,
    /// Active transfers.
    active_transfers: usize,
    /// Active tunnels.
    tunnels: BTreeSet<String>,
    /// Announcement state.
    announced: bool,
    /// Queue depth.
    transmit_queue_depth: usize,
    /// Recorded hook/operation calls.
    calls: Vec<String>,
}

impl Default for MockHostInner {
    fn default() -> Self {
        Self {
            routes: BTreeSet::new(),
            resolver: DnsMode::Disabled,
            firewall_enabled: false,
            exit_node: String::new(),
            active_transfers: 0,
            tunnels: BTreeSet::new(),
            announced: false,
            transmit_queue_depth: 0,
            calls: Vec::new(),
        }
    }
}

impl fmt::Debug for MockHostNetwork {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let calls = self.inner.lock().map_or(0, |inner| inner.calls.len());
        f.debug_struct("MockHostNetwork")
            .field("calls", &calls)
            .finish()
    }
}

impl MockHostNetwork {
    /// Creates an empty mock host.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Injects an orphan route to exercise reconciliation/doctor repair.
    pub fn inject_orphan_route(&self, route: &str) -> Result<(), DaemonError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DaemonError::Io(String::from("mock host lock poisoned")))?;
        let _inserted = inner.routes.insert(String::from(route));
        inner.resolver = DnsMode::Remote;
        inner.firewall_enabled = false;
        Ok(())
    }

    /// Seeds runtime activity before an emergency stop test.
    pub fn seed_runtime_activity(
        &self,
        transfers: usize,
        tunnels: &[&str],
        queue_depth: usize,
        announced: bool,
    ) -> Result<(), DaemonError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DaemonError::Io(String::from("mock host lock poisoned")))?;
        inner.active_transfers = transfers;
        inner.tunnels = tunnels.iter().map(|tunnel| (*tunnel).to_string()).collect();
        inner.transmit_queue_depth = queue_depth;
        inner.announced = announced;
        Ok(())
    }

    /// Returns recorded call names in order.
    #[must_use]
    pub fn calls(&self) -> Vec<String> {
        self.inner
            .lock()
            .map_or_else(|_| Vec::new(), |inner| inner.calls.clone())
    }

    /// Returns a snapshot, mapping lock poisoning to an error.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Io`] if the mock lock is poisoned.
    pub fn snapshot_state(&self) -> Result<HostNetworkSnapshot, DaemonError> {
        self.snapshot()
    }
}

impl HostNetwork for MockHostNetwork {
    fn apply_network_state(&mut self, intent: &NetworkIntent) -> Result<(), DaemonError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| DaemonError::Io(String::from("mock host lock poisoned")))?;
        inner.routes = intent.routes.iter().cloned().collect();
        inner.resolver = intent.resolver;
        inner.firewall_enabled = intent.firewall_enabled;
        inner.exit_node.clone_from(&intent.exit_node);
        inner.calls.push(String::from("apply_network_state"));
        Ok(())
    }

    fn snapshot(&self) -> Result<HostNetworkSnapshot, DaemonError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| DaemonError::Io(String::from("mock host lock poisoned")))?;
        Ok(HostNetworkSnapshot {
            routes: inner.routes.iter().cloned().collect(),
            resolver: inner.resolver,
            firewall_enabled: inner.firewall_enabled,
            exit_node: inner.exit_node.clone(),
            active_transfers: inner.active_transfers,
            tunnels: inner.tunnels.iter().cloned().collect(),
            announced: inner.announced,
            transmit_queue_depth: inner.transmit_queue_depth,
        })
    }

    fn abort_transfers(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.active_transfers = 0;
        inner.calls.push(String::from("abort_transfers"));
        Ok(())
    }

    fn teardown_tunnels(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.tunnels.clear();
        inner.calls.push(String::from("teardown_tunnels"));
        Ok(())
    }

    fn unannounce(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.announced = false;
        inner.calls.push(String::from("unannounce"));
        Ok(())
    }

    fn restore_host_routing(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.routes.clear();
        inner.calls.push(String::from("restore_host_routing"));
        Ok(())
    }

    fn restore_resolver(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.resolver = DnsMode::Disabled;
        inner.calls.push(String::from("restore_resolver"));
        Ok(())
    }

    fn restore_firewall(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.firewall_enabled = false;
        inner.calls.push(String::from("restore_firewall"));
        Ok(())
    }

    fn clear_transmit_queue(&mut self) -> Result<(), String> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("mock host lock poisoned"))?;
        inner.transmit_queue_depth = 0;
        inner.calls.push(String::from("clear_transmit_queue"));
        Ok(())
    }
}
