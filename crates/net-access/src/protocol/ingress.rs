// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner settings and the node's side of cross-node delivery.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use super::{AccessService, Connection, Response};
use crate::capability::IntegrationCapability;
use crate::command::{IngressPolicy, NodeSettings, OwnerCommand, SignedCommand};
use crate::content::{ContentMode, ObjectBody, ObjectDocument, ObjectHeader, ObjectId};
use crate::delivery::{
    DeliveryState, DeliveryStatus, MAX_RADIO_OBJECT_BYTES, OfferDecision, PeerLink, Refusal,
};
use crate::error::AccessError;
use crate::transfer::ObjectSummary;

const MAX_DELIVERED: usize = 512;

/// Tells the service how much the path to a destination can carry.
pub type RouteLimit = Arc<dyn Fn(&str) -> Option<u64> + Send + Sync>;

#[derive(Default)]
pub(super) struct Routes {
    pub(super) limit: Option<RouteLimit>,
    progress: BTreeMap<(String, Vec<u8>), DeliveryStatus>,
    links: Vec<PeerLink>,
    pub(super) endpoint: Option<String>,
}

/// A queued or completed delivery in an owner report.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeliveryRecord {
    /// Destination endpoint.
    pub destination: String,
    /// Object.
    pub object_id: ObjectId,
    /// Expiry of the object in Unix seconds.
    pub expires_at: u64,
    /// Progress.
    pub status: DeliveryStatus,
}

/// Owner view of cross-node delivery.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeliveryReport {
    /// This node's mesh endpoint.
    pub endpoint: Option<String>,
    /// Linked peers.
    pub links: Vec<PeerLink>,
    /// Queued deliveries.
    pub queued: Vec<DeliveryRecord>,
    /// Recently completed deliveries.
    pub delivered: Vec<DeliveryRecord>,
    /// Largest encoded object accepted for a radio path.
    pub max_radio_object_bytes: u64,
}

fn plain(state: DeliveryState) -> DeliveryStatus {
    DeliveryStatus {
        state,
        sent: 0,
        attempts: 0,
        refusal: None,
    }
}

impl AccessService {
    pub(super) fn setting<T: DeserializeOwned + Default>(&self, name: &str) -> T {
        self.extra
            .settings
            .get(name)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
            .unwrap_or_default()
    }

    pub(super) fn put_setting<T: Serialize>(
        &mut self,
        name: &str,
        value: &T,
    ) -> Result<(), AccessError> {
        self.extra
            .settings
            .insert(name.to_owned(), serde_json::to_value(value)?);
        Ok(())
    }

    /// Returns owner-controlled settings.
    #[must_use]
    pub fn settings(&self) -> NodeSettings {
        NodeSettings {
            sequence: self.setting("command-sequence"),
            ingress: self.setting("ingress"),
            presence: self.presence_policy(),
            relay: self.relay_policy(),
        }
    }

    /// Verifies and durably applies one owner-signed command.
    pub fn apply_command(&mut self, command: &SignedCommand, now: u64) -> Result<u64, AccessError> {
        let body = command.verify(&self.owner, &self.server.public_key(), now)?;
        if body.sequence <= self.setting::<u64>("command-sequence") {
            return Err(AccessError::Conflict);
        }
        let applied = self.transact(|service| {
            service.put_setting("command-sequence", &body.sequence)?;
            match body.action {
                OwnerCommand::SetIngress { policy } => {
                    policy.validate()?;
                    service.put_setting("ingress", &policy)?;
                }
                OwnerCommand::SetPresence { policy } => {
                    service.put_setting("presence", &policy)?;
                }
                OwnerCommand::SetRelay { policy } => service.store_relay_policy(&policy)?,
                OwnerCommand::SetRemote { listen } => {
                    // The host runtime acts on this once the sequence commits.
                    if let Some(listen) = &listen {
                        listen.parse::<std::net::SocketAddr>().map_err(|_| {
                            AccessError::Invalid("remote listen address is invalid".into())
                        })?;
                    }
                    service.put_setting("remote", &listen.map(|_| command))?;
                }
            }
            Ok(body.sequence)
        });
        self.sync_relay();
        applied
    }

