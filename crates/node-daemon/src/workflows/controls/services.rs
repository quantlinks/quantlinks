// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Start/stop gating for live workload services. This module is compiled as a
//! child of `crate::workloads` so it can park the private backing stores.

#![allow(
    dead_code,
    clippy::pedantic,
    clippy::nursery,
    clippy::as_conversions,
    clippy::redundant_pub_crate,
    clippy::wildcard_imports,
    clippy::too_long_first_doc_paragraph,
    clippy::shadow_same,
    reason = "internal gating helpers shared with workflow features"
)]

use std::collections::BTreeSet;
use std::sync::Mutex;

use super::*;

/// Context needed to restart plugins that were stopped with their host.
pub(crate) struct PluginContext<'a> {
    pub(crate) role: NodeRole,
    pub(crate) envelope: Envelope,
    pub(crate) time: &'a TimeConfidence,
    pub(crate) revocations: &'a RevocationState,
}

/// Backing stores parked while their workload is stopped.
#[derive(Default)]
pub(super) struct Parked {
    stopped: BTreeSet<&'static str>,
    pub(super) sites: Option<DiskSiteStore>,
    pub(super) blobs: Option<BlobStore>,
    pub(super) sync: Option<PersistentSyncRoom>,
    pub(super) dtn: Option<DtnRuntime>,
    pub(super) plugins: Option<PluginSupervisor>,
    paused_plugins: Vec<String>,
    /// Messaging settings requested by configuration.
    messaging: Option<(String, bool, bool)>,
    /// Port of the gateway that was bound before it was stopped.
    gateway_port: Option<u16>,
}

/// Measured airtime and custody state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CustodyView {
    pub(crate) entries: usize,
    pub(crate) capacity: usize,
    pub(crate) airtime: Option<AirtimeView>,
    pub(crate) windows: Vec<WindowView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AirtimeView {
    pub(crate) interface: String,
    pub(crate) used_permille: u32,
    pub(crate) limit_permille: u32,
    pub(crate) utilization_permille: u32,
    pub(crate) compliant: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct WindowView {
    pub(crate) peer: String,
    pub(crate) start_ms: u64,
    pub(crate) end_ms: u64,
    pub(crate) active: bool,
}

pub(crate) fn stopped_error(id: &str) -> DaemonError {
    DaemonError::Supervisor(format!("workload {id} is stopped"))
}

fn known(id: &str) -> Option<&'static str> {
    [
        WORKLOAD_SITE_GATEWAY,
        WORKLOAD_BLOB_STORE,
        WORKLOAD_SYNC_ROOM,
        WORKLOAD_MEDIA_ENGINE,
        WORKLOAD_PLUGIN_HOST,
        WORKLOAD_DTN_CUSTODY,
        WORKLOAD_RELAY_CORE,
        WORKLOAD_TUN_VPN,
    ]
    .into_iter()
    .find(|known| *known == id)
}

impl WorkloadServices {
    pub(crate) fn workload_stopped(&self, id: &str) -> bool {
        self.parked.stopped.contains(id)
    }

    pub(crate) fn any_workload_stopped(&self) -> bool {
        !self.parked.stopped.is_empty()
    }

    /// Whether this service collection holds the backing store for `id`.
    pub(crate) fn workload_backed(&self, id: &str) -> bool {
        match id {
            WORKLOAD_SITE_GATEWAY => self.sites.is_some() || self.parked.sites.is_some(),
            WORKLOAD_BLOB_STORE => self.blobs.is_some() || self.parked.blobs.is_some(),
            WORKLOAD_SYNC_ROOM => self.sync.is_some() || self.parked.sync.is_some(),
            WORKLOAD_DTN_CUSTODY => self.dtn.is_some() || self.parked.dtn.is_some(),
            WORKLOAD_PLUGIN_HOST => self.plugins.is_some() || self.parked.plugins.is_some(),
            _ => true,
        }
    }

    pub(super) fn remember_messaging(&mut self, local: &str, auto_e0: bool, relay: bool) -> bool {
        self.parked.messaging = Some((local.to_owned(), auto_e0, relay));
        relay && !self.workload_stopped(WORKLOAD_RELAY_CORE)
    }

    fn apply_relay(&mut self) -> WfGate {
        let Some((local, auto_e0, relay)) = self.parked.messaging.clone() else {
            return Ok(());
        };
        let relay = relay && !self.workload_stopped(WORKLOAD_RELAY_CORE);
        self.messaging.configure(local, auto_e0, relay)
    }

    pub(super) fn close_gateway(&mut self) {
        if let Some(gateway) = self.gateway.take() {
            self.parked.gateway_port = Some(gateway.local_addr().port());
            gateway.close(0, b"stopped");
        }
        if let Some(runtime) = self.gateway_runtime.take() {
            runtime.shutdown_timeout(core::time::Duration::from_secs(2));
        }
    }

    pub(super) fn remember_gateway(&mut self) {
        if let Some(gateway) = &self.gateway {
            self.parked.gateway_port = Some(gateway.local_addr().port());
        }
    }

    /// Rebinds a gateway that was closed by a stop, if one was bound before.
    pub(crate) fn reopen_gateway(&mut self, shared: &Arc<Mutex<Self>>) -> WfGate {
        if self.gateway.is_some() || self.workload_stopped(WORKLOAD_SITE_GATEWAY) {
            return Ok(());
        }
        let Some(port) = self.parked.gateway_port else {
            return Ok(());
        };
        self.bind_gateway(port)?;
        self.serve_gateway(shared)?;
        self.parked.gateway_port = None;
        Ok(())
    }

