// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner-approved pairing with an authenticating string shown on both sides.

use serde::{Deserialize, Serialize};

use crate::capability::CapabilityRule;
use crate::error::AccessError;
use crate::grant::{Grant, GrantId};
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

const PAIRING_DOMAIN: &[u8] = b"quantlinks.integration.pairing.v1\0";
const SAS_DOMAIN: &[u8] = b"quantlinks.integration.sas.v1\0";

/// Client's unauthenticated request to begin pairing. It grants nothing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PairingRequest {
    /// Requested application label, shown to the owner as untrusted text.
    pub label: String,
    /// Application access public key.
    pub client: PublicKey,
    /// Client nonce preventing replay of an old transcript.
    pub nonce: [u8; 24],
}

/// Pairing transcript authenticated by a short string the owner compares on
/// the trusted quantlinks surface and in the requesting application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PairingTranscript {
    /// Node/owner public key that will issue the grant.
    pub server: PublicKey,
    /// Application public key.
    pub client: PublicKey,
    /// Client nonce.
    pub client_nonce: [u8; 24],
    /// Server nonce.
    pub server_nonce: [u8; 24],
}

/// Result shown by the node after the owner selects the grant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PairingApproval {
    /// Confirmed transcript.
    pub transcript: PairingTranscript,
    /// Owner-issued grant. Issuance alone does not activate it on a session.
    pub grant: Grant,
    /// Owner signature over the confirmed transcript and grant id.
    pub confirmation: SignatureBytes,
}

/// Server-side pairing ceremony. The SAS is never secret; it detects an
/// altered transcript when compared through the owner's trusted surface.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PairingCeremony {
    /// Transcript to display and confirm.
    pub transcript: PairingTranscript,
    /// Six decimal digits derived from both keys and nonces.
    pub authenticating_string: String,
}

impl PairingCeremony {
    /// Begins pairing from a client request and a fresh server nonce.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid label or oversized/empty label.
    pub fn begin(
        server: PublicKey,
        request: &PairingRequest,
        server_nonce: [u8; 24],
    ) -> Result<Self, AccessError> {
        let label_len = request.label.chars().count();
        if label_len == 0 || label_len > 80 || request.label.chars().any(char::is_control) {
            return Err(AccessError::Invalid(
                "application label must be 1..=80 printable characters".into(),
            ));
        }
        let transcript = PairingTranscript {
            server,
            client: request.client.clone(),
            client_nonce: request.nonce,
            server_nonce,
        };
        let authenticating_string = sas(&transcript)?;
        Ok(Self {
            transcript,
            authenticating_string,
        })
    }

    /// Records owner approval and issues the durable grant.
    ///
    /// # Errors
    ///
    /// Returns an encoding, signing, or grant validation error.
    pub fn approve(
        &self,
        owner: &KeyPair,
        rules: Vec<CapabilityRule>,
        issued_at: u64,
        expires_at: u64,
    ) -> Result<PairingApproval, AccessError> {
        if owner.public_key() != self.transcript.server {
            return Err(AccessError::Authentication);
        }
        let grant = Grant::issue(
            owner,
            self.transcript.client.clone(),
            rules,
            issued_at,
            expires_at,
        )?;
        let grant_id = grant.id()?;
        let confirmation = owner.sign(&confirmation_bytes(&self.transcript, &grant_id)?)?;
        Ok(PairingApproval {
            transcript: self.transcript.clone(),
            grant,
            confirmation,
        })
    }

    /// Records owner approval for a dedicated service key and pairing request.
    /// This is the workflow used by the owner CLI after the daemon has no
    /// access to the owner authority private key.
    ///
    /// # Errors
    ///
    /// Returns authentication, signing, or grant validation failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "approval names owner authority, service key, pairing id, subject, policy, and lifetime"
    )]
    pub fn approve_bound(
        &self,
        owner: &KeyPair,
        server: PublicKey,
        pairing_id: [u8; 24],
        rules: Vec<CapabilityRule>,
        issued_at: u64,
        expires_at: u64,
    ) -> Result<PairingApproval, AccessError> {
        if owner.public_key() != self.transcript.server {
            return Err(AccessError::Authentication);
        }
        let grant = Grant::issue_with_binding(
            owner,
            self.transcript.client.clone(),
            rules,
            issued_at,
            expires_at,
            Some(server),
            Some(pairing_id),
        )?;
        let grant_id = grant.id()?;
        let confirmation = owner.sign(&confirmation_bytes(&self.transcript, &grant_id)?)?;
        Ok(PairingApproval {
            transcript: self.transcript.clone(),
            grant,
            confirmation,
        })
    }
}

