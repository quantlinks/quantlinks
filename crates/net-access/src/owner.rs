// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local owner administration and pairing wire messages. These messages
//! carry public records and owner signatures, never private keys.

use serde::{Deserialize, Serialize};

use crate::content::EncryptionKey;
use crate::error::AccessError;
use crate::grant::Grant;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};
use crate::pairing::{PairingApproval, PairingInvitation, PairingRequest, PendingPairing};
use crate::protocol::AccessSnapshot;
use crate::session::RevocationEpoch;

/// Requests accepted by the daemon's user-scoped owner administration endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "method", rename_all = "kebab-case")]
pub enum AdminRequest {
    /// Return pinned keys, epoch, and local endpoint information.
    Info,
    /// Return pending pairing requests for owner display.
    ListPending,
    /// Return public grants, revocations, and resource state.
    Snapshot,
    /// Submit an owner-signed pairing approval.
    SubmitApproval {
        /// Pending request identifier.
        id: [u8; 24],
        /// Owner-signed approval; grant is bound to the service key.
        approval: PairingApproval,
    },
    /// Deny a pending request.
    DenyPairing {
        /// Pending request identifier.
        id: [u8; 24],
    },
    /// Register an owner-signed revocation epoch.
    SubmitRevocation {
        /// Monotonic owner-signed record.
        record: RevocationEpoch,
    },
    /// Register an owner-signed grant outside pairing.
    RegisterGrant {
        /// Signed grant.
        grant: Grant,
    },
    /// Register an expiring single-use remote pairing invitation.
    RegisterInvitation {
        /// Owner-signed invitation.
        invitation: PairingInvitation,
    },
    /// List active registered invitations without secrets.
    ListInvitations,
    /// Return current listener state.
    RemoteStatus,
    /// Enroll a node-held service encryption key using an owner-signed record.
    EnrollService {
        /// Owner-signed mailbox/public-key binding.
        enrollment: ServiceEnrollment,
        /// Private encryption key for daemon-side service-terminated decrypt.
        private_key: Vec<u8>,
    },
    /// List enrolled service mailboxes and public encryption keys.
    ListServices,
    /// List pending owner-presence operations.
    ListPendingOperations,
    /// Deliver an owner-signed decision on a pending operation.
    SubmitDecision {
        /// Signed decision.
        decision: Box<crate::presence::OperationDecision>,
    },
    /// Publish a signed personal device directory.
    PublishDeviceDirectory {
        /// Personal identity mailbox.
        mailbox: String,
        /// Signed directory.
        directory: crate::DeviceDirectory,
        /// Owner-signed binding; required the first time a mailbox is bound.
        #[serde(default)]
        binding: Option<DirectoryBinding>,
        /// Owner consent, required when policy gates enrollment.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        consent: Option<crate::presence::DirectoryConsent>,
    },
    /// Applies an owner-signed command.
    SubmitCommand {
        /// Signed command.
        command: crate::command::SignedCommand,
    },
    /// Reads owner-controlled settings.
    Settings,
    /// Reads cross-node delivery state.
    DeliveryReport,
    /// Lists hosted and learned device directories.
    ListDirectories,
}

