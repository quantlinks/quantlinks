// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Attenuable integration capabilities and resource selectors.

use serde::{Deserialize, Serialize};

/// A capability available to a paired third-party application.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum IntegrationCapability {
    /// Read the node summary and permitted capabilities.
    NetworkObserve,
    /// Read interface desired and observed state.
    InterfaceRead,
    /// Change interfaces within the granted resource selectors.
    InterfaceConfigure,
    /// Read discovered and configured radios.
    RadioRead,
    /// Change radio settings allowed by node policy.
    RadioConfigure,
    /// Read peers and their verified identities.
    PeerRead,
    /// Manage contact records and trust decisions.
    ContactManage,
    /// Read paths, links, and delivery characteristics.
    PathRead,
    /// Read registered service endpoints.
    ServiceRead,
    /// Register a quantlinks-delivered service endpoint.
    ServiceRegister,
    /// List objects in permitted mailboxes and services.
    ObjectList,
    /// Retrieve or upload object bytes for permitted objects.
    ObjectTransfer,
    /// Send objects to permitted recipients.
    ObjectSend,
    /// Resolve a signed personal device directory for a mailbox.
    DirectoryResolve,
    /// Publish a newer signed personal device directory for a mailbox.
    DirectoryPublish,
    /// Propose grants and invitations for the owner to approve.
    AccessRequest,
}

/// The kind of a resource visible through the integration contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum ResourceKind {
    /// Node summary.
    Node,
    /// Attached or configured radio.
    Radio,
    /// A network interface.
    Interface,
    /// A physical or logical link between interfaces and peers.
    Link,
    /// A verified peer identity.
    Peer,
    /// An observed path to a peer.
    Path,
    /// A registered service endpoint.
    Service,
    /// A mailbox or hosted object collection.
    Mailbox,
    /// An individual downloadable object.
    Object,
}

/// An opaque resource identifier assigned by quantlinks.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceId(String);

impl ResourceId {
    /// Creates a resource identifier from its canonical textual form.
    ///
    /// # Errors
    ///
    /// Returns [`crate::AccessError::Invalid`] for empty or oversized values.
    pub fn new(value: impl Into<String>) -> Result<Self, crate::AccessError> {
        let owned = value.into();
        if owned.is_empty() || owned.len() > 128 || owned.chars().any(char::is_whitespace) {
            return Err(crate::AccessError::Invalid(
                "resource identifiers must be 1..=128 non-whitespace characters".into(),
            ));
        }
        Ok(Self(owned))
    }

    /// Borrows the opaque identifier.
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

impl core::fmt::Display for ResourceId {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Restricts a capability to one resource or to every present and future
/// resource of a kind selected by the owner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ResourceSelector {
    /// Resource kind.
    pub kind: ResourceKind,
    /// A particular resource, or `None` for the whole granted kind.
    pub id: Option<ResourceId>,
}

impl ResourceSelector {
    /// Selects every resource of a kind approved by the owner.
    #[must_use]
    pub const fn kind(kind: ResourceKind) -> Self {
        Self { kind, id: None }
    }

    /// Selects one resource.
    #[must_use]
    pub const fn one(kind: ResourceKind, id: ResourceId) -> Self {
        Self { kind, id: Some(id) }
    }

    /// Returns whether the selector covers a resource.
    #[must_use]
    pub fn covers(&self, kind: ResourceKind, id: &ResourceId) -> bool {
        self.kind == kind && self.id.as_ref().is_none_or(|selected| selected == id)
    }
}

/// One granted capability together with its resource selectors.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CapabilityRule {
    /// Capability action.
    pub capability: IntegrationCapability,
    /// Non-empty set of resources it may act on.
    pub resources: Vec<ResourceSelector>,
}

/// Most rules one narrowed session may carry.
pub const MAX_NARROWED_RULES: usize = 64;

/// Returns the rules a derived session may hold. Every requested selector
/// must lie inside a selector the parent holds for the same capability, so
/// the result never adds a capability or widens a selector. No rules at all
/// leaves a session that can only watch epochs and close.
pub fn narrow(
    parent: &[CapabilityRule],
    requested: &[CapabilityRule],
) -> Result<Vec<CapabilityRule>, crate::AccessError> {
    if requested.len() > MAX_NARROWED_RULES {
        return Err(crate::AccessError::Invalid("too many session rules".into()));
    }
    for rule in requested {
        rule.validate()?;
        if rule.resources.len() > MAX_NARROWED_RULES {
            return Err(crate::AccessError::Invalid(
                "too many session selectors".into(),
            ));
        }
        for wanted in &rule.resources {
            if let Some(id) = &wanted.id {
                ResourceId::new(id.as_str())?;
            }
            let held = parent
                .iter()
                .filter(|rule_held| rule_held.capability == rule.capability)
                .flat_map(|rule_held| &rule_held.resources)
                .any(|held| {
                    held.kind == wanted.kind && (held.id.is_none() || held.id == wanted.id)
                });
            if !held {
                return Err(crate::AccessError::Denied);
            }
        }
    }
    Ok(requested.to_vec())
}

impl CapabilityRule {
    /// Validates a rule before it can enter a grant.
    ///
    /// # Errors
    ///
    /// Returns [`crate::AccessError::Invalid`] when the rule has no selectors
    /// or a selector kind is duplicated in an ambiguous way.
    pub fn validate(&self) -> Result<(), crate::AccessError> {
        if self.resources.is_empty() {
            return Err(crate::AccessError::Invalid(
                "a capability requires at least one resource selector".into(),
            ));
        }
        if self
            .resources
            .iter()
            .any(|selector| !capability_applies_to(self.capability, selector.kind))
        {
            return Err(crate::AccessError::Invalid(
                "capability does not apply to a selected resource kind".into(),
            ));
        }
        Ok(())
    }

    /// Returns whether this rule permits a capability against a resource.
    #[must_use]
    pub fn allows(
        &self,
        capability: IntegrationCapability,
        kind: ResourceKind,
        id: &ResourceId,
    ) -> bool {
        self.capability == capability
            && self
                .resources
                .iter()
                .any(|selector| selector.covers(kind, id))
    }
}

/// Returns whether a capability can meaningfully target a resource kind.
#[must_use]
pub const fn capability_applies_to(capability: IntegrationCapability, kind: ResourceKind) -> bool {
    matches!(
        (capability, kind),
        (
            IntegrationCapability::NetworkObserve,
            ResourceKind::Node | ResourceKind::Interface | ResourceKind::Link
        ) | (
            IntegrationCapability::InterfaceRead | IntegrationCapability::InterfaceConfigure,
            ResourceKind::Interface
        ) | (
            IntegrationCapability::RadioRead | IntegrationCapability::RadioConfigure,
            ResourceKind::Radio
        ) | (IntegrationCapability::PeerRead, ResourceKind::Peer)
            | (IntegrationCapability::ContactManage, ResourceKind::Peer)
            | (IntegrationCapability::PathRead, ResourceKind::Path)
            | (IntegrationCapability::AccessRequest, ResourceKind::Node)
            | (
                IntegrationCapability::ServiceRead | IntegrationCapability::ServiceRegister,
                ResourceKind::Service
            )
            | (IntegrationCapability::ObjectList, ResourceKind::Mailbox)
            | (
                IntegrationCapability::ObjectTransfer | IntegrationCapability::ObjectSend,
                ResourceKind::Object | ResourceKind::Mailbox
            )
            | (
                IntegrationCapability::DirectoryResolve | IntegrationCapability::DirectoryPublish,
                ResourceKind::Mailbox
            )
    )
}
