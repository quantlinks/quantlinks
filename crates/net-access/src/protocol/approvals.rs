// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Queue of operations awaiting an owner decision.

use std::collections::BTreeMap;

use super::{AccessService, CAP_APPROVALS, Connection, ErrorCode, Response, write_capability};
use crate::capability::{IntegrationCapability, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::grant::Grant;
use crate::identity::{DeviceDirectory, DeviceRequest};
use crate::presence::{
    ACCESS_RESOURCE, Artifact, DirectoryConsent, Executed, MAX_PENDING_OPERATIONS,
    MAX_PENDING_PER_CLIENT, Operation, OperationDecision, OperationState, OperationStatus,
    PendingOperation, PresencePolicy, Proposal, RETENTION_SECS, enrolled_devices,
};
use crate::resource::{ChangeRequest, ResourceSchema, ResourceSnapshot};

const MAX_RETAINED: usize = 64;
const MAX_RETAINED_PER_CLIENT: usize = 8;
const MAX_GRANTED: usize = 1024;

type Admission = Box<dyn Fn(crate::PairingInvitation, u64) -> Result<(), AccessError> + Send>;

struct Entry {
    status: OperationStatus,
    subject: crate::PublicKey,
    key: Option<String>,
    finished: u64,
}

#[derive(Default)]
pub(super) struct Approvals {
    entries: BTreeMap<String, Entry>,
    invitations: Option<Admission>,
}

fn reply(status: OperationStatus) -> Response {
    Response::Operation {
        operation: Box::new(status),
    }
}

impl Entry {
    fn open(&self) -> bool {
        self.status.status == OperationState::Pending
    }

    fn finish(&mut self, state: OperationState, now: u64) {
        self.status.status = state;
        self.finished = now;
    }
}

impl Approvals {
    fn prune(&mut self, now: u64) {
        for entry in self.entries.values_mut() {
            let deadline = entry.status.pending.body.expires_at;
            if entry.open() && now >= deadline {
                entry.finish(OperationState::Expired, deadline);
            }
        }
        self.entries
            .retain(|_, entry| entry.open() || now < entry.finished.saturating_add(RETENTION_SECS));
    }

    fn evict(&mut self, client: Option<&str>) {
        loop {
            let mine = |entry: &&Entry| {
                client.is_none_or(|id| entry.status.pending.body.requested_by == id)
            };
            let limit = if client.is_some() {
                MAX_RETAINED_PER_CLIENT
            } else {
                MAX_RETAINED
            };
            if self.entries.values().filter(mine).count() < limit {
                return;
            }
            let oldest = self
                .entries
                .values()
                .filter(mine)
                .filter(|entry| !entry.open())
                .min_by_key(|entry| entry.finished)
                .map(|entry| entry.status.pending.body.id.clone());
            match oldest {
                Some(id) => drop(self.entries.remove(&id)),
                None => return,
            }
        }
    }
}

impl AccessService {
    /// Current owner presence policy.
    #[must_use]
    pub fn presence_policy(&self) -> PresencePolicy {
        self.setting("presence")
    }

    /// Installs the hook that admits invitations issued through approvals.
    pub fn set_invitation_admission(
        &mut self,
        admit: impl Fn(crate::PairingInvitation, u64) -> Result<(), AccessError> + Send + 'static,
    ) {
        self.approvals.invitations = Some(Box::new(admit));
    }

    fn grant_of(&self, connection: &Connection, now: u64) -> Result<Grant, AccessError> {
        self.authority
            .grant_for(&connection.session_id, &connection.binding, now)
            .cloned()
    }

    fn allowed(
        &self,
        connection: &Connection,
        capability: IntegrationCapability,
        kind: ResourceKind,
        id: &ResourceId,
        now: u64,
    ) -> Result<Grant, AccessError> {
        self.authority
            .authorize(
                &connection.session_id,
                &connection.binding,
                capability,
                kind,
                id,
                now,
            )
            .cloned()
    }

    /// Resolves a change target and authorizes the caller.
    pub(super) fn writable(
        &self,
        connection: &Connection,
        id: &ResourceId,
        now: u64,
    ) -> Result<(ResourceSnapshot, ResourceSchema), AccessError> {
        let snapshot = self.resource_snapshot(id).ok_or(AccessError::Denied)?;
        let capability = write_capability(snapshot.kind).ok_or(AccessError::Denied)?;
        self.allowed(connection, capability, snapshot.kind, id, now)?;
        let schema = match self.provider.as_deref() {
            Some(provider) => provider.schema(id),
            None => self.resources.schema(id).cloned(),
        }
        .ok_or(AccessError::Denied)?;
        Ok((snapshot, schema))
    }

    fn enqueue(
        &mut self,
        grant: &Grant,
        resource: ResourceId,
        revision: u64,
        operation: Operation,
        key: Option<&str>,
        now: u64,
    ) -> Result<Response, AccessError> {
        self.approvals.prune(now);
        let grant_id = grant.id()?;
        // Repeating a request shows the same operation.
        for entry in self.approvals.entries.values() {
            let body = &entry.status.pending.body;
            if body.grant_id != grant_id {
                continue;
            }
            let same = body.operation == operation && body.revision == revision;
            if key.is_some() && entry.key.as_deref() == key {
                if !same {
                    return Err(AccessError::Invalid(
                        "idempotency key was used for another change".into(),
                    ));
                }
                return Ok(reply(entry.status.clone()));
            }
            if same && entry.open() {
                return Ok(reply(entry.status.clone()));
            }
        }
        let requester = grant.body.subject.identifier();
        let open = || self.approvals.entries.values().filter(|entry| entry.open());
        let mine = open()
            .filter(|entry| entry.status.pending.body.requested_by == requester)
            .count();
        if mine >= MAX_PENDING_PER_CLIENT || open().count() >= MAX_PENDING_OPERATIONS {
            return Err(AccessError::Invalid("too many pending operations".into()));
        }
        let pending = PendingOperation::new(
            &self.server.public_key(),
            grant,
            resource,
            revision,
            operation,
            now,
        )?;
        self.approvals.evict(Some(&requester));
        self.approvals.evict(None);
        let status = OperationStatus {
            pending,
            status: OperationState::Pending,
        };
        self.approvals.entries.insert(
            status.pending.body.id.clone(),
            Entry {
                status: status.clone(),
                subject: grant.body.subject.clone(),
                key: key.map(str::to_owned),
                finished: 0,
            },
        );
        Ok(reply(status))
    }

    fn queue_change(
        &mut self,
        grant: &Grant,
        snapshot: &ResourceSnapshot,
        change: &ChangeRequest,
        key: Option<&str>,
        now: u64,
    ) -> Result<Response, AccessError> {
        if snapshot.revision != change.expected_revision {
            return Err(AccessError::Conflict);
        }
        let before = change
            .set
            .keys()
            .map(|field| {
                let value = snapshot.desired.get(field).cloned().unwrap_or_default();
                (field.clone(), value)
            })
            .collect();
        self.enqueue(
            grant,
            change.resource.clone(),
            snapshot.revision.get(),
            Operation::Change {
                kind: snapshot.kind,
                change: change.clone(),
                before,
            },
            key,
            now,
        )
    }

    /// Gate in front of every direct change. `None` lets it proceed.
    pub(super) fn gate_change(
        &mut self,
        connection: &Connection,
        snapshot: &ResourceSnapshot,
        schema: &ResourceSchema,
        change: &ChangeRequest,
        key: Option<&str>,
        now: u64,
    ) -> Result<Option<Response>, AccessError> {
        if !schema.needs_approval(snapshot.kind, change)? {
            return Ok(None);
        }
        if let Some(outcome) = self.replayed(connection, change, key)? {
            return Ok(Some(Response::Change { outcome }));
        }
        if !connection.supports(CAP_APPROVALS) {
            return Err(AccessError::ApprovalRequired);
        }
        let grant = self.grant_of(connection, now)?;
        self.queue_change(&grant, snapshot, change, key, now)
            .map(Some)
    }

    fn queue_enrollment(
        &mut self,
        grant: &Grant,
        mailbox: &str,
        held: &DeviceDirectory,
        directory: &DeviceDirectory,
        now: u64,
    ) -> Result<Response, AccessError> {
        let mark = held.mark()?;
        self.enqueue(
            grant,
            ResourceId::new(mailbox)?,
            mark.version,
            Operation::Enrollment {
                mailbox: mailbox.to_owned(),
                replaces: mark.digest,
                before: held
                    .body
                    .devices
                    .iter()
                    .map(|device| DeviceRequest {
                        device: device.clone(),
                        node: held.is_node(&device.device_id),
                    })
                    .collect(),
                directory: Box::new(directory.clone()),
            },
            None,
            now,
        )
    }

    fn gated_enrollment(&self, held: &DeviceDirectory, next: &DeviceDirectory) -> bool {
        self.presence_policy().enrollment && !enrolled_devices(held, next).is_empty()
    }

    pub(super) fn gate_enrollment(
        &mut self,
        connection: &Connection,
        mailbox: &str,
        directory: &DeviceDirectory,
        now: u64,
    ) -> Result<Option<Response>, AccessError> {
        let Some(held) = self.directories.get(mailbox).cloned() else {
            return Err(AccessError::Denied);
        };
        if !self.gated_enrollment(&held, directory) {
            return Ok(None);
        }
        if !connection.supports(CAP_APPROVALS) {
            return Err(AccessError::ApprovalRequired);
        }
        let grant = self.grant_of(connection, now)?;
        self.queue_enrollment(&grant, mailbox, &held, directory, now)
            .map(Some)
    }

    /// Owner-side publication that honors the enrollment policy. An update
    /// over the admin endpoint is otherwise authorized only by the identity
    /// root, which an integration may also hold.
    pub fn publish_directory_consented(
        &mut self,
        mailbox: &str,
        directory: &DeviceDirectory,
        binding: Option<&crate::DirectoryBinding>,
        consent: Option<&DirectoryConsent>,
    ) -> Result<u64, AccessError> {
        if let Some(held) = self.directories.get(mailbox)
            && self.gated_enrollment(held, directory)
        {
            consent.ok_or(AccessError::ApprovalRequired)?.verify(
                &self.owner,
                &self.server.public_key(),
                mailbox,
                directory,
                crate::channel::unix_now(),
            )?;
        }
        self.store_directory(mailbox, directory, binding)
    }

    fn check_successor(
        &self,
        mailbox: &str,
        directory: &DeviceDirectory,
        now: u64,
    ) -> Result<DeviceDirectory, AccessError> {
        directory.verify()?;
        directory.check_fresh(now)?;
        self.check_host(mailbox, directory)?;
        self.successor_of(mailbox, directory)
    }

    pub(super) fn successor_of(
        &self,
        mailbox: &str,
        directory: &DeviceDirectory,
    ) -> Result<DeviceDirectory, AccessError> {
        // Only the owner can create the first identity binding of a mailbox.
        let existing = self.directories.get(mailbox).ok_or(AccessError::Denied)?;
        if directory.body.version <= existing.body.version {
            return Err(if directory.body.version < existing.body.version {
                AccessError::Revoked
            } else {
                AccessError::Conflict
            });
        }
        if existing.body.identity != directory.body.identity {
            return Err(AccessError::Authentication);
        }
        Ok(existing.clone())
    }

    fn access_requester(&self, connection: &Connection, now: u64) -> Result<Grant, AccessError> {
        self.allowed(
            connection,
            IntegrationCapability::AccessRequest,
            ResourceKind::Node,
            &ResourceId::new(ACCESS_RESOURCE)?,
            now,
        )
    }

    pub(super) fn propose(
        &mut self,
        connection: &Connection,
        proposal: Proposal,
        now: u64,
    ) -> Result<Response, AccessError> {
        let policy = self.presence_policy();
        match proposal {
            Proposal::Change { change } => {
                let (snapshot, schema) = self.writable(connection, &change.resource, now)?;
                schema.needs_approval(snapshot.kind, &change)?;
                let grant = self.grant_of(connection, now)?;
                self.queue_change(&grant, &snapshot, &change, None, now)
            }
            Proposal::Enrollment { mailbox, directory } => {
                let grant = self.allowed(
                    connection,
                    IntegrationCapability::DirectoryPublish,
                    ResourceKind::Mailbox,
                    &ResourceId::new(mailbox.as_str())?,
                    now,
                )?;
                let held = self.check_successor(&mailbox, &directory, now)?;
                self.queue_enrollment(&grant, &mailbox, &held, &directory, now)
            }
            Proposal::Grant { grant: wanted } => {
                let grant = self.access_requester(connection, now)?;
                if !policy.grant_requests {
                    return Err(AccessError::Denied);
                }
                self.enqueue(
                    &grant,
                    ResourceId::new(ACCESS_RESOURCE)?,
                    0,
                    Operation::Grant { grant: wanted },
                    None,
                    now,
                )
            }
            Proposal::Invitation { invitation } => {
                let grant = self.access_requester(connection, now)?;
                if !policy.invitation_requests || self.approvals.invitations.is_none() {
                    return Err(AccessError::Denied);
                }
                self.enqueue(
                    &grant,
                    ResourceId::new(ACCESS_RESOURCE)?,
                    0,
                    Operation::Invitation { invitation },
                    None,
                    now,
                )
            }
        }
    }

    fn own_entry(
        &mut self,
        connection: &Connection,
        id: &str,
        now: u64,
    ) -> Result<&mut Entry, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?
            .clone();
        self.approvals.prune(now);
        self.approvals
            .entries
            .get_mut(id)
            .filter(|entry| entry.status.pending.body.grant_id == connection.grant_id)
            .filter(|entry| in_scope(&grant, &entry.status.pending))
            .ok_or(AccessError::Denied)
    }

    pub(super) fn operation_status(
        &mut self,
        connection: &Connection,
        id: &str,
        cancel: bool,
        now: u64,
    ) -> Result<Response, AccessError> {
        let entry = self.own_entry(connection, id, now)?;
        if cancel {
            if !entry.open() {
                return Err(match entry.status.status {
                    OperationState::Expired => AccessError::Expired,
                    _ => AccessError::Conflict,
                });
            }
            entry.finish(OperationState::Cancelled, now);
        }
        Ok(reply(entry.status.clone()))
    }

    pub(super) fn list_operations(
        &mut self,
        connection: &Connection,
        now: u64,
    ) -> Result<Response, AccessError> {
        let grant = self
            .authority
            .grant_for(&connection.session_id, &connection.binding, now)?
            .clone();
        self.approvals.prune(now);
        // Summaries keep the reply inside one control frame.
        Ok(Response::Operations {
            operations: self
                .approvals
                .entries
                .values()
                .filter(|entry| entry.status.pending.body.grant_id == connection.grant_id)
                .filter(|entry| in_scope(&grant, &entry.status.pending))
                .map(|entry| crate::presence::OperationSummary::of(&entry.status))
                .collect(),
        })
    }

    /// Operations the owner can still decide.
    #[must_use]
    pub fn pending_operations(&self, now: u64) -> Vec<PendingOperation> {
        self.approvals
            .entries
            .values()
            .filter(|entry| {
                let body = &entry.status.pending.body;
                entry.open()
                    && now < body.expires_at
                    && self
                        .authority
                        .grant_by_id(&body.grant_id, &entry.subject, now)
                        .is_ok()
            })
            .map(|entry| entry.status.pending.clone())
            .collect()
    }

    /// Consumes an owner decision and executes an approved operation.
    pub fn decide(
        &mut self,
        decision: OperationDecision,
        now: u64,
    ) -> Result<OperationStatus, AccessError> {
        decision.authenticate(&self.owner, now)?;
        self.approvals.prune(now);
        let id = decision.body.id.clone();
        let entry = self.approvals.entries.get(&id).ok_or(AccessError::Denied)?;
        match entry.status.status {
            OperationState::Pending => {}
            OperationState::Expired => return Err(AccessError::Expired),
            _ => return Err(AccessError::Conflict),
        }
        let pending = entry.status.pending.clone();
        let subject = entry.subject.clone();
        let key = entry.key.clone();
        decision.verify(&self.owner, &self.server.public_key(), &pending, now)?;
        let grant = self
            .authority
            .grant_by_id(&pending.body.grant_id, &subject, now)?
            .clone();
        // Consume before any side effect so the decision works once.
        self.settle(
            &id,
            OperationState::Failed {
                code: ErrorCode::Internal,
            },
            now,
        );
        let state = if decision.body.approved {
            match self.execute(&grant, &pending, decision.artifact, key.as_deref(), now) {
                Ok(result) => OperationState::Applied { result },
                Err(error) => OperationState::Failed {
                    code: ErrorCode::from(&error),
                },
            }
        } else {
            OperationState::Denied
        };
        self.settle(&id, state.clone(), now);
        Ok(OperationStatus {
            pending,
            status: state,
        })
    }

    fn settle(&mut self, id: &str, state: OperationState, now: u64) {
        if let Some(entry) = self.approvals.entries.get_mut(id) {
            entry.finish(state, now);
        }
    }

    fn execute(
        &mut self,
        grant: &Grant,
        pending: &PendingOperation,
        artifact: Artifact,
        key: Option<&str>,
        now: u64,
    ) -> Result<Executed, AccessError> {
        let body = &pending.body;
        let require = |capability, kind| {
            if grant.allows(capability, kind, &body.resource) {
                Ok(())
            } else {
                Err(AccessError::Denied)
            }
        };
        match (&body.operation, artifact) {
            (Operation::Change { kind, change, .. }, _) => {
                require(write_capability(*kind).ok_or(AccessError::Denied)?, *kind)?;
                let current = self
                    .resource_snapshot(&change.resource)
                    .ok_or(AccessError::Conflict)?;
                if current.kind != *kind || current.revision != change.expected_revision {
                    return Err(AccessError::Conflict);
                }
                let outcome = if self.provider.is_some() {
                    self.apply_once(&body.grant_id, change, key)?
                } else {
                    self.transact(|service| service.apply_once(&body.grant_id, change, key))?
                };
                Ok(Executed::Change { outcome })
            }
            (
                Operation::Enrollment {
                    mailbox,
                    replaces,
                    directory,
                    ..
                },
                _,
            ) => {
                require(
                    IntegrationCapability::DirectoryPublish,
                    ResourceKind::Mailbox,
                )?;
                let held = self.directories.get(mailbox).ok_or(AccessError::Conflict)?;
                if held.mark()?.digest != *replaces {
                    return Err(AccessError::Conflict);
                }
                self.check_successor(mailbox, directory, now)?;
                self.transact(|service| {
                    service
                        .directories
                        .insert(mailbox.clone(), (**directory).clone());
                    Ok(())
                })?;
                Ok(Executed::Enrollment {
                    version: directory.body.version,
                })
            }
            (Operation::Grant { .. }, Artifact::Grant { grant: issued }) => {
                require(IntegrationCapability::AccessRequest, ResourceKind::Node)?;
                if !self.presence_policy().grant_requests {
                    return Err(AccessError::Denied);
                }
                if self.authority.export_grants().0.len() >= MAX_GRANTED {
                    return Err(AccessError::Invalid("too many grants".into()));
                }
                self.register_grant((*issued).clone(), now)?;
                Ok(Executed::Grant { grant: issued })
            }
            (Operation::Invitation { .. }, Artifact::Invitation { invitation }) => {
                require(IntegrationCapability::AccessRequest, ResourceKind::Node)?;
                if !self.presence_policy().invitation_requests {
                    return Err(AccessError::Denied);
                }
                let admit = self
                    .approvals
                    .invitations
                    .as_ref()
                    .ok_or(AccessError::Denied)?;
                admit((*invitation).clone(), now)?;
                Ok(Executed::Invitation { invitation })
            }
            _ => Err(AccessError::Authentication),
        }
    }
}

/// A narrowed session sees only operations it could have proposed itself.
fn in_scope(grant: &Grant, pending: &PendingOperation) -> bool {
    if !grant.is_narrowed() {
        return true;
    }
    let body = &pending.body;
    let (capability, kind) = match &body.operation {
        Operation::Change { kind, .. } => match write_capability(*kind) {
            Some(capability) => (capability, *kind),
            None => return false,
        },
        Operation::Enrollment { .. } => (
            IntegrationCapability::DirectoryPublish,
            ResourceKind::Mailbox,
        ),
        Operation::Grant { .. } | Operation::Invitation { .. } => {
            (IntegrationCapability::AccessRequest, ResourceKind::Node)
        }
    };
    grant.allows(capability, kind, &body.resource)
}
