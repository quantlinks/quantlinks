// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Hosting and calling end-to-end encrypted application endpoints.

use net_access::protocol::CAP_RELAY;
pub use net_access::relay::path::{
    FastPath, LegKind, LegTransport, ObservedRoute, PathLeg, PathRequirements, PathScope,
    Protection,
};
pub use net_access::relay::{
    ConnectOptions, EndReason, EndpointInfo, Established, IncomingCall, PathReport, Polled,
    RelayEvent, RelayListener, RelayReceiver, RelaySender, RelayStream, ServiceType,
};
use net_access::relay::{RelayReply, RelayRequest};
use net_access::{AccessError, Channel, KeyPair, PublicKey, Request, Response, ServiceTicket};

use crate::{AccessClient, unexpected};

/// What finishing a [`PendingStream`] does.
#[derive(Debug)]
enum Intent {
    Call(ConnectOptions),
    Accept(String),
}

/// An admitted stream whose handshake has not run. Finishing it needs no
/// control session, so several can be established in parallel.
#[derive(Debug)]
pub struct PendingStream {
    channel: Channel,
    ticket: ServiceTicket,
    key: KeyPair,
    intent: Intent,
}

impl PendingStream {
    /// Runs the handshake, accepting the caller named by the node.
    pub fn finish(self) -> Result<RelayStream, AccessError> {
        self.finish_with(|_| true)
    }

    /// Runs the handshake. A host may refuse the verified caller key.
    pub fn finish_with(
        self,
        admit: impl FnOnce(&PublicKey) -> bool,
    ) -> Result<RelayStream, AccessError> {
        match &self.intent {
            Intent::Call(options) => {
                RelayStream::connect(self.channel, &self.ticket, &self.key, options)
            }
            Intent::Accept(call) => {
                RelayStream::accept(self.channel, &self.ticket, &self.key, call, admit)
            }
        }
    }
}

impl AccessClient {
    fn relay_call(&mut self, request: RelayRequest) -> Result<Response, AccessError> {
        if !self.capabilities().iter().any(|name| name == CAP_RELAY) {
            return Err(net_access::ErrorCode::Unsupported.into());
        }
        let response = self.call(Request::Relay { request })?;
        if let Response::Relay { reply } = &response
            && let RelayReply::Refused { reason } = **reply
        {
            return Err(reason.into());
        }
        Ok(response)
    }

    fn relay_reply(&mut self, request: RelayRequest) -> Result<RelayReply, AccessError> {
        match self.relay_call(request)? {
            Response::Relay { reply } => Ok(*reply),
            _ => Err(unexpected()),
        }
    }

    fn relay_channel(
        &mut self,
        service_id: &str,
        request: RelayRequest,
    ) -> Result<(ServiceTicket, Channel), AccessError> {
        let Response::ServiceTicket { ticket, .. } = self.relay_call(request)? else {
            return Err(unexpected());
        };
        if ticket.service_id != service_id {
            return Err(unexpected());
        }
        let channel = self.channel(ticket.ticket_id)?;
        Ok((ticket, channel))
    }

    fn pending(
        &mut self,
        service_id: &str,
        request: RelayRequest,
        intent: Intent,
    ) -> Result<PendingStream, AccessError> {
        let (ticket, channel) = self.relay_channel(service_id, request)?;
        Ok(PendingStream {
            channel,
            ticket,
            key: self.link().application.duplicate()?,
            intent,
        })
    }

    /// Lists approved application endpoints this grant may use.
    pub fn endpoints(&mut self) -> Result<Vec<EndpointInfo>, AccessError> {
        match self.relay_reply(RelayRequest::List)? {
            RelayReply::Endpoints { endpoints } => Ok(endpoints),
            _ => Err(unexpected()),
        }
    }

    /// Reports the path a stream to this endpoint would take now.
    pub fn probe_path(
        &mut self,
        service_id: &str,
        node: Option<&str>,
    ) -> Result<PathReport, AccessError> {
        match self.relay_reply(RelayRequest::Probe {
            service_id: service_id.to_owned(),
            node: node.map(str::to_owned),
        })? {
            RelayReply::Path { path } => {
                path.validate()?;
                Ok(*path)
            }
            _ => Err(unexpected()),
        }
    }

    /// Starts hosting an endpoint the owner approved for this application.
    pub fn host_endpoint(&mut self, service_id: &str) -> Result<RelayListener, AccessError> {
        let (ticket, channel) = self.relay_channel(
            service_id,
            RelayRequest::Host {
                service_id: service_id.to_owned(),
            },
        )?;
        RelayListener::open(channel, &ticket, &self.link().application)
            .map_err(|error| self.explain(error))
    }

    /// Begins calling an endpoint on this node or on mesh node `node`.
    /// Refusal is reported here, and nothing is stored for later delivery.
    pub fn begin_call(
        &mut self,
        service_id: &str,
        node: Option<&str>,
        options: ConnectOptions,
    ) -> Result<PendingStream, AccessError> {
        let requires: PathRequirements = options.requires;
        self.pending(
            service_id,
            RelayRequest::Open {
                service_id: service_id.to_owned(),
                node: node.map(str::to_owned),
                requires,
            },
            Intent::Call(options),
        )
    }

    /// Calls an endpoint and completes the end-to-end handshake.
    pub fn connect_endpoint(
        &mut self,
        service_id: &str,
        node: Option<&str>,
        options: ConnectOptions,
    ) -> Result<RelayStream, AccessError> {
        self.begin_call(service_id, node, options)?
            .finish()
            .map_err(|error| self.explain(error))
    }

    /// Begins accepting an announced call.
    pub fn begin_accept(
        &mut self,
        listener: &RelayListener,
        call: &IncomingCall,
    ) -> Result<PendingStream, AccessError> {
        let service_id = &listener.endpoint().service_id;
        self.pending(
            service_id,
            RelayRequest::Accept {
                service_id: service_id.clone(),
                call: call.call.clone(),
            },
            Intent::Accept(call.call.clone()),
        )
    }

    /// Refuses an announced call.
    pub fn decline_call(
        &mut self,
        listener: &RelayListener,
        call: &IncomingCall,
    ) -> Result<(), AccessError> {
        match self.relay_reply(RelayRequest::Decline {
            service_id: listener.endpoint().service_id.clone(),
            call: call.call.clone(),
        })? {
            RelayReply::Declined => Ok(()),
            _ => Err(unexpected()),
        }
    }
}