impl PairingApproval {
    /// Verifies the server confirmation and grant, returning the grant id.
    /// The caller compares the SAS before calling this and pins the server
    /// key only after that comparison.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, or validation error.
    pub fn verify(&self, expected_server: &PublicKey, now: u64) -> Result<GrantId, AccessError> {
        if self.transcript.server != *expected_server {
            return Err(AccessError::Authentication);
        }
        let grant_id = self.grant.id()?;
        if self.grant.body.subject != self.transcript.client
            || self.grant.body.issuer != self.transcript.server
        {
            return Err(AccessError::Authentication);
        }
        verify_signature(
            expected_server,
            &confirmation_bytes(&self.transcript, &grant_id)?,
            &self.confirmation,
        )?;
        self.grant.verify(expected_server, now)?;
        Ok(grant_id)
    }
}

/// Computes the owner-compared pairing string.
///
/// # Errors
///
/// Returns an encoding or cryptographic failure.
pub fn authenticating_string(transcript: &PairingTranscript) -> Result<String, AccessError> {
    sas(transcript)
}

fn sas(transcript: &PairingTranscript) -> Result<String, AccessError> {
    let encoded = serde_json::to_vec(transcript)?;
    let mut message = Vec::with_capacity(SAS_DOMAIN.len().saturating_add(encoded.len()));
    message.extend_from_slice(SAS_DOMAIN);
    message.extend_from_slice(&encoded);
    let digest = net_crypto::hash::sha384(&message)?;
    let mut value = 0_u32;
    for byte in &digest[..8] {
        value = value.wrapping_mul(257).wrapping_add(u32::from(*byte));
    }
    let six_digits = value.checked_rem(1_000_000).unwrap_or(0);
    Ok(format!("{six_digits:06}"))
}

fn confirmation_bytes(
    transcript: &PairingTranscript,
    grant_id: &GrantId,
) -> Result<Vec<u8>, AccessError> {
    let mut message = Vec::from(PAIRING_DOMAIN);
    message.extend_from_slice(&serde_json::to_vec(transcript)?);
    message.extend_from_slice(grant_id.as_str().as_bytes());
    Ok(message)
}

impl PairingRequest {
    /// Creates a request and fresh nonce.
    ///
    /// # Errors
    ///
    /// Returns a cryptographic failure.
    pub fn new(label: impl Into<String>, client: PublicKey) -> Result<Self, AccessError> {
        let nonce = net_crypto::random_array::<24>()?;
        Ok(Self {
            label: label.into(),
            client,
            nonce,
        })
    }
}

/// Maximum pending pairing requests retained by owner-side state.
pub const MAX_PENDING_PAIRINGS: usize = 128;
/// Maximum lifetime of an unapproved request.
pub const MAX_PENDING_PAIRING_SECS: u64 = 10 * 60;

/// A bounded, expiring request waiting for the owner's decision. Holding one
/// grants no capability and never authorizes a control connection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PendingPairing {
    /// Random pending identifier used only by the owner surface.
    pub id: [u8; 24],
    /// Display label supplied by the unauthenticated client.
    pub label: String,
    /// Transcript and authenticating string the owner compares.
    pub ceremony: PairingCeremony,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
}

/// Owner-side pending pairing queue. It contains no private keys and caps both
/// request count and lifetime. Approval consumes the request atomically.
#[derive(Debug, Default)]
pub struct PairingRegistry {
    pending: Vec<PendingPairing>,
}

impl PairingRegistry {
    /// Submits a pairing request for owner review. The queue is bounded and
    /// expired requests are removed first.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid label, full queue, or randomness.
    pub fn submit(
        &mut self,
        server: &PublicKey,
        request: &PairingRequest,
        now: u64,
        lifetime: u64,
    ) -> Result<PendingPairing, AccessError> {
        self.expire(now);
        if self.pending.len() >= MAX_PENDING_PAIRINGS {
            return Err(AccessError::Invalid(
                "too many pending pairing requests".into(),
            ));
        }
        if lifetime == 0 || lifetime > MAX_PENDING_PAIRING_SECS {
            return Err(AccessError::Invalid(
                "pairing request lifetime is outside limits".into(),
            ));
        }
        if self
            .pending
            .iter()
            .any(|pending| pending.ceremony.transcript.client == request.client)
        {
            return Err(AccessError::Invalid(
                "a pairing request for this key is already pending".into(),
            ));
        }
        let nonce = net_crypto::random_array::<24>()?;
        let ceremony = PairingCeremony::begin(server.clone(), request, nonce)?;
        let pending = PendingPairing {
            id: net_crypto::random_array::<24>()?,
            label: request.label.clone(),
            ceremony,
            expires_at: now.saturating_add(lifetime),
        };
        self.pending.push(pending.clone());
        Ok(pending)
    }

