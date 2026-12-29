#![allow(clippy::redundant_pub_crate, reason = "shares crate-visible helpers")]
// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authorization and admission for application relay endpoints.

use std::collections::BTreeMap;

use super::{AccessService, Connection, Response};
use crate::capability::{IntegrationCapability, ResourceKind};
use crate::channel::{Carrier, ChannelCloser};
use crate::error::AccessError;
use crate::relay::hub::{Attach, CALLER, HOST, Lane, RelayHub, RouteProbe};
use crate::relay::path::PathLeg;
use crate::relay::{
    EndReason, EndpointInfo, PathRequirements, RelayPolicy, RelayReply, RelayRequest,
    target_resource,
};
use crate::stream::{ServiceDeliveryClass, ServiceTicket, VerifiedServiceTicket};

const MAX_PENDING: usize = 256;
const MAX_PENDING_PER_GRANT: usize = 16;

/// Purpose bound to one issued ticket.
#[derive(Debug, Clone)]
pub(crate) enum Purpose {
    Host,
    Accept(String),
    Call(Option<String>, PathRequirements),
}

impl Purpose {
    const fn capability(&self) -> IntegrationCapability {
        match self {
            Self::Host | Self::Accept(_) => IntegrationCapability::ServiceRegister,
            Self::Call(..) => IntegrationCapability::ServiceRead,
        }
    }

    fn node(&self) -> Option<&str> {
        match self {
            Self::Call(node, _) => node.as_deref(),
            _ => None,
        }
    }
}

#[derive(Debug)]
struct Issued {
    purpose: Purpose,
    grant: crate::GrantId,
    expires_at: u64,
}

#[derive(Debug)]
pub(super) struct Relays {
    hub: RelayHub,
    issued: BTreeMap<[u8; 24], Issued>,
}

impl Relays {
    pub(super) fn new(server: &crate::KeyPair) -> Self {
        Self {
            hub: RelayHub::new(server.public_key().identifier()),
            issued: BTreeMap::new(),
        }
    }
}

fn reply(result: RelayReply) -> Response {
    Response::Relay {
        reply: Box::new(result),
    }
}

pub(crate) fn end_reason(error: &AccessError) -> EndReason {
    match error {
        AccessError::Revoked => EndReason::Revoked,
        AccessError::Relay(reason) => *reason,
        _ => EndReason::Expired,
    }
}

impl AccessService {
    /// Endpoints and peers the owner approved.
    #[must_use]
    pub fn relay_policy(&self) -> RelayPolicy {
        self.setting("relay")
    }

    pub(super) fn sync_relay(&self) -> &RelayHub {
        let policy = self.relay_policy();
        self.relays.hub.with(|state, now| {
            if state.policy() != &policy {
                state.set_policy(policy, now);
            }
        });
        &self.relays.hub
    }

    pub(super) fn store_relay_policy(&mut self, policy: &RelayPolicy) -> Result<(), AccessError> {
        policy.validate()?;
        if policy
            .endpoints
            .iter()
            .any(|endpoint| self.services.contains_key(&endpoint.service_id))
        {
            return Err(AccessError::Conflict);
        }
        self.put_setting("relay", policy)
    }

    /// Driver for streams that cross mesh links.
    #[must_use]
    pub fn relay_links(&self) -> RelayHub {
        self.sync_relay().clone()
    }

    /// Installs the daemon's view of routes beyond live links.
    pub fn set_route_probe(&mut self, probe: RouteProbe) {
        self.relays.hub.with(|state, _| state.set_probe(probe));
    }

    pub(super) fn relay_node(&self, endpoint: Option<&str>) {
        if let Some(endpoint) = endpoint {
            self.relays
                .hub
                .with(|state, _| state.set_node(endpoint.to_owned()));
        }
    }

    pub(super) fn relay_seen(&self, links: &[crate::delivery::PeerLink]) {
        let links = links.to_vec();
        self.sync_relay()
            .with(|state, now| state.set_links(links, now));
    }

    pub(super) fn relay_revoked(&self) {
        self.relays
            .hub
            .with(|state, now| state.revoke(|grant| self.authority.is_revoked(grant), now));
    }

    pub(super) fn relay_reserved(&self, service_id: &str) -> bool {
        self.relay_policy().endpoint(service_id).is_some()
    }

    fn attach(
        &self,
        grant: crate::GrantId,
        subject: &str,
        carrier: Option<&Carrier>,
        probe: Option<ChannelCloser>,
    ) -> Attach {
        let node = self.relays.hub.look(|state| state.node().to_owned());
        let rtt = probe.as_ref().and_then(ChannelCloser::rtt_ms);
        Attach {
            grant,
            leg: PathLeg::application(carrier, rtt, subject, &node),
            probe,
        }
    }

