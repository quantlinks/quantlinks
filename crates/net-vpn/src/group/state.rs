// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authority rules and state transitions of a VPN group.

use alloc::collections::{BTreeMap, BTreeSet};
use core::net::Ipv6Addr;

use serde::{Deserialize, Serialize};

use super::GroupError;
use super::codec::{EventId, Id};
use super::packet::{Route, overlay_address};

/// Most members one group may hold.
pub const MAX_MEMBERS: usize = 64;
/// Most gateways one policy may name.
pub const MAX_GATEWAYS: usize = 8;
/// Most routes across all gateways of one policy.
pub const MAX_ROUTES: usize = 32;
/// Longest group name in bytes.
pub const MAX_NAME: usize = 64;
/// Longest lifetime of an invitation.
pub const MAX_INVITE_MS: u64 = 30 * 24 * 3600 * 1000;

/// Role of a member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The single owner, who also holds every administrator power.
    Owner,
    /// Administrator appointed by the owner.
    Admin,
    /// Ordinary member.
    Member,
}

impl Role {
    /// Whether the role may administer members, grants, and the service.
    #[must_use]
    pub const fn administers(self) -> bool {
        matches!(self, Self::Owner | Self::Admin)
    }
}

/// A member that forwards traffic beyond the overlay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gateway {
    /// Forwarding member.
    pub member: Id,
    /// Prefixes reachable through this member, in ascending order.
    pub routes: Vec<Route>,
    /// Whether this member offers to carry all global traffic.
    pub exit: bool,
}

/// Traffic policy of a group.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Gateways in ascending member order.
    pub gateways: Vec<Gateway>,
}

impl Policy {
    /// Sorts and deduplicates a policy into canonical form.
    #[must_use]
    pub fn normalized(mut self) -> Self {
        for gateway in &mut self.gateways {
            gateway.routes.sort_unstable();
            gateway.routes.dedup();
        }
        self.gateways.sort_by_key(|gateway| gateway.member);
        self
    }

    /// The gateway entry of `member`.
    #[must_use]
    pub fn gateway(&self, member: Id) -> Option<&Gateway> {
        self.gateways
            .iter()
            .find(|gateway| gateway.member == member)
    }

    /// Whether moving from `old` to this policy sends traffic somewhere new.
    #[must_use]
    pub fn redirects(&self, old: &Self) -> bool {
        self.gateways.iter().any(|new| {
            old.gateway(new.member).is_none_or(|before| {
                (new.exit && !before.exit)
                    || new
                        .routes
                        .iter()
                        .any(|route| !before.routes.contains(route))
            })
        })
    }

    fn validate(&self, state: &GroupState) -> Result<(), GroupError> {
        if self.gateways.len() > MAX_GATEWAYS {
            return Err(GroupError::Limit("too many gateways"));
        }
        if self.clone().normalized() != *self {
            return Err(GroupError::Invalid("policy is not canonical"));
        }
        let overlay = super::packet::overlay_prefix(state.network);
        let mut seen: Vec<Route> = Vec::new();
        for (index, gateway) in self.gateways.iter().enumerate() {
            if index > 0 && self.gateways[index - 1].member == gateway.member {
                return Err(GroupError::Invalid("gateway listed twice"));
            }
            state.member(gateway.member)?;
            if gateway.routes.is_empty() && !gateway.exit {
                return Err(GroupError::Invalid("gateway offers nothing"));
            }
            for route in &gateway.routes {
                if route.contains(overlay) {
                    return Err(GroupError::Invalid("route overlaps the group network"));
                }
                if seen.iter().any(|other| other.overlaps(route)) {
                    return Err(GroupError::Invalid("routes overlap"));
                }
                seen.push(*route);
                if seen.len() > MAX_ROUTES {
                    return Err(GroupError::Limit("too many routes"));
                }
            }
        }
        Ok(())
    }
}

/// Terms an invitee signs to join.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consent {
    /// Group being joined.
    pub network: Id,
    /// Single-use invitation identifier.
    pub invite: Id,
    /// Administrator who issued the invitation.
    pub inviter: Id,
    /// Invited identity.
    pub invitee: Id,
    /// Whether joining also grants connection access.
    pub grant: bool,
    /// Policy revision shown to the invitee.
    pub policy: EventId,
    /// Last moment the consent may be used.
    pub expires_ms: u64,
}