/// Responses from the owner administration endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AdminResponse {
    /// Runtime identity information.
    Info {
        /// Pinned owner authority public key.
        owner: PublicKey,
        /// Pinned integration service public key.
        service: PublicKey,
        /// Current revocation epoch.
        revocation_epoch: u64,
        /// Active local control endpoint text.
        local_control: String,
        /// DER certificate pinned by remote invitations.
        remote_certificate: Vec<u8>,
        /// SHA-384/256-bit fingerprint of the remote certificate.
        remote_tls_fingerprint: [u8; 32],
    },
    /// Pending pairing requests.
    Pending {
        /// Unexpired requests.
        pending: Vec<PendingPairing>,
    },
    /// Public durable snapshot.
    Snapshot {
        /// Public access state.
        snapshot: AccessSnapshot,
    },
    /// Request accepted.
    Accepted {
        /// Non-secret result text.
        detail: String,
    },
    /// Invitations without admission secrets.
    Invitations {
        /// Identifier, endpoint, and expiry.
        invitations: Vec<InvitationSummary>,
    },
    /// Remote listener state.
    RemoteStatus {
        /// Whether enabled.
        enabled: bool,
        /// Bound address text, when enabled.
        listen: Option<String>,
    },
    /// Operations awaiting an owner decision.
    PendingOperations {
        /// Pending operations.
        pending: Vec<crate::presence::PendingOperation>,
    },
    /// Outcome of an accepted decision.
    Decided {
        /// The settled operation.
        operation: Box<crate::presence::OperationStatus>,
    },
    /// Enrolled node service mailboxes.
    Services {
        /// Public service encryption keys only.
        services: Vec<ServicePublic>,
    },
    /// Owner-controlled settings.
    Settings {
        /// Settings.
        settings: crate::command::NodeSettings,
    },
    /// Cross-node delivery state.
    DeliveryReport {
        /// Report.
        report: crate::protocol::DeliveryReport,
    },
    /// Known device directories.
    Directories {
        /// Hosted directories first.
        directories: Vec<crate::protocol::DirectoryEntry>,
    },
    /// Request rejected with a stable public category.
    Error {
        /// Stable category.
        code: crate::protocol::ErrorCode,
        /// Closed-category text safe for display.
        message: String,
    },
}

/// Non-secret invitation metadata shown by the owner CLI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InvitationSummary {
    /// Invitation identifier.
    pub id: [u8; 24],
    /// Endpoint text.
    pub endpoint: String,
    /// Exclusive expiry.
    pub expires_at: u64,
}

/// Unauthenticated pairing requests accepted at the dedicated pairing
/// endpoint. They grant no capability.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "method", rename_all = "kebab-case")]
pub enum PairingClientRequest {
    /// Submit a pairing request and obtain the authenticating string.
    Begin {
        /// Client label, key, and nonce.
        request: PairingRequest,
    },
    /// Poll a pending request for the owner-signed grant.
    Poll {
        /// Pending identifier returned by `Begin`.
        id: [u8; 24],
    },
    /// Cancel a pending request (owner denial remains authoritative).
    Cancel {
        /// Pending identifier returned by `Begin`.
        id: [u8; 24],
    },
}

/// Pairing endpoint responses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum PairingClientResponse {
    /// Request is waiting for owner approval.
    Pending {
        /// Pending identifier and ceremony.
        pending: PendingPairing,
    },
    /// Owner approved the request; the client verifies the owner signature.
    Approved {
        /// Owner-signed grant.
        grant: Grant,
    },
    /// Request was denied, expired, or unknown.
    Notice {
        /// Stable category.
        code: crate::protocol::ErrorCode,
    },
}

impl From<&AccessError> for PairingClientResponse {
    fn from(error: &AccessError) -> Self {
        Self::Notice {
            code: crate::protocol::ErrorCode::from(error),
        }
    }
}

/// Owner-signed enrollment of a node-held service encryption key.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ServiceEnrollment {
    /// Bound mailbox and public encryption key.
    pub mailbox: String,
    /// Public ML-KEM-1024 key used by senders for service-terminated objects.
    pub public_key: EncryptionKey,
    /// Creation time in Unix seconds.
    pub issued_at: u64,
    /// Owner authority signature.
    pub signature: SignatureBytes,
}

impl ServiceEnrollment {
    /// Creates an owner-signed service mailbox enrollment.
    ///
    /// # Errors
    ///
    /// Returns mailbox validation, encoding, or signing failure.
    pub fn create(
        owner: &KeyPair,
        mailbox: impl Into<String>,
        public_key: EncryptionKey,
        issued_at: u64,
    ) -> Result<Self, AccessError> {
        let mailbox = mailbox.into();
        validate_mailbox(&mailbox)?;
        let mut enrollment = Self {
            mailbox,
            public_key,
            issued_at,
            signature: owner.sign(b"")?,
        };
        enrollment.signature = owner.sign(&service_enrollment_bytes(&enrollment)?)?;
        Ok(enrollment)
    }