    fn relay_ticket(
        &mut self,
        connection: &Connection,
        subject: crate::PublicKey,
        service_id: String,
        purpose: Purpose,
        now: u64,
    ) -> Result<Response, AccessError> {
        self.relays
            .issued
            .retain(|_, issued| now < issued.expires_at);
        let mine = self
            .relays
            .issued
            .values()
            .filter(|issued| issued.grant == connection.grant_id)
            .count();
        if self.relays.issued.len() >= MAX_PENDING || mine >= MAX_PENDING_PER_GRANT {
            return Err(EndReason::Busy.into());
        }
        let ticket = ServiceTicket::issue(
            &self.server,
            self.boot_epoch,
            connection.grant_id.clone(),
            subject,
            service_id,
            ServiceDeliveryClass::Interactive,
            now,
            30,
        )?;
        self.relays.issued.insert(
            ticket.ticket_id,
            Issued {
                purpose,
                grant: ticket.grant_id.clone(),
                expires_at: ticket.expires_at,
            },
        );
        Ok(Response::ServiceTicket {
            ticket,
            delivery: ServiceDeliveryClass::Interactive,
        })
    }

    pub(super) fn relay_request(
        &mut self,
        connection: &Connection,
        request: RelayRequest,
        now: u64,
    ) -> Result<Response, AccessError> {
        match self.relay_decide(connection, request, now) {
            Err(AccessError::Relay(reason)) => Ok(reply(RelayReply::Refused { reason })),
            other => other,
        }
    }

    fn relay_grant(
        &self,
        connection: &Connection,
        capability: IntegrationCapability,
        service_id: &str,
        node: Option<&str>,
        now: u64,
    ) -> Result<crate::PublicKey, AccessError> {
        let resource = target_resource(service_id, node)?;
        let grant = self.authority.authorize(
            &connection.session_id,
            &connection.binding,
            capability,
            ResourceKind::Service,
            &resource,
            now,
        )?;
        Ok(grant.body.subject.clone())
    }

    fn relay_host(
        &self,
        connection: &Connection,
        service_id: &str,
        now: u64,
    ) -> Result<crate::PublicKey, AccessError> {
        let subject = self.relay_grant(
            connection,
            IntegrationCapability::ServiceRegister,
            service_id,
            None,
            now,
        )?;
        let id = subject.identifier();
        if !self.sync_relay().look(|state| {
            state
                .policy()
                .endpoint(service_id)
                .is_some_and(|e| e.host == id)
        }) {
            return Err(AccessError::Denied);
        }
        Ok(subject)
    }

    fn relay_caller(
        &self,
        connection: &Connection,
        service_id: &str,
        node: Option<&str>,
        now: u64,
    ) -> Result<(crate::PublicKey, Attach), AccessError> {
        let subject = self.relay_grant(
            connection,
            IntegrationCapability::ServiceRead,
            service_id,
            node,
            now,
        )?;
        let approved = self.sync_relay().look(|state| match node {
            Some(node) => state.policy().peers.contains(node),
            None => state.policy().endpoint(service_id).is_some(),
        });
        if !approved {
            return Err(AccessError::Denied);
        }
        let attach = self.attach(
            connection.grant_id.clone(),
            &subject.identifier(),
            connection.carrier.as_ref(),
            connection.probe.clone(),
        );
        Ok((subject, attach))
    }

