// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner presence. Sensitive operations proposed by integrations wait as
//! typed pending operations until the owner reviews and signs a single-use
//! decision bound to the operation, its revision, the requesting grant, and
//! the node.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::capability::{CapabilityRule, ResourceId, ResourceKind};
use crate::error::AccessError;
use crate::grant::{Grant, GrantId, MAX_GRANT_LIFETIME_SECS};
use crate::identity::{DeviceDirectory, DeviceRequest, is_digest};
use crate::key::{KeyPair, PublicKey, SignatureBytes, hex, verify_signature};
use crate::pairing::PairingInvitation;
use crate::protocol::ErrorCode;
use crate::resource::{ChangeOutcome, ChangeRequest, ResourceStore};
use crate::wire::domain_bytes;

const OPERATION_DOMAIN: &[u8] = b"quantlinks.access.operation.v2\0";
const DECISION_DOMAIN: &[u8] = b"quantlinks.access.operation-decision.v2\0";
const CONSENT_DOMAIN: &[u8] = b"quantlinks.access.directory-consent.v1\0";

/// Time an owner has to decide.
pub const PENDING_LIFETIME_SECS: u64 = 300;
/// Finished operations stay readable by their client for this long.
pub const RETENTION_SECS: u64 = 600;
/// Open operations one requesting application may hold.
pub const MAX_PENDING_PER_CLIENT: usize = 4;
/// Open operations one node holds.
pub const MAX_PENDING_OPERATIONS: usize = 32;
/// Largest encoded pending operation.
pub const MAX_OPERATION_BYTES: usize = 256 * 1024;
/// Encoded size of all open operations, so one listing fits a control frame.
pub const MAX_PENDING_BYTES: usize = 768 * 1024;
/// Resource addressed by grant and invitation requests.
pub const ACCESS_RESOURCE: &str = "node";
const MAX_LABEL: usize = 128;
const MAX_RULES: usize = 16;
const CLOCK_SKEW_SECS: u64 = 60;

fn invalid(message: &str) -> AccessError {
    AccessError::Invalid(message.into())
}

fn digest<T: Serialize>(domain: &[u8], value: &T) -> Result<String, AccessError> {
    Ok(hex(&net_crypto::hash::sha384(&domain_bytes(
        domain, value,
    )?)?))
}

/// Owner-chosen policy for operations beyond the fixed resource rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, default)]
pub struct PresencePolicy {
    /// Adding a device to a hosted directory needs owner approval.
    pub enrollment: bool,
    /// Integrations may propose new grants for the owner to approve.
    pub grant_requests: bool,
    /// Integrations may propose remote invitations for the owner to approve.
    pub invitation_requests: bool,
}

/// Asks the owner to issue a grant to another application key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct GrantProposal {
    /// Application key that would receive the grant.
    #[serde(with = "crate::wire::public_key")]
    #[cfg_attr(
        feature = "schema",
        schemars(schema_with = "crate::schema::public_key")
    )]
    pub subject: PublicKey,
    /// Description chosen by the requester.
    pub label: String,
    /// Requested authority.
    pub rules: Vec<CapabilityRule>,
    /// Requested lifetime.
    pub lifetime_secs: u64,
}

impl GrantProposal {
    /// Checks structural limits.
    pub fn validate(&self) -> Result<(), AccessError> {
        if self.label.len() > MAX_LABEL || self.label.chars().any(char::is_control) {
            return Err(invalid("invalid grant label"));
        }
        if self.rules.is_empty() || self.rules.len() > MAX_RULES {
            return Err(invalid("a grant proposal needs 1..=16 rules"));
        }
        if self.lifetime_secs == 0 || self.lifetime_secs > MAX_GRANT_LIFETIME_SECS {
            return Err(invalid("grant lifetime is outside limits"));
        }
        self.rules.iter().try_for_each(CapabilityRule::validate)
    }
}

