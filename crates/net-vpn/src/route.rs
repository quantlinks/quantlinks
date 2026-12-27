// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Route isolation, state journal interface for daemon crash reconciliation,
//! and VPN runtime state restoration.

use alloc::vec::Vec;

use crate::error::VpnError;
use crate::kill_switch::{FirewallState, KillSwitchController, KillSwitchPolicy, TunnelLiveness};
use crate::prefix::VpnPrefix;

/// Installed route entry in the VPN table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteEntry {
    /// Overlay prefix.
    pub prefix: VpnPrefix,
    /// Route class.
    pub route_class: crate::kill_switch::RouteClass,
    /// Route metric.
    pub metric: u32,
}

/// Route isolation guard preventing default-route clearing/host leaks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RouteIsolationGuard {
    /// Allowed overlay prefixes (empty means any group overlay prefix).
    allowed_overlays: Vec<VpnPrefix>,
}

impl RouteIsolationGuard {
    /// Creates a guard with allowed overlay prefixes.
    #[must_use]
    pub const fn new(allowed_overlays: Vec<VpnPrefix>) -> Self {
        Self { allowed_overlays }
    }

    /// Returns allowed overlay prefixes.
    #[must_use]
    pub fn allowed_overlays(&self) -> &[VpnPrefix] {
        &self.allowed_overlays
    }

    /// Validates one route entry against isolation rules.
    ///
    /// # Errors
    ///
    /// Rejects default-route overrides, non-overlay classes, and prefixes not
    /// covered by an allowed overlay/group overlay range.
    pub fn validate_entry(&self, entry: &RouteEntry) -> Result<(), VpnError> {
        if entry.prefix.is_default_route() {
            return Err(VpnError::RoutePolicy(
                "default-route override/clearing is forbidden",
            ));
        }
        if entry.route_class != crate::kill_switch::RouteClass::Overlay
            && entry.route_class != crate::kill_switch::RouteClass::Tunnel
        {
            return Err(VpnError::RoutePolicy(
                "only tunnel/overlay routes may be installed",
            ));
        }
        let covered = if self.allowed_overlays.is_empty() {
            entry.prefix.is_group_overlay()
        } else {
            self.allowed_overlays
                .iter()
                .any(|allowed| allowed.covers(entry.prefix))
        };
        if !covered {
            return Err(VpnError::RoutePolicy(
                "route prefix is outside allowed overlay prefixes",
            ));
        }
        Ok(())
    }

    /// Validates a route table.
    ///
    /// # Errors
    ///
    /// Returns the first route policy error.
    pub fn validate_routes(&self, routes: &[RouteEntry]) -> Result<(), VpnError> {
        for route in routes {
            self.validate_entry(route)?;
        }
        Ok(())
    }

    /// Returns whether a route table preserves the host default route (no 0/0).
    #[must_use]
    pub fn preserves_host_default(routes: &[RouteEntry]) -> bool {
        !routes.iter().any(|route| route.prefix.is_default_route())
    }
}

/// VPN state snapshot for crash reconciliation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpnStateSnapshot {
    /// Installed routes.
    pub routes: Vec<RouteEntry>,
    /// Kill-switch enabled flag.
    pub kill_switch_enabled: bool,
    /// Tunnel liveness.
    pub tunnel_liveness: TunnelLiveness,
    /// Firewall state.
    pub firewall_state: FirewallState,
}

/// State journal interface (Phase 19 implements durable journal).
pub trait StateJournal {
    /// Records a snapshot.
    ///
    /// # Errors
    ///
    /// Returns journal errors on backend failure.
    fn record(&mut self, snapshot: &VpnStateSnapshot) -> Result<(), VpnError>;

    /// Loads a recorded snapshot, if any.
    ///
    /// # Errors
    ///
    /// Returns journal errors on backend failure.
    fn load(&mut self) -> Result<Option<VpnStateSnapshot>, VpnError>;
}

/// Deterministic in-memory state journal for tests.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InMemoryStateJournal {
    /// Stored snapshot.
    stored: Option<VpnStateSnapshot>,
}

impl InMemoryStateJournal {
    /// Creates an empty journal.
    #[must_use]
    pub const fn new() -> Self {
        Self { stored: None }
    }
}

impl StateJournal for InMemoryStateJournal {
    fn record(&mut self, snapshot: &VpnStateSnapshot) -> Result<(), VpnError> {
        self.stored = Some(snapshot.clone());
        Ok(())
    }

    fn load(&mut self) -> Result<Option<VpnStateSnapshot>, VpnError> {
        Ok(self.stored.clone())
    }
}

/// VPN runtime state reconciled from a journal after crash/restart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VpnRuntimeState {
    /// Installed routes.
    routes: Vec<RouteEntry>,
    /// Kill switch controller.
    kill_switch: KillSwitchController,
}

impl VpnRuntimeState {
    /// Creates runtime state with default-on kill switch.
    #[must_use]
    pub const fn new(liveness: TunnelLiveness) -> Self {
        Self {
            routes: Vec::new(),
            kill_switch: KillSwitchController::new(
                KillSwitchPolicy {
                    default_enabled: true,
                },
                liveness,
            ),
        }
    }

    /// Returns installed routes.
    #[must_use]
    pub fn routes(&self) -> &[RouteEntry] {
        &self.routes
    }

    /// Returns kill switch state.
    #[must_use]
    pub const fn kill_switch(&self) -> &KillSwitchController {
        &self.kill_switch
    }

    /// Sets routes after validation.
    ///
    /// # Errors
    ///
    /// Returns route policy errors.
    pub fn set_routes(
        &mut self,
        guard: &RouteIsolationGuard,
        routes: Vec<RouteEntry>,
    ) -> Result<(), VpnError> {
        guard.validate_routes(&routes)?;
        self.routes = routes;
        Ok(())
    }

    /// Captures a crash-reconciliation snapshot.
    #[must_use]
    pub fn snapshot(&self) -> VpnStateSnapshot {
        VpnStateSnapshot {
            routes: self.routes.clone(),
            kill_switch_enabled: self.kill_switch.is_enabled(),
            tunnel_liveness: self.kill_switch.liveness(),
            firewall_state: self.kill_switch.firewall_state(),
        }
    }

    /// Reconciles state from a journal snapshot if one exists.
    ///
    /// # Errors
    ///
    /// Returns route policy or journal errors.
    pub fn reconcile(
        &mut self,
        guard: &RouteIsolationGuard,
        journal: &mut impl StateJournal,
    ) -> Result<bool, VpnError> {
        let Some(snapshot) = journal.load()? else {
            return Ok(false);
        };
        guard.validate_routes(&snapshot.routes)?;
        self.routes = snapshot.routes;
        self.kill_switch.set_enabled(snapshot.kill_switch_enabled);
        self.kill_switch.on_liveness(snapshot.tunnel_liveness);
        Ok(true)
    }
}