    /// Returns unexpired requests for a trusted owner surface. Labels are
    /// untrusted text and must be rendered as text, never as instructions.
    pub fn list(&mut self, now: u64) -> &[PendingPairing] {
        self.expire(now);
        self.pending.as_slice()
    }

    /// Removes a pending request without issuing authority.
    ///
    /// # Errors
    ///
    /// Returns an error when the request is unknown or expired.
    pub fn deny(&mut self, id: &[u8; 24], now: u64) -> Result<(), AccessError> {
        self.expire(now);
        let before = self.pending.len();
        self.pending.retain(|pending| pending.id != *id);
        if self.pending.len() == before {
            return Err(AccessError::Invalid("unknown pairing request".into()));
        }
        Ok(())
    }

    /// Approves exactly one pending request with the owner key. The caller
    /// must already have obtained explicit owner presence and selected the
    /// displayed capabilities; this method provides atomic decision semantics.
    ///
    /// # Errors
    ///
    /// Returns an error for an unknown/expired request, incorrect owner key,
    /// invalid grant rules, or signing failure.
    pub fn approve(
        &mut self,
        id: &[u8; 24],
        owner: &KeyPair,
        rules: Vec<CapabilityRule>,
        now: u64,
        grant_lifetime: u64,
    ) -> Result<PairingApproval, AccessError> {
        self.expire(now);
        let index = self
            .pending
            .iter()
            .position(|pending| pending.id == *id)
            .ok_or_else(|| AccessError::Invalid("unknown pairing request".into()))?;
        let pending = self
            .pending
            .get(index)
            .cloned()
            .ok_or_else(|| AccessError::Invalid("unknown pairing request".into()))?;
        if pending.expires_at <= now {
            return Err(AccessError::Expired);
        }
        let expires_at = now.saturating_add(grant_lifetime);
        let approval = pending.ceremony.approve(owner, rules, now, expires_at)?;
        self.pending.remove(index);
        Ok(approval)
    }

    /// Completes a pending request with an owner-signed approval prepared by
    /// the owner CLI. The daemon verifies the signature and never holds the
    /// owner private key.
    ///
    /// # Errors
    ///
    /// Returns unknown/expired request, transcript mismatch, invalid grant
    /// binding, or authentication failure.
    pub fn complete_signed(
        &mut self,
        id: &[u8; 24],
        approval: &PairingApproval,
        owner: &PublicKey,
        service_key: &PublicKey,
        now: u64,
    ) -> Result<GrantId, AccessError> {
        self.expire(now);
        let index = self
            .pending
            .iter()
            .position(|pending| pending.id == *id)
            .ok_or_else(|| AccessError::Invalid("unknown pairing request".into()))?;
        let pending = self
            .pending
            .get(index)
            .cloned()
            .ok_or_else(|| AccessError::Invalid("unknown pairing request".into()))?;
        if pending.expires_at <= now {
            return Err(AccessError::Expired);
        }
        if approval.transcript != pending.ceremony.transcript {
            return Err(AccessError::Authentication);
        }
        let grant_id = approval.verify(owner, now)?;
        if approval.grant.body.server.as_ref() != Some(service_key)
            || approval.grant.body.pairing_id != Some(*id)
            || approval.grant.body.subject != pending.ceremony.transcript.client
        {
            return Err(AccessError::Authentication);
        }
        self.pending.remove(index);
        Ok(grant_id)
    }

    /// Removes expired requests.
    pub fn expire(&mut self, now: u64) {
        self.pending.retain(|pending| now < pending.expires_at);
    }
}

/// Signed admission to submit a remote pairing request. It never grants
/// capabilities; owner approval still produces the grant on the node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PairingInvitation {
    /// Random single-use identifier.
    pub id: [u8; 24],
    /// Pinned owner access public key.
    pub server: PublicKey,
    /// Endpoint text interpreted by the remote transport.
    pub endpoint: String,
    /// High-entropy admission secret presented with the request.
    pub secret: [u8; 32],
    /// Dedicated service key pinned for the remote node, when remote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<PublicKey>,
    /// Pinned SHA-384/256-bit TLS certificate fingerprint for remote QUIC.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tls_fingerprint: Option<[u8; 32]>,
    /// DER certificate corresponding to the pinned fingerprint, so a remote
    /// client can verify it without trust on first use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub certificate_der: Option<Vec<u8>>,
    /// Creation time in Unix seconds.
    pub issued_at: u64,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
    /// Owner signature over the invitation.
    pub signature: SignatureBytes,
}