/// Asks the owner to create a remote pairing invitation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct InvitationProposal {
    /// Address remote clients dial.
    pub endpoint: String,
    /// Requested lifetime.
    pub lifetime_secs: u64,
}

impl InvitationProposal {
    /// Checks structural limits.
    pub fn validate(&self) -> Result<(), AccessError> {
        if self.endpoint.is_empty()
            || self.endpoint.len() > 512
            || self
                .endpoint
                .chars()
                .any(|c| c.is_control() || c.is_whitespace())
        {
            return Err(invalid("invalid invitation endpoint"));
        }
        if self.lifetime_secs == 0 || self.lifetime_secs > 3600 {
            return Err(invalid("invitation lifetime is outside limits"));
        }
        Ok(())
    }
}

/// What an integration asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Proposal {
    /// A resource change.
    Change {
        /// The change.
        change: ChangeRequest,
    },
    /// A signed successor directory that enrolls devices.
    Enrollment {
        /// Hosted mailbox.
        mailbox: String,
        /// Successor signed by the identity root.
        directory: Box<DeviceDirectory>,
    },
    /// A new grant.
    Grant {
        /// Terms of the grant.
        grant: GrantProposal,
    },
    /// A remote invitation.
    Invitation {
        /// Terms of the invitation.
        invitation: InvitationProposal,
    },
}

/// Devices in `next` that `held` does not already enroll in the same role.
#[must_use]
pub fn enrolled_devices(held: &DeviceDirectory, next: &DeviceDirectory) -> Vec<DeviceRequest> {
    new_devices(&devices_of(held), next)
}

fn devices_of(directory: &DeviceDirectory) -> Vec<DeviceRequest> {
    directory
        .body
        .devices
        .iter()
        .map(|device| DeviceRequest {
            device: device.clone(),
            node: directory.is_node(&device.device_id),
        })
        .collect()
}

fn new_devices(held: &[DeviceRequest], next: &DeviceDirectory) -> Vec<DeviceRequest> {
    devices_of(next)
        .into_iter()
        .filter(|device| !held.contains(device))
        .collect()
}

/// The exact operation under review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Operation {
    /// A resource change at a known revision.
    Change {
        /// Kind of resource.
        kind: ResourceKind,
        /// The change.
        change: ChangeRequest,
        /// Values of the same fields at that revision.
        before: BTreeMap<String, Value>,
    },
    /// Publication of a successor directory.
    Enrollment {
        /// Hosted mailbox.
        mailbox: String,
        /// Digest of the directory being replaced.
        replaces: String,
        /// Devices enrolled before.
        before: Vec<DeviceRequest>,
        /// Successor directory.
        directory: Box<DeviceDirectory>,
    },
    /// Issuance of a grant.
    Grant {
        /// Terms of the grant.
        grant: GrantProposal,
    },
    /// Creation of an invitation.
    Invitation {
        /// Terms of the invitation.
        invitation: InvitationProposal,
    },
}

impl Operation {
    fn check(&self, resource: &ResourceId, revision: u64) -> Result<(), AccessError> {
        let target = match self {
            Self::Change { change, before, .. } => {
                if change.set.is_empty() || change.set.len() > ResourceStore::MAX_FIELDS {
                    return Err(invalid("a change must set between 1 and 64 fields"));
                }
                change
                    .set
                    .values()
                    .try_for_each(crate::resource::validate_value)?;
                if change.expected_revision.get() != revision
                    || !before.keys().eq(change.set.keys())
                {
                    return Err(AccessError::Authentication);
                }
                change.resource.as_str()
            }
            Self::Enrollment {
                mailbox,
                replaces,
                before,
                directory,
            } => {
                directory.verify()?;
                if !is_digest(replaces)
                    || before.len() > crate::identity::MAX_DEVICES
                    || directory.body.version <= revision
                {
                    return Err(AccessError::Authentication);
                }
                if directory
                    .body
                    .host
                    .as_ref()
                    .is_some_and(|host| host.mailbox != *mailbox)
                {
                    return Err(AccessError::Authentication);
                }
                mailbox.as_str()
            }
            Self::Grant { grant } => {
                grant.validate()?;
                ACCESS_RESOURCE
            }
            Self::Invitation { invitation } => {
                invitation.validate()?;
                ACCESS_RESOURCE
            }
        };
        if target == resource.as_str() {
            Ok(())
        } else {
            Err(AccessError::Authentication)
        }
    }