/// One change to a group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Creates the group. The author becomes owner.
    Genesis {
        /// Display name.
        name: String,
        /// Random value that makes the network id unique.
        entropy: Id,
        /// Whether the service starts running.
        service_running: bool,
    },
    /// Admits an invitee who signed `consent`.
    Join {
        /// Signed terms.
        consent: Consent,
    },
    /// Removes another member.
    Remove {
        /// Member removed.
        member: Id,
    },
    /// The author leaves.
    Leave,
    /// Appoints or dismisses an administrator.
    SetAdmin {
        /// Target member.
        member: Id,
        /// New administrator status.
        admin: bool,
    },
    /// Grants or revokes connection access.
    SetGrant {
        /// Target member.
        member: Id,
        /// New grant status.
        granted: bool,
    },
    /// Starts or stops the service.
    SetService {
        /// New service status.
        running: bool,
    },
    /// Ends a member's live sessions without revoking the grant.
    Disconnect {
        /// Target member.
        member: Id,
    },
    /// Offers ownership to another member.
    ProposeTransfer {
        /// Proposed owner.
        successor: Id,
    },
    /// Withdraws or declines the pending offer.
    CloseTransfer {
        /// The proposal being closed.
        proposal: EventId,
    },
    /// The successor accepts ownership.
    AcceptTransfer {
        /// The proposal being accepted.
        proposal: EventId,
    },
    /// Replaces the traffic policy.
    SetPolicy {
        /// New policy.
        policy: Policy,
    },
    /// The author accepts a policy revision.
    AcceptPolicy {
        /// Revision accepted.
        revision: EventId,
    },
    /// Deletes the group permanently.
    Delete,
}

impl Action {
    /// Whether the action withdraws access or authority.
    #[must_use]
    pub const fn is_revocation(&self) -> bool {
        matches!(
            self,
            Self::Remove { .. }
                | Self::Leave
                | Self::SetAdmin { admin: false, .. }
                | Self::SetGrant { granted: false, .. }
                | Self::SetService { running: false }
                | Self::Disconnect { .. }
                | Self::Delete
        )
    }

    /// Stable name of the action.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Genesis { .. } => "genesis",
            Self::Join { .. } => "join",
            Self::Remove { .. } => "remove",
            Self::Leave => "leave",
            Self::SetAdmin { .. } => "set_admin",
            Self::SetGrant { .. } => "set_grant",
            Self::SetService { .. } => "set_service",
            Self::Disconnect { .. } => "disconnect",
            Self::ProposeTransfer { .. } => "propose_transfer",
            Self::CloseTransfer { .. } => "close_transfer",
            Self::AcceptTransfer { .. } => "accept_transfer",
            Self::SetPolicy { .. } => "set_policy",
            Self::AcceptPolicy { .. } => "accept_policy",
            Self::Delete => "delete",
        }
    }
}

/// One member's standing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Member {
    /// Role in the group.
    pub role: Role,
    /// Explicit connection grant, independent of role.
    pub granted: bool,
    /// Whether the member accepted the current policy revision.
    pub accepted_policy: bool,
    /// Stable overlay address.
    pub address: Ipv6Addr,
    /// Event that admitted the member.
    pub joined: EventId,
    /// Latest forced disconnect of this member.
    pub disconnected: Option<EventId>,
}

/// Pending ownership transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transfer {
    /// Event that proposed it.
    pub proposal: EventId,
    /// Proposed owner.
    pub successor: Id,
}

/// State of a group after applying a chain of events.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupState {
    /// Stable network identifier.
    pub network: Id,
    /// Display name.
    pub name: String,
    /// The single owner.
    pub owner: Id,
    /// All members, including the owner.
    pub members: BTreeMap<Id, Member>,
    /// Membership epoch, advanced by every revocation.
    pub epoch: u64,
    /// Event that began the current epoch.
    pub epoch_id: EventId,
    /// Whether connections are allowed.
    pub service_running: bool,
    /// Whether the group was deleted.
    pub deleted: bool,
    /// Pending ownership transfer.
    pub transfer: Option<Transfer>,
    /// Traffic policy.
    pub policy: Policy,
    /// Event that last redirected traffic.
    pub policy_revision: EventId,
    /// Creation time.
    pub created_ms: u64,
    /// Time of the latest event.
    pub updated_ms: u64,
    used_invites: BTreeSet<Id>,
}

/// Validates a group name.
pub fn check_name(name: &str) -> Result<(), GroupError> {
    if name.is_empty()
        || name.len() > MAX_NAME
        || name.trim() != name
        || name.chars().any(char::is_control)
    {
        return Err(GroupError::Invalid(
            "group name is empty, too long, or invalid",
        ));
    }
    Ok(())
}