impl PairingInvitation {
    /// Creates a short-lived, single-use remote pairing invitation.
    ///
    /// # Errors
    ///
    /// Returns an error for an invalid endpoint, lifetime, randomness, or
    /// owner signing failure.
    pub fn issue(
        owner: &KeyPair,
        endpoint: impl Into<String>,
        issued_at: u64,
        lifetime: u64,
    ) -> Result<Self, AccessError> {
        let endpoint_text = endpoint.into();
        if endpoint_text.is_empty()
            || endpoint_text.len() > 512
            || endpoint_text.chars().any(char::is_control)
        {
            return Err(AccessError::Invalid("invalid invitation endpoint".into()));
        }
        if lifetime == 0 || lifetime > 3600 {
            return Err(AccessError::Invalid(
                "invitation lifetime is outside limits".into(),
            ));
        }
        let mut invitation = Self {
            id: net_crypto::random_array::<24>()?,
            server: owner.public_key(),
            endpoint: endpoint_text,
            secret: net_crypto::random_array::<32>()?,
            service: None,
            tls_fingerprint: None,
            certificate_der: None,
            issued_at,
            expires_at: issued_at.saturating_add(lifetime),
            signature: owner.sign(b"")?,
        };
        invitation.signature = owner.sign(&invitation_bytes(&invitation)?)?;
        Ok(invitation)
    }

    /// Creates a remote pairing invitation pinned to the dedicated service key
    /// and TLS certificate fingerprint.
    ///
    /// # Errors
    ///
    /// Returns an error for invalid endpoint, lifetime, randomness, or signing.
    pub fn issue_remote(
        owner: &KeyPair,
        service: PublicKey,
        certificate_der: Vec<u8>,
        endpoint: impl Into<String>,
        issued_at: u64,
        lifetime: u64,
    ) -> Result<Self, AccessError> {
        let digest = net_crypto::hash::sha384(&certificate_der)?;
        let mut tls_fingerprint = [0_u8; 32];
        tls_fingerprint.copy_from_slice(&digest[..32]);
        let mut invitation = Self::issue(owner, endpoint, issued_at, lifetime)?;
        invitation.service = Some(service);
        invitation.tls_fingerprint = Some(tls_fingerprint);
        invitation.certificate_der = Some(certificate_der);
        invitation.signature = owner.sign(&invitation_bytes(&invitation)?)?;
        Ok(invitation)
    }

    /// Verifies signature, subject-independent fields, and expiry.
    ///
    /// # Errors
    ///
    /// Returns an authentication, expiry, or validation error.
    pub fn verify(&self, owner: &PublicKey, now: u64) -> Result<(), AccessError> {
        if self.server != *owner {
            return Err(AccessError::Authentication);
        }
        if now >= self.expires_at || self.issued_at >= self.expires_at {
            return Err(AccessError::Expired);
        }
        if self.endpoint.is_empty()
            || self.endpoint.len() > 512
            || self.endpoint.chars().any(char::is_control)
        {
            return Err(AccessError::Invalid("invalid invitation endpoint".into()));
        }
        verify_signature(owner, &invitation_bytes(self)?, &self.signature)
    }
}

/// One-time admission verifier retained by the node. Expired identifiers are
/// discarded because expiry already prevents use.
#[derive(Debug, Default)]
pub struct InvitationAdmissions {
    consumed: Vec<[u8; 24]>,
}

impl InvitationAdmissions {
    /// Verifies and consumes an invitation. A second use fails even while the
    /// signed invitation has not expired.
    ///
    /// # Errors
    ///
    /// Returns signature, expiry, or replay failure.
    pub fn accept(
        &mut self,
        invitation: &PairingInvitation,
        owner: &PublicKey,
        now: u64,
    ) -> Result<(), AccessError> {
        invitation.verify(owner, now)?;
        if self.consumed.contains(&invitation.id) {
            return Err(AccessError::Revoked);
        }
        if self.consumed.len() >= MAX_PENDING_PAIRINGS.saturating_mul(4) {
            return Err(AccessError::Invalid(
                "invitation admissions are full".into(),
            ));
        }
        self.consumed.push(invitation.id);
        Ok(())
    }
}

fn invitation_bytes(invitation: &PairingInvitation) -> Result<Vec<u8>, AccessError> {
    let unsigned = (
        invitation.id,
        &invitation.server,
        &invitation.endpoint,
        invitation.secret,
        &invitation.service,
        invitation.tls_fingerprint,
        &invitation.certificate_der,
        invitation.issued_at,
        invitation.expires_at,
    );
    let encoded = serde_json::to_vec(&unsigned)?;
    let mut message = Vec::from(b"quantlinks.integration.invitation.v1\0");
    message.extend_from_slice(&encoded);
    Ok(message)
}