    /// Short stable name of the operation type.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Change { .. } => "change",
            Self::Enrollment { .. } => "enrollment",
            Self::Grant { .. } => "grant",
            Self::Invitation { .. } => "invitation",
        }
    }
}

/// Everything a decision commits to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OperationBody {
    /// Random identifier.
    pub id: String,
    /// Identifier of the node that will execute the operation.
    pub service: String,
    /// Grant under which it was requested.
    pub grant_id: GrantId,
    /// Identifier of the requesting application key.
    pub requested_by: String,
    /// Affected resource.
    pub resource: ResourceId,
    /// Revision the operation applies to.
    pub revision: u64,
    /// The operation.
    pub operation: Operation,
    /// Creation time.
    pub requested_at: u64,
    /// Time after which no decision is accepted.
    pub expires_at: u64,
}

/// One operation awaiting the owner, as shown for review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PendingOperation {
    /// Reviewed content.
    pub body: OperationBody,
    /// Digest of `body`.
    pub digest: String,
}

/// Reports whether `text` is a well-formed operation identifier.
#[must_use]
pub fn is_operation_id(text: &str) -> bool {
    text.len() == 48
        && text
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

impl PendingOperation {
    /// Assembles and digests a new operation.
    pub fn new(
        service: &PublicKey,
        grant: &Grant,
        resource: ResourceId,
        revision: u64,
        operation: Operation,
        now: u64,
    ) -> Result<Self, AccessError> {
        let body = OperationBody {
            id: hex(&net_crypto::random_array::<24>()?),
            service: service.identifier(),
            grant_id: grant.id()?,
            requested_by: grant.body.subject.identifier(),
            resource,
            revision,
            operation,
            requested_at: now,
            expires_at: now.saturating_add(PENDING_LIFETIME_SECS),
        };
        let pending = Self {
            digest: digest(OPERATION_DOMAIN, &body)?,
            body,
        };
        pending.check()?;
        Ok(pending)
    }

    /// Recomputes the digest and checks internal consistency, so what a
    /// reviewer reads is what the signature covers.
    pub fn check(&self) -> Result<(), AccessError> {
        let body = &self.body;
        if !is_operation_id(&body.id)
            || !is_digest(&body.service)
            || !is_digest(&body.requested_by)
            || body.expires_at <= body.requested_at
            || body.expires_at.saturating_sub(body.requested_at) > PENDING_LIFETIME_SECS
        {
            return Err(invalid("malformed pending operation"));
        }
        GrantId::from_stored(body.grant_id.as_str())?;
        ResourceId::new(body.resource.as_str())?;
        let encoded = domain_bytes(OPERATION_DOMAIN, body)?;
        if encoded.len() > MAX_OPERATION_BYTES {
            return Err(invalid("pending operation is too large"));
        }
        if hex(&net_crypto::hash::sha384(&encoded)?) != self.digest {
            return Err(AccessError::Authentication);
        }
        body.operation.check(&body.resource, body.revision)
    }

    /// Builds the text an owner reviews.
    pub fn review(&self) -> Result<Review, AccessError> {
        self.check()?;
        let mut lines = Vec::new();
        let mut line = |field: &str, before: Value, after: Value| {
            lines.push(ReviewLine {
                field: field.to_owned(),
                before,
                after,
            });
        };
        let body = &self.body;
        match &body.operation {
            Operation::Change { change, before, .. } => {
                for (field, value) in &change.set {
                    line(
                        field,
                        before.get(field).cloned().unwrap_or(Value::Null),
                        value.clone(),
                    );
                }
            }
            Operation::Enrollment {
                before, directory, ..
            } => {
                line(
                    "identity",
                    Value::Null,
                    json!(directory.body.identity.identifier()),
                );
                line(
                    "version",
                    json!(body.revision),
                    json!(directory.body.version),
                );
                line("expires_at", Value::Null, json!(directory.body.expires_at));
                line("host", Value::Null, json!(directory.body.host));
                let next = devices_of(directory);
                for device in new_devices(before, directory) {
                    let name = if device.node {
                        "add node device"
                    } else {
                        "add device"
                    };
                    line(
                        &format!("{name} {}", device.device.device_id),
                        Value::Null,
                        json!(device.fingerprint()?),
                    );
                }
                for device in before.iter().filter(|device| !next.contains(device)) {
                    line(
                        &format!("remove device {}", device.device.device_id),
                        json!(device.fingerprint()?),
                        Value::Null,
                    );
                }
            }
            Operation::Grant { grant } => {
                line("label", Value::Null, json!(grant.label));
                line("subject", Value::Null, json!(grant.subject.identifier()));
                line("lifetime_secs", Value::Null, json!(grant.lifetime_secs));
                for rule in &grant.rules {
                    for selector in &rule.resources {
                        line(
                            "allow",
                            Value::Null,
                            json!({"capability": rule.capability, "kind": selector.kind, "resource": selector.id}),
                        );
                    }
                }
            }
            Operation::Invitation { invitation } => {
                line("endpoint", Value::Null, json!(invitation.endpoint));
                line(
                    "lifetime_secs",
                    Value::Null,
                    json!(invitation.lifetime_secs),
                );
            }
        }
        Ok(Review {
            id: body.id.clone(),
            operation: body.operation.name().to_owned(),
            resource: body.resource.as_str().to_owned(),
            revision: body.revision,
            requested_by: body.requested_by.clone(),
            grant_id: body.grant_id.as_str().to_owned(),
            expires_at: body.expires_at,
            digest: self.digest.clone(),
            approved: true,
            lines,
        })
    }
}

/// One exact field value under review.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReviewLine {
    /// Field name.
    pub field: String,
    /// Current value.
    pub before: Value,
    /// Proposed value.
    pub after: Value,
}

