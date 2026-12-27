// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Leak test probe exposed to diagnostics.

use alloc::string::String;
use alloc::vec::Vec;

use crate::kill_switch::{FirewallState, TunnelLiveness};
use crate::route::RouteEntry;

/// Inputs to the deterministic leak test probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeakProbeInputs<'a> {
    /// Tunnel liveness.
    pub tunnel_liveness: TunnelLiveness,
    /// Kill-switch enabled state.
    pub kill_switch_enabled: bool,
    /// Observed firewall state.
    pub firewall_state: FirewallState,
    /// Installed routes.
    pub routes: &'a [RouteEntry],
    /// Whether resolver scoping was verified.
    pub resolver_scoped: bool,
}

/// One leak check result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeakCheck {
    /// Check name.
    pub name: String,
    /// Whether check passed.
    pub passed: bool,
    /// Diagnostic detail.
    pub detail: String,
}

/// Leak test report for diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeakTestReport {
    /// Overall pass state.
    pub passed: bool,
    /// Individual checks.
    pub checks: Vec<LeakCheck>,
}

/// Built-in leak test probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LeakTestProbe;

impl LeakTestProbe {
    /// Creates a leak test probe.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Runs the leak test against observed state.
    #[must_use]
    pub fn run(&self, inputs: &LeakProbeInputs<'_>) -> LeakTestReport {
        let mut checks = Vec::new();
        let expected_firewall = if !inputs.kill_switch_enabled {
            FirewallState::PermitAll
        } else if inputs.tunnel_liveness == TunnelLiveness::Up {
            FirewallState::BlockNonTunnel
        } else {
            FirewallState::BlockAll
        };
        let firewall_passed = inputs.firewall_state == expected_firewall;
        checks.push(LeakCheck {
            name: String::from("kill_switch_firewall"),
            passed: firewall_passed,
            detail: if firewall_passed {
                String::from("firewall state matches kill-switch/liveness policy")
            } else {
                String::from("firewall state does not match kill-switch/liveness policy")
            },
        });
        let route_passed = !inputs
            .routes
            .iter()
            .any(|route| route.prefix.is_default_route());
        checks.push(LeakCheck {
            name: String::from("route_isolation"),
            passed: route_passed,
            detail: if route_passed {
                String::from("host default route is preserved")
            } else {
                String::from("default route override detected")
            },
        });
        checks.push(LeakCheck {
            name: String::from("resolver_scoping"),
            passed: inputs.resolver_scoped,
            detail: if inputs.resolver_scoped {
                String::from("tunnel DNS queries are scoped and do not use host DNS")
            } else {
                String::from("tunnel traffic may resolve via host DNS")
            },
        });
        let passed = checks.iter().all(|check| check.passed);
        LeakTestReport { passed, checks }
    }
}