impl GroupState {
    pub(crate) fn genesis(
        network: Id,
        id: EventId,
        owner: Id,
        time_ms: u64,
        action: &Action,
    ) -> Result<Self, GroupError> {
        let Action::Genesis {
            name,
            service_running,
            ..
        } = action
        else {
            return Err(GroupError::Invalid("first event must create the group"));
        };
        check_name(name)?;
        let mut members = BTreeMap::new();
        members.insert(
            owner,
            Member {
                role: Role::Owner,
                granted: false,
                accepted_policy: true,
                address: overlay_address(network, owner)?,
                joined: id,
                disconnected: None,
            },
        );
        Ok(Self {
            network,
            name: name.clone(),
            owner,
            members,
            epoch: 1,
            epoch_id: id,
            service_running: *service_running,
            deleted: false,
            transfer: None,
            policy: Policy::default(),
            policy_revision: id,
            created_ms: time_ms,
            updated_ms: time_ms,
            used_invites: BTreeSet::new(),
        })
    }

    /// Looks up a member.
    pub fn member(&self, id: Id) -> Result<&Member, GroupError> {
        self.members
            .get(&id)
            .ok_or(GroupError::Invalid("not a member of this group"))
    }

    /// Role of `id`, if a member.
    #[must_use]
    pub fn role(&self, id: Id) -> Option<Role> {
        self.members.get(&id).map(|member| member.role)
    }

    /// Whether `id` may administer the group.
    #[must_use]
    pub fn administers(&self, id: Id) -> bool {
        !self.deleted && self.role(id).is_some_and(Role::administers)
    }

    /// Whether an invitation was already used.
    #[must_use]
    pub fn invite_used(&self, invite: Id) -> bool {
        self.used_invites.contains(&invite)
    }

    /// Checks that `id` may hold a live connection now.
    pub fn may_connect(&self, id: Id) -> Result<&Member, GroupError> {
        if self.deleted {
            return Err(GroupError::Denied("this group was deleted"));
        }
        let member = self
            .members
            .get(&id)
            .ok_or(GroupError::Denied("not a member of this group"))?;
        if !member.granted {
            return Err(GroupError::Denied("connection access has not been granted"));
        }
        if !self.service_running {
            return Err(GroupError::Denied("the group service is stopped"));
        }
        if !member.accepted_policy {
            return Err(GroupError::Denied(
                "the new traffic policy must be accepted",
            ));
        }
        Ok(member)
    }

    /// Checks whether `author` may perform `action` now.
    pub fn check(&self, author: Id, time_ms: u64, action: &Action) -> Result<(), GroupError> {
        self.clone().apply(
            EventId::default(),
            author,
            time_ms.max(self.updated_ms),
            action,
        )
    }

    fn advance(&mut self, id: EventId) {
        self.epoch += 1;
        self.epoch_id = id;
    }

    fn drop_member(&mut self, id: EventId, member: Id) {
        self.members.remove(&member);
        self.policy
            .gateways
            .retain(|gateway| gateway.member != member);
        if self.transfer.is_some_and(|t| t.successor == member) {
            self.transfer = None;
        }
        self.advance(id);
    }

    fn member_mut(&mut self, id: Id) -> Result<&mut Member, GroupError> {
        self.members
            .get_mut(&id)
            .ok_or(GroupError::Invalid("not a member of this group"))
    }

    fn pending(&self, proposal: EventId) -> Result<Transfer, GroupError> {
        self.transfer
            .filter(|transfer| transfer.proposal == proposal)
            .ok_or(GroupError::Invalid("no such ownership transfer is pending"))
    }