    /// Verifies the owner signature and mailbox bounds.
    ///
    /// # Errors
    ///
    /// Returns authentication or validation failure.
    pub fn verify(&self, owner: &PublicKey) -> Result<(), AccessError> {
        validate_mailbox(&self.mailbox)?;
        verify_signature(owner, &service_enrollment_bytes(self)?, &self.signature)
    }
}

fn validate_mailbox(mailbox: &str) -> Result<(), AccessError> {
    if mailbox.is_empty() || mailbox.len() > 256 || mailbox.chars().any(char::is_control) {
        return Err(AccessError::Invalid("invalid service mailbox".into()));
    }
    Ok(())
}

fn service_enrollment_bytes(enrollment: &ServiceEnrollment) -> Result<Vec<u8>, AccessError> {
    const DOMAIN: &[u8] = b"quantlinks.integration.service-enrollment.v1\0";
    let encoded = serde_json::to_vec(&(
        &enrollment.mailbox,
        &enrollment.public_key,
        enrollment.issued_at,
    ))?;
    let mut output = Vec::with_capacity(DOMAIN.len().saturating_add(encoded.len()));
    output.extend_from_slice(DOMAIN);
    output.extend_from_slice(&encoded);
    Ok(output)
}

/// Public service mailbox metadata shown by the owner CLI/UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ServicePublic {
    /// Service mailbox identifier.
    pub mailbox: String,
    /// Public encryption key for for senders.
    pub public_key: EncryptionKey,
    /// Stable key identifier used in object recipient key wraps.
    pub key_id: String,
}

/// Owner-signed authorization binding a mailbox to one personal identity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DirectoryBinding {
    /// Bound mailbox.
    pub mailbox: String,
    /// Personal identity root key allowed to sign directories for it.
    pub identity: PublicKey,
    /// Creation time in Unix seconds.
    pub issued_at: u64,
    /// Owner authority signature.
    pub signature: SignatureBytes,
}

impl DirectoryBinding {
    /// Signs a mailbox-to-identity binding with the owner authority key.
    ///
    /// # Errors
    ///
    /// Returns mailbox validation, encoding, or signing failure.
    pub fn create(
        owner: &KeyPair,
        mailbox: &str,
        identity: PublicKey,
        issued_at: u64,
    ) -> Result<Self, AccessError> {
        validate_mailbox(mailbox)?;
        let signature = owner.sign(&directory_binding_bytes(mailbox, &identity, issued_at)?)?;
        Ok(Self {
            mailbox: mailbox.to_owned(),
            identity,
            issued_at,
            signature,
        })
    }

    /// Verifies that the owner authorized this identity for this mailbox.
    ///
    /// # Errors
    ///
    /// Returns authentication failure.
    pub fn verify(
        &self,
        owner: &PublicKey,
        mailbox: &str,
        directory: &crate::DeviceDirectory,
    ) -> Result<(), AccessError> {
        validate_mailbox(&self.mailbox)?;
        if self.mailbox != mailbox || self.identity != directory.body.identity {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            owner,
            &directory_binding_bytes(&self.mailbox, &self.identity, self.issued_at)?,
            &self.signature,
        )
    }
}

fn directory_binding_bytes(
    mailbox: &str,
    identity: &PublicKey,
    issued_at: u64,
) -> Result<Vec<u8>, AccessError> {
    let mut output = Vec::from(b"quantlinks.integration.directory-binding.v1\0");
    output.extend_from_slice(&serde_json::to_vec(&(mailbox, identity, issued_at))?);
    Ok(output)
}