    /// Number of live control sessions.
    #[must_use]
    pub fn session_count(&self) -> usize {
        self.authority.session_count()
    }

    /// Address the owner last enabled for the remote listener. The stored
    /// command must still carry the owner's signature for this node.
    #[must_use]
    pub fn remote_setting(&self) -> Option<std::net::SocketAddr> {
        let command: SignedCommand = self.setting::<Option<SignedCommand>>("remote")?;
        let claimed = command.inspect().ok()?;
        let applied_at = claimed.expires_at.checked_sub(1)?;
        let body = command
            .verify(&self.owner, &self.server.public_key(), applied_at)
            .ok()?;
        match body.action {
            OwnerCommand::SetRemote {
                listen: Some(listen),
            } if body.sequence <= self.setting::<u64>("command-sequence") => listen.parse().ok(),
            _ => None,
        }
    }

    /// Forgets the stored listener setting, for instance when it could not
    /// be honored. Only a new signed command can enable it again.
    pub fn forget_remote_setting(&mut self) -> Result<(), AccessError> {
        self.transact(|service| service.put_setting("remote", &None::<SignedCommand>))
    }

    /// Whether an arriving object belongs to a mailbox hosted by this node.
    fn hosts(&self, body: &ObjectBody) -> bool {
        let mailbox = &body.recipient.mailbox;
        let wrapped = |key: &str| {
            body.key_wraps
                .iter()
                .any(|wrap| wrap.recipient_key_id == key)
        };
        match body.recipient.mode {
            ContentMode::ServiceTerminated => self
                .service_keys
                .get(mailbox)
                .is_some_and(|key| wrapped(key.key_id())),
            ContentMode::PersonalEndpoint => self.directories.get(mailbox).is_some_and(|dir| {
                dir.body.devices.iter().any(|device| {
                    device
                        .encryption_key
                        .key_id()
                        .is_ok_and(|key| wrapped(&key))
                })
            }),
        }
    }

    fn check_ingress(&self, peer: &str, header: &ObjectHeader) -> Result<(), AccessError> {
        let policy: IngressPolicy = self.setting("ingress");
        let size = header.layout().total_len();
        let body = header.body();
        policy.admit(
            peer,
            &body.recipient.mailbox,
            &body.sender.identifier(),
            size,
            self.objects.used_by(peer),
            self.hosts(body),
        )?;
        self.objects.check_capacity(size)
    }

    /// Pre-admits an offered object.
    #[must_use]
    pub fn offer_ingress(&self, peer: &str, object: &ObjectId, total: u64) -> OfferDecision {
        let policy: IngressPolicy = self.setting("ingress");
        if let Err(error) = policy.admit_peer(peer, total) {
            return OfferDecision::Refuse(Refusal::from(&error));
        }
        if self.objects.header(object).is_some() {
            return OfferDecision::Stored;
        }
        if self.objects.used_by(peer).saturating_add(total) > policy.peer_quota_bytes {
            return OfferDecision::Refuse(Refusal::Quota);
        }
        match self.objects.check_capacity(total) {
            Ok(()) => OfferDecision::Accept,
            Err(error) => OfferDecision::Refuse(Refusal::from(&error)),
        }
    }

    /// Stores an object from another node after admission. Callers verify
    /// the object with [`ObjectDocument::checked`] beforehand.
    pub fn admit_ingress(
        &mut self,
        peer: &str,
        object: &ObjectDocument,
        header: ObjectHeader,
        now: u64,
    ) -> Result<ObjectSummary, AccessError> {
        header.body().check_time(now)?;
        if *header.id() != object.id {
            return Err(AccessError::Authentication);
        }
        if let Some(stored) = self.objects.header(header.id()) {
            self.setting::<IngressPolicy>("ingress")
                .admit_peer(peer, 0)?;
            return Ok(stored.summary());
        }
        self.check_ingress(peer, &header)?;
        self.transact(|service| {
            service
                .objects
                .insert(object, header, Some(peer.to_owned()))
        })
    }