/// Owner-facing rendering of one pending operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Review {
    /// Operation identifier.
    pub id: String,
    /// Operation type.
    pub operation: String,
    /// Affected resource.
    pub resource: String,
    /// Affected revision.
    pub revision: u64,
    /// Requesting application key identifier.
    pub requested_by: String,
    /// Grant of the requester.
    pub grant_id: String,
    /// Deadline.
    pub expires_at: u64,
    /// Digest the reviewer confirms.
    pub digest: String,
    /// Whether the owner is about to approve.
    pub approved: bool,
    /// Exact values.
    pub lines: Vec<ReviewLine>,
}

/// Proves that the owner is present before a decision is signed.
pub trait PresenceProvider {
    /// Name shown to the owner.
    fn name(&self) -> &str;

    /// Whether presence can be established now.
    fn available(&self) -> bool;

    /// Establishes presence for this review and releases the owner key.
    fn confirm(&mut self, review: &Review) -> Result<KeyPair, AccessError>;
}

/// Presence proven by the passphrase of an encrypted owner keystore.
pub struct PassphrasePresence<F> {
    unlock: Option<F>,
}

impl<F> core::fmt::Debug for PassphrasePresence<F> {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str("PassphrasePresence")
    }
}

impl<F: FnOnce() -> Result<KeyPair, AccessError>> PassphrasePresence<F> {
    /// Wraps a single-use unlock. `None` means no passphrase was offered.
    pub const fn new(unlock: Option<F>) -> Self {
        Self { unlock }
    }
}