    /// Applies one action. On error the state may be partially changed, so
    /// callers apply to a copy.
    #[allow(
        clippy::too_many_lines,
        reason = "one exhaustive table of authority rules"
    )]
    pub(crate) fn apply(
        &mut self,
        id: EventId,
        author: Id,
        time_ms: u64,
        action: &Action,
    ) -> Result<(), GroupError> {
        if self.deleted {
            return Err(GroupError::Denied("this group was deleted"));
        }
        if time_ms < self.updated_ms {
            return Err(GroupError::Invalid("event time goes backwards"));
        }
        let role = self
            .role(author)
            .ok_or(GroupError::Denied("author is not a member of this group"))?;
        let owner = || {
            if role == Role::Owner {
                Ok(())
            } else {
                Err(GroupError::Denied("only the owner may do this"))
            }
        };
        let admin = || {
            if role.administers() {
                Ok(())
            } else {
                Err(GroupError::Denied(
                    "only the owner or an administrator may do this",
                ))
            }
        };
        match action {
            Action::Genesis { .. } => {
                return Err(GroupError::Invalid("group already exists"));
            }
            Action::Join { consent } => {
                admin()?;
                if consent.network != self.network || consent.inviter != author {
                    return Err(GroupError::Denied(
                        "consent was given for another invitation",
                    ));
                }
                if time_ms > consent.expires_ms {
                    return Err(GroupError::Denied("invitation expired"));
                }
                if consent.expires_ms - time_ms > MAX_INVITE_MS {
                    return Err(GroupError::Invalid("invitation lasts too long"));
                }
                if self.used_invites.contains(&consent.invite) {
                    return Err(GroupError::Denied("invitation was already used"));
                }
                if self.members.contains_key(&consent.invitee) {
                    return Err(GroupError::Invalid("already a member"));
                }
                if self.members.len() >= MAX_MEMBERS {
                    return Err(GroupError::Limit("group is full"));
                }
                let address = overlay_address(self.network, consent.invitee)?;
                if self.members.values().any(|m| m.address == address) {
                    return Err(GroupError::Invalid("overlay address collision"));
                }
                self.used_invites.insert(consent.invite);
                self.members.insert(
                    consent.invitee,
                    Member {
                        role: Role::Member,
                        granted: consent.grant,
                        accepted_policy: consent.policy == self.policy_revision,
                        address,
                        joined: id,
                        disconnected: None,
                    },
                );
            }
            Action::Remove { member } => {
                admin()?;
                match self.member(*member)?.role {
                    Role::Owner => {
                        return Err(GroupError::Denied("the owner cannot be removed"));
                    }
                    Role::Admin => owner()?,
                    Role::Member => {}
                }
                self.drop_member(id, *member);
            }
            Action::Leave => {
                if role == Role::Owner {
                    return Err(GroupError::Denied(
                        "the owner must transfer ownership before leaving",
                    ));
                }
                self.drop_member(id, author);
            }
            Action::SetAdmin { member, admin } => {
                owner()?;
                let target = self.member_mut(*member)?;
                let next = if *admin { Role::Admin } else { Role::Member };
                if target.role == Role::Owner {
                    return Err(GroupError::Invalid("the owner's role cannot change"));
                }
                if target.role == next {
                    return Err(GroupError::Invalid("member already has that role"));
                }
                target.role = next;
            }
            Action::SetGrant { member, granted } => {
                admin()?;
                let target = self.member_mut(*member)?;
                if target.granted == *granted {
                    return Err(GroupError::Invalid(
                        "connection access is already set that way",
                    ));
                }
                target.granted = *granted;
                if !granted {
                    self.advance(id);
                }
            }
            Action::SetService { running } => {
                admin()?;
                if self.service_running == *running {
                    return Err(GroupError::Invalid("service is already in that state"));
                }
                self.service_running = *running;
                if !running {
                    self.advance(id);
                }
            }
            Action::Disconnect { member } => {
                admin()?;
                let target = self.member_mut(*member)?;
                if !target.granted {
                    return Err(GroupError::Invalid("member has no connection access"));
                }
                target.disconnected = Some(id);
                self.advance(id);
            }
            Action::ProposeTransfer { successor } => {
                owner()?;
                if *successor == author {
                    return Err(GroupError::Invalid("already the owner"));
                }
                self.member(*successor)?;
                if self.transfer.is_some() {
                    return Err(GroupError::Invalid(
                        "an ownership transfer is already pending",
                    ));
                }
                self.transfer = Some(Transfer {
                    proposal: id,
                    successor: *successor,
                });
            }
            Action::CloseTransfer { proposal } => {
                let transfer = self.pending(*proposal)?;
                if author != self.owner && author != transfer.successor {
                    return Err(GroupError::Denied("not a party to this transfer"));
                }
                self.transfer = None;
            }
            Action::AcceptTransfer { proposal } => {
                let transfer = self.pending(*proposal)?;
                if author != transfer.successor {
                    return Err(GroupError::Denied("only the successor may accept"));
                }
                let previous = self.owner;
                self.member_mut(previous)?.role = Role::Member;
                self.member_mut(author)?.role = Role::Owner;
                self.owner = author;
                self.transfer = None;
            }
            Action::SetPolicy { policy } => {
                admin()?;
                policy.validate(self)?;
                if *policy == self.policy {
                    return Err(GroupError::Invalid("policy is unchanged"));
                }
                if policy.redirects(&self.policy) {
                    self.policy_revision = id;
                    for (member_id, member) in &mut self.members {
                        member.accepted_policy = *member_id == author;
                    }
                    self.advance(id);
                }
                self.policy = policy.clone();
            }
            Action::AcceptPolicy { revision } => {
                if *revision != self.policy_revision {
                    return Err(GroupError::Invalid("that policy is no longer current"));
                }
                let me = self.member_mut(author)?;
                if me.accepted_policy {
                    return Err(GroupError::Invalid("policy already accepted"));
                }
                me.accepted_policy = true;
            }
            Action::Delete => {
                owner()?;
                self.deleted = true;
                self.service_running = false;
                self.transfer = None;
                self.advance(id);
            }
        }
        self.updated_ms = time_ms;
        Ok(())
    }
}