    /// Reattaches a configured radio that emergency stop closed.
    pub(crate) fn reopen_radio(&mut self, config: &RadioConfig) -> WfGate {
        if !config.enabled || self.workload_stopped(WORKLOAD_DTN_CUSTODY) {
            return Ok(());
        }
        if self.transport_radio_attached() {
            return Ok(());
        }
        self.configure_radio(config)
    }

    pub(crate) fn stop_workload(&mut self, id: &str) -> WfGate {
        let Some(id) = known(id) else {
            return Err(DaemonError::Supervisor(format!(
                "workload {id} cannot be stopped"
            )));
        };
        if !self.parked.stopped.insert(id) {
            return Ok(());
        }
        match id {
            WORKLOAD_SITE_GATEWAY => {
                self.close_gateway();
                self.parked.sites = self.sites.take();
            }
            WORKLOAD_BLOB_STORE => self.parked.blobs = self.blobs.take(),
            WORKLOAD_SYNC_ROOM => self.parked.sync = self.sync.take(),
            WORKLOAD_DTN_CUSTODY => self.parked.dtn = self.dtn.take(),
            WORKLOAD_RELAY_CORE => {
                if let Err(error) = self.apply_relay() {
                    self.parked.stopped.remove(id);
                    return Err(error);
                }
            }
            WORKLOAD_PLUGIN_HOST => {
                let mut plugins = self.plugins.take();
                if let Some(host) = plugins.as_mut() {
                    for plugin in host.plugin_ids() {
                        if host.stop(&plugin).is_ok() {
                            self.parked.paused_plugins.push(plugin);
                        }
                    }
                }
                self.parked.plugins = plugins;
            }
            _ => {}
        }
        Ok(())
    }

    /// Restores a stopped workload. Returns plugins that failed to restart.
    pub(crate) fn start_workload(
        &mut self,
        id: &str,
        shared: &Arc<Mutex<Self>>,
        plugins: &PluginContext<'_>,
    ) -> Result<Vec<String>, DaemonError> {
        let mut skipped = Vec::new();
        if !self.parked.stopped.remove(id) {
            return Ok(skipped);
        }
        match id {
            WORKLOAD_SITE_GATEWAY => {
                self.sites = self.parked.sites.take();
                if let Err(error) = self.reopen_gateway(shared) {
                    self.close_gateway();
                    self.parked.sites = self.sites.take();
                    self.parked.stopped.insert(WORKLOAD_SITE_GATEWAY);
                    return Err(error);
                }
            }
            WORKLOAD_BLOB_STORE => self.blobs = self.parked.blobs.take(),
            WORKLOAD_SYNC_ROOM => self.sync = self.parked.sync.take(),
            WORKLOAD_DTN_CUSTODY => self.dtn = self.parked.dtn.take(),
            WORKLOAD_RELAY_CORE => {
                if let Err(error) = self.apply_relay() {
                    self.parked.stopped.insert(WORKLOAD_RELAY_CORE);
                    return Err(error);
                }
            }
            WORKLOAD_PLUGIN_HOST => {
                self.plugins = self.parked.plugins.take();
                for plugin in core::mem::take(&mut self.parked.paused_plugins) {
                    if self
                        .start_plugin(
                            &plugin,
                            plugins.role,
                            plugins.envelope,
                            plugins.time,
                            plugins.revocations,
                        )
                        .is_err()
                    {
                        skipped.push(plugin);
                    }
                }
            }
            _ => {}
        }
        Ok(skipped)
    }

    /// Runs a configuration change against the custody store even while parked.
    pub(super) fn with_parked_dtn(&mut self, change: impl FnOnce(&mut Self) -> WfGate) -> WfGate {
        self.dtn = self.parked.dtn.take();
        let result = change(self);
        self.parked.dtn = self.dtn.take();
        result
    }

    pub(crate) fn plugin_views(&self) -> Vec<PluginHealth> {
        self.plugins
            .as_ref()
            .or(self.parked.plugins.as_ref())
            .map_or_else(Vec::new, |host| {
                host.plugin_ids()
                    .into_iter()
                    .filter_map(|id| host.health(&id))
                    .collect()
            })
    }

    pub(crate) fn custody_view(&self, now_ms: u64) -> Option<CustodyView> {
        let dtn = self.dtn.as_ref().or(self.parked.dtn.as_ref())?;
        let accounting = dtn.accounting().ok()?;
        let airtime = dtn.ledger.as_ref().map(|ledger| {
            let key = net_air::LedgerKey::new(AirNodeId::from_u64(1), InterfaceId::new(0), 0);
            let used = u32::from(ledger.duty_cycle_permille(&key, now_ms));
            let limit = u32::from(ledger.profile().max_duty_cycle_permille());
            let utilization = (used * 1000).checked_div(limit).unwrap_or(0).min(1000);
            AirtimeView {
                interface: dtn
                    .radio_status()
                    .map_or_else(|| String::from("e0"), |radio| radio.kind),
                used_permille: used,
                limit_permille: limit,
                utilization_permille: utilization,
                compliant: used <= limit,
            }
        });
        let now = TaiTime::new(now_ms / 1000);
        let windows = dtn.contact_plan().map_or_else(Vec::new, |plan| {
            plan.contacts()
                .iter()
                .take(256)
                .map(|contact| WindowView {
                    peer: contact.peer.to_did_string(),
                    start_ms: contact.start.secs().saturating_mul(1000),
                    end_ms: contact.end.secs().saturating_mul(1000),
                    active: contact.is_active_at(now),
                })
                .collect()
        });
        Some(CustodyView {
            entries: accounting.entries,
            capacity: accounting.config.max_entries,
            airtime,
            windows,
        })
    }
}

type WfGate = Result<(), DaemonError>;