impl<F: FnOnce() -> Result<KeyPair, AccessError>> PresenceProvider for PassphrasePresence<F> {
    fn name(&self) -> &'static str {
        "passphrase"
    }

    fn available(&self) -> bool {
        self.unlock.is_some()
    }

    fn confirm(&mut self, _review: &Review) -> Result<KeyPair, AccessError> {
        let unlock = self
            .unlock
            .take()
            .ok_or_else(|| invalid("owner presence is unavailable"))?;
        unlock()
    }
}

/// Owner-signed record produced alongside an approval.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Artifact {
    /// The operation needs nothing more.
    #[default]
    None,
    /// The issued grant.
    Grant {
        /// Grant matching the proposal.
        grant: Box<Grant>,
    },
    /// The issued invitation.
    Invitation {
        /// Invitation matching the proposal.
        invitation: Box<PairingInvitation>,
    },
}

/// Public facts about the node that a signer needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeIdentity {
    /// Expected owner key.
    pub owner: PublicKey,
    /// Service key.
    pub service: PublicKey,
    /// Certificate pinned by remote invitations.
    pub certificate: Vec<u8>,
}

/// Owner decision on one pending operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct OperationDecision {
    /// Signed content.
    pub body: DecisionBody,
    /// Artifact matched by `body.artifact`.
    pub artifact: Artifact,
    /// Owner signature.
    #[serde(with = "crate::wire::signature")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::signature"))]
    pub signature: SignatureBytes,
}

/// Signed part of a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DecisionBody {
    /// Operation identifier.
    pub id: String,
    /// Node identifier.
    pub service: String,
    /// Requesting grant.
    pub grant_id: GrantId,
    /// Affected resource.
    pub resource: ResourceId,
    /// Affected revision.
    pub revision: u64,
    /// Digest of the whole operation.
    pub digest: String,
    /// Approve or deny.
    pub approved: bool,
    /// Digest of the accompanying artifact.
    pub artifact: String,
    /// Last moment the node accepts this decision.
    pub expires_at: u64,
}

// The legacy JSON form of grants and invitations is deterministic.
fn artifact_digest(artifact: &Artifact) -> Result<String, AccessError> {
    digest(DECISION_DOMAIN, artifact)
}

impl OperationDecision {
    /// Signs the decision the owner made after reading `reviewed`.
    pub fn sign(
        provider: &mut dyn PresenceProvider,
        node: &NodeIdentity,
        pending: &PendingOperation,
        reviewed: &str,
        approved: bool,
        now: u64,
    ) -> Result<Self, AccessError> {
        let mut review = pending.review()?;
        review.approved = approved;
        if reviewed != pending.digest {
            return Err(AccessError::Conflict);
        }
        if pending.body.service != node.service.identifier() {
            return Err(AccessError::BindingMismatch);
        }
        if now >= pending.body.expires_at {
            return Err(AccessError::Expired);
        }
        if !provider.available() {
            return Err(AccessError::Invalid(format!(
                "owner presence provider {} is unavailable",
                provider.name()
            )));
        }
        let owner = provider.confirm(&review)?;
        if owner.public_key() != node.owner {
            return Err(AccessError::Authentication);
        }
        let artifact = match (&pending.body.operation, approved) {
            (_, false) | (Operation::Change { .. } | Operation::Enrollment { .. }, true) => {
                Artifact::None
            }
            (Operation::Grant { grant }, true) => Artifact::Grant {
                grant: Box::new(Grant::issue_with_binding(
                    &owner,
                    grant.subject.clone(),
                    grant.rules.clone(),
                    now,
                    now.saturating_add(grant.lifetime_secs),
                    Some(node.service.clone()),
                    None,
                )?),
            },
            (Operation::Invitation { invitation }, true) => Artifact::Invitation {
                invitation: Box::new(PairingInvitation::issue_remote(
                    &owner,
                    node.service.clone(),
                    node.certificate.clone(),
                    invitation.endpoint.as_str(),
                    now,
                    invitation.lifetime_secs,
                )?),
            },
        };
        Self::sign_raw(&owner, pending, approved, artifact, pending.body.expires_at)
    }

