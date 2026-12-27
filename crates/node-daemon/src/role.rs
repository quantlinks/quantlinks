// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Node roles, role-scoped surfaces, identity requirements, and envelope
//! authority.

use alloc::string::String;
use core::fmt;

use net_config::{ConfigDocument, NodeRoleName, PresetName, RoutingProfileName};
use serde::{Deserialize, Serialize};

use crate::error::DaemonError;

/// Node role advertised by `netd`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeRole {
    /// Workstation/personal node.
    Desktop,
    /// Server or relay appliance.
    HeadlessRelay,
    /// E0 constrained-site relay.
    FieldRelay,
    /// Fixed-function managed node.
    Appliance,
    /// Ephemeral CI/test node.
    Ci,
}

impl NodeRole {
    /// Returns all roles in matrix-test order.
    #[must_use]
    pub const fn all() -> [Self; 5] {
        [
            Self::Desktop,
            Self::HeadlessRelay,
            Self::FieldRelay,
            Self::Appliance,
            Self::Ci,
        ]
    }

    /// Returns the stable role key.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::HeadlessRelay => "headless-relay",
            Self::FieldRelay => "field-relay",
            Self::Appliance => "appliance",
            Self::Ci => "ci",
        }
    }

    /// Parses a role key.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::InvalidConfig`] for unknown role names.
    pub fn parse(value: &str) -> Result<Self, DaemonError> {
        match value {
            "desktop" => Ok(Self::Desktop),
            "headless-relay" => Ok(Self::HeadlessRelay),
            "field-relay" => Ok(Self::FieldRelay),
            "appliance" => Ok(Self::Appliance),
            "ci" => Ok(Self::Ci),
            _ => Err(DaemonError::InvalidConfig(alloc::format!(
                "unknown node role {value}"
            ))),
        }
    }

    /// Converts to the configuration schema role name.
    #[must_use]
    pub const fn to_config_role(self) -> NodeRoleName {
        match self {
            Self::Desktop => NodeRoleName::Desktop,
            Self::HeadlessRelay => NodeRoleName::HeadlessRelay,
            Self::FieldRelay => NodeRoleName::FieldRelay,
            Self::Appliance => NodeRoleName::Appliance,
            Self::Ci => NodeRoleName::Ci,
        }
    }

    /// Converts from the configuration schema role name.
    #[must_use]
    #[allow(
        clippy::match_same_arms,
        reason = "NodeRoleName is non-exhaustive and needs a fallback arm"
    )]
    pub const fn from_config_role(role: NodeRoleName) -> Self {
        match role {
            NodeRoleName::Desktop => Self::Desktop,
            NodeRoleName::HeadlessRelay => Self::HeadlessRelay,
            NodeRoleName::FieldRelay => Self::FieldRelay,
            NodeRoleName::Appliance => Self::Appliance,
            NodeRoleName::Ci => Self::Ci,
            _ => Self::Desktop,
        }
    }

    /// Returns the role profile matrix row.
    #[must_use]
    pub const fn profile(self) -> RoleProfile {
        RoleProfile::for_role(self)
    }
}

impl fmt::Display for NodeRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// Daemon surface or capability gated by role.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Surface {
    /// Local management API over a user-scoped socket/pipe.
    LocalApi,
    /// Loopback web administration (`netd --web`).
    WebAdmin,
    /// Persistent user identity key custody and unlock surface.
    UserIdentity,
    /// TUN/VPN workload and host route programming.
    TunVpn,
    /// Plugin runtime surface.
    Plugins,
    /// Local site gateway/backend surface.
    SiteBackend,
    /// Real-time voice/video media surface.
    Media,
    /// Relay/forwarding surface.
    Relay,
    /// Constrained E0 parcel/radio surface.
    ParcelE0,
    /// Broadband E1-E3 transport surface.
    Broadband,
    /// Persistent node identity key.
    PersistentIdentity,
}

impl Surface {
    /// Returns all surfaces for role matrix tests.
    #[must_use]
    pub const fn all() -> [Self; 11] {
        [
            Self::LocalApi,
            Self::WebAdmin,
            Self::UserIdentity,
            Self::TunVpn,
            Self::Plugins,
            Self::SiteBackend,
            Self::Media,
            Self::Relay,
            Self::ParcelE0,
            Self::Broadband,
            Self::PersistentIdentity,
        ]
    }

    /// Returns the stable surface name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::LocalApi => "local_api",
            Self::WebAdmin => "web_admin",
            Self::UserIdentity => "user_identity",
            Self::TunVpn => "tun_vpn",
            Self::Plugins => "plugins",
            Self::SiteBackend => "site_backend",
            Self::Media => "media",
            Self::Relay => "relay",
            Self::ParcelE0 => "parcel_e0",
            Self::Broadband => "broadband",
            Self::PersistentIdentity => "persistent_identity",
        }
    }
}

/// Identity key requirement for a node role.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IdentityRequirement {
    /// Node key plus explicitly unlocked user identity key.
    NodeAndUserKey,
    /// Unattended node key only.
    NodeKeyOnly,
    /// No persistent identity; ephemeral test process.
    NonePersisted,
}