    fn relay_decide(
        &mut self,
        connection: &Connection,
        request: RelayRequest,
        now: u64,
    ) -> Result<Response, AccessError> {
        match request {
            RelayRequest::List => {
                let grant =
                    self.authority
                        .grant_for(&connection.session_id, &connection.binding, now)?;
                let endpoints = self.sync_relay().look(|state| {
                    state
                        .policy()
                        .endpoints
                        .iter()
                        .filter(|endpoint| {
                            target_resource(&endpoint.service_id, None).is_ok_and(|id| {
                                [
                                    IntegrationCapability::ServiceRead,
                                    IntegrationCapability::ServiceRegister,
                                ]
                                .into_iter()
                                .any(|c| grant.allows(c, ResourceKind::Service, &id))
                            })
                        })
                        .map(|endpoint| EndpointInfo {
                            endpoint: endpoint.clone(),
                            hosted: state.hosted(&endpoint.service_id),
                            active: state.active(&endpoint.service_id),
                        })
                        .collect()
                });
                Ok(reply(RelayReply::Endpoints { endpoints }))
            }
            RelayRequest::Host { service_id } => {
                let subject = self.relay_host(connection, &service_id, now)?;
                if self.relays.hub.look(|state| state.hosted(&service_id)) {
                    return Err(AccessError::Conflict);
                }
                self.relay_ticket(connection, subject, service_id, Purpose::Host, now)
            }
            RelayRequest::Accept { service_id, call } => {
                let subject = self.relay_host(connection, &service_id, now)?;
                if self
                    .relays
                    .hub
                    .look(|state| state.waiting(&service_id, &call))
                    .is_none()
                {
                    return Err(EndReason::Unavailable.into());
                }
                self.relay_ticket(connection, subject, service_id, Purpose::Accept(call), now)
            }
            RelayRequest::Decline { service_id, call } => {
                self.relay_host(connection, &service_id, now)?;
                self.relays
                    .hub
                    .with(|state, at| state.decline(&service_id, &call, at))?;
                Ok(reply(RelayReply::Declined))
            }
            RelayRequest::Probe { service_id, node } => {
                let (_, attach) =
                    self.relay_caller(connection, &service_id, node.as_deref(), now)?;
                let path = self
                    .relays
                    .hub
                    .look(|state| state.preview(&service_id, node.as_deref(), attach.leg));
                Ok(reply(RelayReply::Path {
                    path: Box::new(path),
                }))
            }
            RelayRequest::Open {
                service_id,
                node,
                requires,
            } => {
                let (subject, attach) =
                    self.relay_caller(connection, &service_id, node.as_deref(), now)?;
                self.relays
                    .hub
                    .look(|state| state.admit(&service_id, node.as_deref(), &attach, &requires))?;
                self.relay_ticket(
                    connection,
                    subject,
                    service_id,
                    Purpose::Call(node, requires),
                    now,
                )
            }
        }
    }

    pub(crate) fn is_relay_ticket(&self, ticket: &[u8; 24]) -> bool {
        self.relays.issued.contains_key(ticket)
    }

    fn check_relay(
        &self,
        ticket: &VerifiedServiceTicket,
        purpose: &Purpose,
        now: u64,
    ) -> Result<(), AccessError> {
        let resource = target_resource(&ticket.service_id, purpose.node())?;
        self.authority.authorize_grant(
            &ticket.grant_id,
            &ticket.subject,
            purpose.capability(),
            ResourceKind::Service,
            &resource,
            now,
        )?;
        Ok(())
    }

    /// Spends a relay ticket and attaches its channel to the hub.
    pub(crate) fn join_relay_lane(
        &mut self,
        ticket: &ServiceTicket,
        carrier: &Carrier,
        probe: ChannelCloser,
        now: u64,
    ) -> Result<(RelayLane, Result<Lane, EndReason>), AccessError> {
        let verified = ticket.verify(&self.server.public_key(), now)?;
        if verified.server_epoch != self.boot_epoch {
            return Err(AccessError::Expired);
        }
        let purpose = self
            .relays
            .issued
            .get(&verified.ticket_id)
            .ok_or(AccessError::Denied)?
            .purpose
            .clone();
        self.check_relay(&verified, &purpose, now)?;
        self.ticket_replay
            .consume_id(verified.ticket_id, verified.expires_at, now)?;
        self.relays.issued.remove(&verified.ticket_id);
        let who = verified.subject.identifier();
        let attach = self.attach(verified.grant_id.clone(), &who, Some(carrier), Some(probe));
        let name = verified.service_id.as_str();
        let hub = self.sync_relay().clone();
        let joined = hub.with(|state, at| match &purpose {
            Purpose::Host => state
                .listen(name, &who, attach)
                .map(|owner| Lane::Listener(name.to_owned(), owner)),
            Purpose::Accept(call) => state
                .accept(name, call, &who, attach, at)
                .map(|key| Lane::Call(key, HOST)),
            Purpose::Call(node, requires) => {
                match state.call((name, node.as_deref()), &who, attach, *requires, at) {
                    Ok(key) => Ok(Lane::Call(key, CALLER)),
                    Err(AccessError::Relay(reason)) => Err(reason),
                    Err(_) => Err(EndReason::Unavailable),
                }
            }
        });
        Ok((
            RelayLane {
                hub,
                ticket: verified,
                purpose,
            },
            joined,
        ))
    }

    /// Re-checks a live relay channel.
    pub(crate) fn authorize_lane(&self, lane: &RelayLane, now: u64) -> Result<(), AccessError> {
        self.check_relay(&lane.ticket, &lane.purpose, now)
    }
}

/// Authority behind one live relay channel.
#[derive(Debug, Clone)]
pub(crate) struct RelayLane {
    pub(crate) hub: RelayHub,
    ticket: VerifiedServiceTicket,
    purpose: Purpose,
}