    /// Signs a raw decision. The node still enforces every rule in
    /// [`OperationDecision::verify`].
    pub fn sign_raw(
        owner: &KeyPair,
        pending: &PendingOperation,
        approved: bool,
        artifact: Artifact,
        expires_at: u64,
    ) -> Result<Self, AccessError> {
        let body = DecisionBody {
            id: pending.body.id.clone(),
            service: pending.body.service.clone(),
            grant_id: pending.body.grant_id.clone(),
            resource: pending.body.resource.clone(),
            revision: pending.body.revision,
            digest: pending.digest.clone(),
            approved,
            artifact: artifact_digest(&artifact)?,
            expires_at,
        };
        Ok(Self {
            signature: owner.sign(&domain_bytes(DECISION_DOMAIN, &body)?)?,
            body,
            artifact,
        })
    }

    /// Authenticates the decision without looking at its operation.
    pub fn authenticate(&self, owner: &PublicKey, now: u64) -> Result<(), AccessError> {
        if now >= self.body.expires_at {
            return Err(AccessError::Expired);
        }
        verify_signature(
            owner,
            &domain_bytes(DECISION_DOMAIN, &self.body)?,
            &self.signature,
        )?;
        if self.body.artifact != artifact_digest(&self.artifact)? {
            return Err(AccessError::Authentication);
        }
        Ok(())
    }

    /// Verifies that this decision covers exactly `pending` on this node.
    pub fn verify(
        &self,
        owner: &PublicKey,
        service: &PublicKey,
        pending: &PendingOperation,
        now: u64,
    ) -> Result<(), AccessError> {
        self.authenticate(owner, now)?;
        pending.check()?;
        let (held, signed) = (&pending.body, &self.body);
        if held.service != service.identifier() || signed.service != held.service {
            return Err(AccessError::BindingMismatch);
        }
        if signed.id != held.id
            || signed.grant_id != held.grant_id
            || signed.resource != held.resource
            || signed.revision != held.revision
            || signed.digest != pending.digest
        {
            return Err(AccessError::Authentication);
        }
        if now >= held.expires_at || signed.expires_at > held.expires_at {
            return Err(AccessError::Expired);
        }
        let issued_within = |issued: u64, expires: u64, lifetime: u64| {
            issued.saturating_add(CLOCK_SKEW_SECS) >= held.requested_at
                && issued < held.expires_at
                && issued <= now.saturating_add(CLOCK_SKEW_SECS)
                && expires.checked_sub(issued) == Some(lifetime)
        };
        let fits = match (&held.operation, &self.artifact, signed.approved) {
            (_, Artifact::None, false)
            | (Operation::Change { .. } | Operation::Enrollment { .. }, Artifact::None, true) => {
                true
            }
            (Operation::Grant { grant }, Artifact::Grant { grant: issued }, true) => {
                issued.verify(owner, now)?;
                let terms = &issued.body;
                terms.subject == grant.subject
                    && terms.rules == grant.rules
                    && terms.server.as_ref() == Some(service)
                    && terms.pairing_id.is_none()
                    && issued_within(terms.issued_at, terms.expires_at, grant.lifetime_secs)
            }
            (
                Operation::Invitation { invitation },
                Artifact::Invitation { invitation: issued },
                true,
            ) => {
                issued.verify(owner, now)?;
                issued.endpoint == invitation.endpoint
                    && issued.service.as_ref() == Some(service)
                    && issued_within(
                        issued.issued_at,
                        issued.expires_at,
                        invitation.lifetime_secs,
                    )
            }
            _ => false,
        };
        if fits {
            Ok(())
        } else {
            Err(AccessError::Authentication)
        }
    }
}

/// Owner consent for one exact directory published over the admin path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DirectoryConsent {
    /// Deadline.
    pub expires_at: u64,
    /// Owner signature.
    #[serde(with = "crate::wire::signature")]
    #[cfg_attr(feature = "schema", schemars(schema_with = "crate::schema::signature"))]
    pub signature: SignatureBytes,
}