/// Role profile describing surfaces, identity, and envelope authority.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RoleProfile {
    /// Role represented by this profile.
    pub role: NodeRole,
    /// Allowed surfaces.
    surfaces: &'static [Surface],
    /// Identity requirement.
    pub identity: IdentityRequirement,
    /// Whether this role is restricted to E0 constrained links.
    pub e0_only: bool,
}

impl RoleProfile {
    /// Builds the static role profile for a role.
    #[must_use]
    pub const fn for_role(role: NodeRole) -> Self {
        match role {
            NodeRole::Desktop => Self {
                role,
                surfaces: &[
                    Surface::LocalApi,
                    Surface::WebAdmin,
                    Surface::UserIdentity,
                    Surface::TunVpn,
                    Surface::Plugins,
                    Surface::SiteBackend,
                    Surface::Media,
                    Surface::Relay,
                    Surface::ParcelE0,
                    Surface::Broadband,
                    Surface::PersistentIdentity,
                ],
                identity: IdentityRequirement::NodeAndUserKey,
                e0_only: false,
            },
            NodeRole::HeadlessRelay | NodeRole::Appliance => Self {
                role,
                surfaces: &[
                    Surface::LocalApi,
                    Surface::WebAdmin,
                    Surface::TunVpn,
                    Surface::Relay,
                    Surface::ParcelE0,
                    Surface::Broadband,
                    Surface::PersistentIdentity,
                ],
                identity: IdentityRequirement::NodeKeyOnly,
                e0_only: false,
            },
            NodeRole::FieldRelay => Self {
                role,
                surfaces: &[
                    Surface::LocalApi,
                    Surface::ParcelE0,
                    Surface::PersistentIdentity,
                ],
                identity: IdentityRequirement::NodeKeyOnly,
                e0_only: true,
            },
            NodeRole::Ci => Self {
                role,
                surfaces: &[Surface::LocalApi],
                identity: IdentityRequirement::NonePersisted,
                e0_only: false,
            },
        }
    }

    /// Returns whether this role supports a surface.
    #[must_use]
    pub fn supports(&self, surface: Surface) -> bool {
        self.surfaces.contains(&surface)
    }

    /// Returns all supported surfaces.
    #[must_use]
    pub const fn surfaces(&self) -> &'static [Surface] {
        self.surfaces
    }

    /// Authorizes a surface, denying wrong-role requests.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::RoleDenied`] when the role lacks the surface.
    pub fn authorize_surface(&self, surface: Surface) -> Result<(), DaemonError> {
        if self.supports(surface) {
            Ok(())
        } else {
            Err(DaemonError::RoleDenied(alloc::format!(
                "role {} does not support {}",
                self.role.key(),
                surface.key()
            )))
        }
    }

    /// Returns whether the role permits persistent identity keys.
    #[must_use]
    pub const fn has_persistent_identity(&self) -> bool {
        !matches!(self.identity, IdentityRequirement::NonePersisted)
    }

    /// Returns whether the role allows any non-E0 broadband envelopes.
    #[must_use]
    pub const fn broadband_allowed(&self) -> bool {
        !self.e0_only
    }

    /// Validates that a configuration document matches this role's surfaces
    /// and envelope authority.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::RoleDenied`] or [`DaemonError::InvalidConfig`].
    pub fn check_document(&self, document: &ConfigDocument) -> Result<(), DaemonError> {
        let configured_role = NodeRole::from_config_role(document.node.role);
        if configured_role != self.role {
            return Err(DaemonError::RoleDenied(alloc::format!(
                "configuration role {} does not match daemon role {}",
                configured_role.key(),
                self.role.key()
            )));
        }
        if document.plugins.enabled {
            self.authorize_surface(Surface::Plugins)?;
        }
        if document.vpn.enabled {
            self.authorize_surface(Surface::TunVpn)?;
        }
        if document.media.ptt_enabled || document.media.video_enabled {
            self.authorize_surface(Surface::Media)?;
        }
        if document.routing.allow_relay {
            self.authorize_surface(Surface::Relay)?;
        }
        if self.e0_only {
            self.check_e0_only(document)?;
        }
        if !self.has_persistent_identity() && document.node.role != NodeRoleName::Ci {
            return Err(DaemonError::RoleDenied(String::from(
                "ci nodes cannot bind persistent identity",
            )));
        }
        Ok(())
    }

    /// Ensures a `FieldRelay` stays on the E0 constrained profile.
    fn check_e0_only(&self, document: &ConfigDocument) -> Result<(), DaemonError> {
        if document.node.preset != PresetName::Field {
            return Err(DaemonError::RoleDenied(String::from(
                "field-relay requires the field preset",
            )));
        }
        if document.routing.default_profile != RoutingProfileName::ConstrainedParcel {
            return Err(DaemonError::RoleDenied(String::from(
                "field-relay is E0-only; routing.default_profile must be constrained-parcel",
            )));
        }
        if document.network.allowed_routing_profiles.is_empty() {
            return Err(DaemonError::RoleDenied(String::from(
                "field-relay requires a constrained-parcel profile",
            )));
        }
        for profile in &document.network.allowed_routing_profiles {
            if *profile != RoutingProfileName::ConstrainedParcel {
                return Err(DaemonError::RoleDenied(String::from(
                    "field-relay network profiles must remain constrained-parcel (E0 only)",
                )));
            }
        }
        self.authorize_surface(Surface::ParcelE0)
    }
}
