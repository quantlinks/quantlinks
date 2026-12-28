// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Local owner administration and pairing wire messages. These messages
//! carry public records and owner signatures, never private keys.

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::grant::Grant;
use crate::pairing::{PairingApproval, PairingInvitation, PairingRequest, PendingPairing};
use crate::protocol::AccessSnapshot;
use crate::session::RevocationEpoch;

/// Requests accepted by the daemon's user-scoped owner administration endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Explicitly enable the remote QUIC listener at one address.
    EnableRemote {
        /// Socket address text.
        listen: String,
    },
    /// Disable the remote listener.
    DisableRemote,
    /// Return current listener state.
    RemoteStatus,
}

/// Responses from the owner administration endpoint.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum AdminResponse {
    /// Runtime identity information.
    Info {
        /// Pinned owner authority public key.
        owner: crate::key::PublicKey,
        /// Pinned integration service public key.
        service: crate::key::PublicKey,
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
