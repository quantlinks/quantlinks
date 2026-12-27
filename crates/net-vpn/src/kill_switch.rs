// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! First-class default-on kill switch state machine bound to firewall state
//! and tunnel liveness.

/// Kill-switch policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KillSwitchPolicy {
    /// Whether the kill switch defaults on for VPN profiles.
    pub default_enabled: bool,
}

impl Default for KillSwitchPolicy {
    fn default() -> Self {
        Self {
            default_enabled: true,
        }
    }
}

/// Firewall state required by the kill switch.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirewallState {
    /// No kill-switch firewall rules.
    PermitAll,
    /// Block host default/clearnet traffic but permit tunnel/overlay traffic.
    BlockNonTunnel,
    /// Block all non-loopback traffic while the tunnel is down/degraded.
    BlockAll,
}

/// Tunnel liveness input.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TunnelLiveness {
    /// Tunnel is healthy and forwarding.
    Up,
    /// Tunnel is down.
    Down,
    /// Tunnel is degraded/unhealthy.
    Degraded,
}

/// Route class for leak decisions.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteClass {
    /// Traffic inside the tunnel.
    Tunnel,
    /// Overlay prefix traffic.
    Overlay,
    /// Host default route (clearnet).
    HostDefault,
    /// Direct clearnet bypass.
    ClearnetDirect,
    /// Local loopback.
    LocalLoopback,
}

/// Kill switch controller state machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KillSwitchController {
    /// Policy.
    policy: KillSwitchPolicy,
    /// Toggle state.
    enabled: bool,
    /// Observed tunnel liveness.
    liveness: TunnelLiveness,
    /// Current firewall state.
    firewall: FirewallState,
}

impl KillSwitchController {
    /// Creates a controller; default-on for VPN profiles.
    #[must_use]
    pub const fn new(policy: KillSwitchPolicy, liveness: TunnelLiveness) -> Self {
        let enabled = policy.default_enabled;
        let firewall = firewall_for(enabled, liveness);
        Self {
            policy,
            enabled,
            liveness,
            firewall,
        }
    }

    /// Returns the policy.
    #[must_use]
    pub const fn policy(&self) -> KillSwitchPolicy {
        self.policy
    }

    /// Returns whether the kill switch is enabled.
    #[must_use]
    pub const fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Returns the observed tunnel liveness.
    #[must_use]
    pub const fn liveness(&self) -> TunnelLiveness {
        self.liveness
    }

    /// Returns the current firewall state.
    #[must_use]
    pub const fn firewall_state(&self) -> FirewallState {
        self.firewall
    }

    /// Toggles the kill switch and updates firewall state.
    pub const fn set_enabled(&mut self, enabled: bool) {
        self.enabled = enabled;
        self.firewall = firewall_for(self.enabled, self.liveness);
    }

    /// Updates tunnel liveness and recomputes firewall state.
    pub const fn on_liveness(&mut self, liveness: TunnelLiveness) {
        self.liveness = liveness;
        self.firewall = firewall_for(self.enabled, self.liveness);
    }

    /// Returns whether traffic of `route` is permitted under current state.
    #[must_use]
    pub const fn allows(&self, route: RouteClass) -> bool {
        if !self.enabled {
            return true;
        }
        match self.liveness {
            TunnelLiveness::Up => matches!(
                route,
                RouteClass::Tunnel | RouteClass::Overlay | RouteClass::LocalLoopback
            ),
            TunnelLiveness::Down | TunnelLiveness::Degraded => {
                matches!(route, RouteClass::LocalLoopback)
            }
        }
    }
}

/// Computes firewall state from kill-switch toggle and tunnel liveness.
const fn firewall_for(enabled: bool, liveness: TunnelLiveness) -> FirewallState {
    if enabled {
        match liveness {
            TunnelLiveness::Up => FirewallState::BlockNonTunnel,
            TunnelLiveness::Down | TunnelLiveness::Degraded => FirewallState::BlockAll,
        }
    } else {
        FirewallState::PermitAll
    }
}