impl DirectoryConsent {
    fn message(
        service: &PublicKey,
        mailbox: &str,
        directory: &DeviceDirectory,
        expires_at: u64,
    ) -> Result<Vec<u8>, AccessError> {
        domain_bytes(
            CONSENT_DOMAIN,
            &(service.identifier(), mailbox, directory.mark()?, expires_at),
        )
    }

    /// Consents to publishing `directory` at `mailbox` on one node.
    pub fn create(
        owner: &KeyPair,
        service: &PublicKey,
        mailbox: &str,
        directory: &DeviceDirectory,
        now: u64,
    ) -> Result<Self, AccessError> {
        let expires_at = now.saturating_add(3600);
        Ok(Self {
            signature: owner.sign(&Self::message(service, mailbox, directory, expires_at)?)?,
            expires_at,
        })
    }

    /// Verifies consent.
    pub fn verify(
        &self,
        owner: &PublicKey,
        service: &PublicKey,
        mailbox: &str,
        directory: &DeviceDirectory,
        now: u64,
    ) -> Result<(), AccessError> {
        if now >= self.expires_at {
            return Err(AccessError::Expired);
        }
        verify_signature(
            owner,
            &Self::message(service, mailbox, directory, self.expires_at)?,
            &self.signature,
        )
    }
}

/// Result of an executed operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum Executed {
    /// The change was applied.
    Change {
        /// Outcome.
        outcome: ChangeOutcome,
    },
    /// The directory was published.
    Enrollment {
        /// Published version.
        version: u64,
    },
    /// The grant was registered.
    Grant {
        /// The new grant.
        grant: Box<Grant>,
    },
    /// The invitation was registered.
    Invitation {
        /// The new invitation.
        invitation: Box<PairingInvitation>,
    },
}

/// Lifecycle of a pending operation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum OperationState {
    /// Waiting for the owner.
    Pending,
    /// Approved and executed.
    Applied {
        /// Result.
        result: Executed,
    },
    /// Denied by the owner.
    Denied,
    /// Withdrawn by the requester.
    Cancelled,
    /// No decision arrived in time.
    Expired,
    /// Approved, but execution failed, for example on a stale revision.
    Failed {
        /// Reason.
        code: ErrorCode,
    },
}

/// An operation and its state.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OperationStatus {
    /// The operation.
    pub pending: PendingOperation,
    /// Current state.
    pub status: OperationState,
}

/// Coarse lifecycle state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Stage {
    /// Waiting for the owner.
    Pending,
    /// Executed.
    Applied,
    /// Denied by the owner.
    Denied,
    /// Withdrawn.
    Cancelled,
    /// Timed out.
    Expired,
    /// Execution failed.
    Failed,
}

/// Compact listing entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct OperationSummary {
    /// Operation identifier.
    pub id: String,
    /// Operation type.
    pub operation: String,
    /// Affected resource.
    pub resource: ResourceId,
    /// Affected revision.
    pub revision: u64,
    /// Deadline.
    pub expires_at: u64,
    /// Lifecycle stage.
    pub stage: Stage,
}

impl OperationSummary {
    /// Summarizes one operation.
    #[must_use]
    pub fn of(status: &OperationStatus) -> Self {
        let body = &status.pending.body;
        Self {
            id: body.id.clone(),
            operation: body.operation.name().to_owned(),
            resource: body.resource.clone(),
            revision: body.revision,
            expires_at: body.expires_at,
            stage: match status.status {
                OperationState::Pending => Stage::Pending,
                OperationState::Applied { .. } => Stage::Applied,
                OperationState::Denied => Stage::Denied,
                OperationState::Cancelled => Stage::Cancelled,
                OperationState::Expired => Stage::Expired,
                OperationState::Failed { .. } => Stage::Failed,
            },
        }
    }
}