    /// Removes an outbox entry whose destination confirmed storage.
    pub fn complete_delivery(
        &mut self,
        destination: &str,
        object: &ObjectId,
    ) -> Result<(), AccessError> {
        let Some(entry) = self
            .outbox
            .iter()
            .find(|entry| entry.destination == destination && entry.object_id == *object)
            .cloned()
        else {
            return Ok(());
        };
        self.transact(|service| {
            service.outbox.retain(|known| *known != entry);
            let mut delivered: Vec<super::OutboxEntry> = service.setting("delivered");
            delivered.push(entry.clone());
            let excess = delivered.len().saturating_sub(MAX_DELIVERED);
            delivered.drain(..excess);
            service.put_setting("delivered", &delivered)
        })?;
        self.routes
            .progress
            .remove(&(destination.to_owned(), object.as_bytes().to_vec()));
        Ok(())
    }

    pub(super) fn prune_delivered(&mut self, now: u64) -> Result<(), AccessError> {
        let mut delivered: Vec<super::OutboxEntry> = self.setting("delivered");
        let before = delivered.len();
        delivered.retain(|entry| now < entry.expires_at);
        if delivered.len() != before {
            self.put_setting("delivered", &delivered)?;
        }
        Ok(())
    }

    /// Installs the check that bounds object size per destination.
    pub fn set_route_limit(&mut self, endpoint: Option<String>, limit: RouteLimit) {
        self.relay_node(endpoint.as_deref());
        self.routes.endpoint = endpoint;
        self.routes.limit = Some(limit);
    }

    pub(super) fn check_route(&self, destination: &str, size: u64) -> Result<(), AccessError> {
        if let Some(limit) = self
            .routes
            .limit
            .as_ref()
            .and_then(|limit| limit(destination))
            && size > limit
        {
            return Err(AccessError::Invalid(format!(
                "object exceeds the {limit}-byte limit of the path to this destination"
            )));
        }
        Ok(())
    }

    /// Publishes engine progress for status queries.
    pub fn publish_delivery(
        &mut self,
        links: Vec<PeerLink>,
        progress: Vec<(String, ObjectId, DeliveryStatus)>,
    ) {
        self.relay_seen(&links);
        self.routes.links = links;
        self.routes.progress = progress
            .into_iter()
            .map(|(peer, id, status)| ((peer, id.as_bytes().to_vec()), status))
            .collect();
    }

    fn status_of(&self, destination: &str, object: &ObjectId) -> DeliveryStatus {
        let matches = |entry: &&super::OutboxEntry| {
            entry.destination == destination && entry.object_id == *object
        };
        if self.outbox.iter().any(|entry| matches(&entry)) {
            return self
                .routes
                .progress
                .get(&(destination.to_owned(), object.as_bytes().to_vec()))
                .cloned()
                .unwrap_or_else(|| plain(DeliveryState::Queued));
        }
        let delivered: Vec<super::OutboxEntry> = self.setting("delivered");
        plain(if delivered.iter().any(|entry| matches(&entry)) {
            DeliveryState::Delivered
        } else {
            DeliveryState::Unknown
        })
    }

    /// Reports links and deliveries to the owner.
    #[must_use]
    pub fn delivery_report(&self) -> DeliveryReport {
        let record = |entry: &super::OutboxEntry| DeliveryRecord {
            destination: entry.destination.clone(),
            object_id: entry.object_id.clone(),
            expires_at: entry.expires_at,
            status: self.status_of(&entry.destination, &entry.object_id),
        };
        let delivered: Vec<super::OutboxEntry> = self.setting("delivered");
        DeliveryReport {
            endpoint: self.routes.endpoint.clone(),
            links: self.routes.links.clone(),
            queued: self.outbox.iter().map(record).collect(),
            delivered: delivered.iter().map(record).collect(),
            max_radio_object_bytes: MAX_RADIO_OBJECT_BYTES,
        }
    }

    pub(super) fn delivery_status(
        &self,
        connection: &Connection,
        destination: &str,
        object: &ObjectId,
        now: u64,
    ) -> Result<Response, AccessError> {
        let mailbox = self
            .objects
            .header(object)
            .map(|header| header.body().recipient.mailbox.clone())
            .unwrap_or_default();
        self.authorize_object(
            connection,
            IntegrationCapability::ObjectSend,
            object,
            &mailbox,
            now,
        )?;
        Ok(Response::DeliveryStatus {
            status: self.status_of(destination, object),
        })
    }
}
