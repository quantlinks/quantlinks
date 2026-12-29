// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Interactive service stream tickets and bounded opaque frames.

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::grant::GrantId;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

const STREAM_TICKET_DOMAIN: &[u8] = b"quantlinks.integration.stream-ticket.v1\0";
const STREAM_PROOF_DOMAIN: &[u8] = b"quantlinks.integration.stream-proof.v1\0";

/// Maximum payload bytes in one interactive stream frame.
pub const MAX_STREAM_FRAME_BYTES: usize = 64 * 1024;
/// Maximum interactive stream ticket lifetime in seconds.
pub const MAX_STREAM_TICKET_LIFETIME_SECS: u64 = 300;

/// Built-in service behavior. Payloads remain opaque to the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceStreamMode {
    /// Echo opaque frames with backpressure; useful for connectivity and
    /// end-to-end encrypted live streams.
    Echo,
    /// Pair two authorized streams and relay opaque frames between them.
    Relay,
}

/// Result of joining a relay service. The first participant waits for a peer;
/// the second receives both directions.
pub(crate) enum RelayJoin {
    Waiting(RelayWaiting),
    Paired(RelayPaired),
}

/// First relay participant waiting for a peer.
pub(crate) struct RelayWaiting {
    pub(crate) incoming: tokio::sync::mpsc::Receiver<StreamFrame>,
    pub(crate) pair: tokio::sync::mpsc::UnboundedReceiver<tokio::sync::mpsc::Sender<StreamFrame>>,
}

/// Two paired relay participants.
pub(crate) struct RelayPaired {
    pub(crate) incoming: tokio::sync::mpsc::Receiver<StreamFrame>,
    pub(crate) outgoing: tokio::sync::mpsc::Sender<StreamFrame>,
}

/// Interaction class reported to clients. There is no silent fallback to
/// store-and-forward for an interactive service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServiceDeliveryClass {
    /// Interactive reliable ordered stream.
    Interactive,
}

/// Signed authorization for one interactive service data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceTicket {
    /// Single-use random identifier.
    pub ticket_id: [u8; 24],
    /// Daemon boot generation.
    pub server_epoch: [u8; 24],
    /// Grant authorizing the stream.
    pub grant_id: GrantId,
    /// Device/application key authenticating the stream.
    pub subject: PublicKey,
    /// Service identifier.
    pub service_id: String,
    /// Interaction delivery class.
    pub delivery: ServiceDeliveryClass,
    /// Exclusive expiry in Unix seconds.
    pub expires_at: u64,
    /// Integration service signature.
    pub signature: SignatureBytes,
}

/// Verified stream ticket data.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedServiceTicket {
    /// Ticket identifier.
    pub ticket_id: [u8; 24],
    /// Boot generation.
    pub server_epoch: [u8; 24],
    /// Grant identifier.
    pub grant_id: GrantId,
    /// Subject key.
    pub subject: PublicKey,
    /// Service identifier.
    pub service_id: String,
    /// Expiry.
    pub expires_at: u64,
}

impl ServiceTicket {
    /// Issues a short-lived interactive stream ticket. Caller must authorize
    /// the service and grant first.
    ///
    /// # Errors
    ///
    /// Returns validation, range, or signing failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "stream ticket fields are explicit authorization inputs"
    )]
    pub fn issue(
        server: &KeyPair,
        server_epoch: [u8; 24],
        grant_id: GrantId,
        subject: PublicKey,
        service_id: String,
        delivery: ServiceDeliveryClass,
        now: u64,
        lifetime: u64,
    ) -> Result<Self, AccessError> {
        validate_service_id(&service_id)?;
        if lifetime == 0 || lifetime > MAX_STREAM_TICKET_LIFETIME_SECS {
            return Err(AccessError::Invalid(
                "stream ticket lifetime is outside limits".into(),
            ));
        }
        let mut ticket = Self {
            ticket_id: net_crypto::random_array::<24>()?,
            server_epoch,
            grant_id,
            subject,
            service_id,
            delivery,
            expires_at: now.saturating_add(lifetime),
            signature: server.sign(b"")?,
        };
        ticket.signature = server.sign(&ticket_bytes(&ticket)?)?;
        Ok(ticket)
    }

    /// Verifies signature, range, and expiry.
    ///
    /// # Errors
    ///
    /// Returns authentication, expiry, or validation failure.
    pub fn verify(
        &self,
        server: &PublicKey,
        now: u64,
    ) -> Result<VerifiedServiceTicket, AccessError> {
        if now >= self.expires_at {
            return Err(AccessError::Expired);
        }
        validate_service_id(&self.service_id)?;
        verify_signature(server, &ticket_bytes(self)?, &self.signature)?;
        Ok(VerifiedServiceTicket {
            ticket_id: self.ticket_id,
            server_epoch: self.server_epoch,
            grant_id: self.grant_id.clone(),
            subject: self.subject.clone(),
            service_id: self.service_id.clone(),
            expires_at: self.expires_at,
        })
    }
}

/// One bounded frame on an interactive service stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum StreamFrame {
    /// Opaque application payload; the node never interprets it.
    Data {
        /// Bounded frame payload.
        data: Vec<u8>,
    },
    /// Orderly end of stream.
    Close,
}

impl StreamFrame {
    /// Validates the payload bound.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError::Invalid`] for an oversized frame.
    pub fn validate(&self) -> Result<(), AccessError> {
        if let Self::Data { data } = self
            && (data.is_empty() || data.len() > MAX_STREAM_FRAME_BYTES)
        {
            return Err(AccessError::Invalid(
                "stream frame payload is outside 1..=65536 bytes".into(),
            ));
        }
        Ok(())
    }
}

/// Validates a public service identifier.
///
/// # Errors
///
/// Returns [`AccessError::Invalid`] for empty, oversized, or control text.
pub fn validate_service_id(service_id: &str) -> Result<(), AccessError> {
    if service_id.is_empty()
        || service_id.len() > 128
        || service_id
            .chars()
            .any(|character| character.is_control() || character.is_whitespace())
    {
        return Err(AccessError::Invalid(
            "service identifiers must be 1..=128 non-whitespace characters".into(),
        ));
    }
    Ok(())
}

fn ticket_bytes(ticket: &ServiceTicket) -> Result<Vec<u8>, AccessError> {
    let unsigned = (
        ticket.ticket_id,
        ticket.server_epoch,
        &ticket.grant_id,
        &ticket.subject,
        &ticket.service_id,
        ticket.delivery,
        ticket.expires_at,
    );
    let encoded = serde_json::to_vec(&unsigned)?;
    let mut output = Vec::with_capacity(STREAM_TICKET_DOMAIN.len().saturating_add(encoded.len()));
    output.extend_from_slice(STREAM_TICKET_DOMAIN);
    output.extend_from_slice(&encoded);
    Ok(output)
}

/// Maps a service identifier to its stable resource identifier.
///
/// # Errors
///
/// Returns validation failure for an invalid service identifier.
pub fn service_resource_id(service_id: &str) -> Result<crate::ResourceId, AccessError> {
    validate_service_id(service_id)?;
    crate::ResourceId::new(format!("service:{service_id}"))
}

/// Fresh challenge for a service data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamChallenge {
    /// Random connection nonce.
    pub nonce: [u8; 24],
}

/// Proof that the ticket subject authenticated this service data channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamProof {
    /// Presented stream ticket.
    pub ticket: ServiceTicket,
    /// Signature over the challenge and ticket binding.
    pub signature: SignatureBytes,
}

/// Handshake outcome written before stream frames start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum StreamHandshakeResult {
    /// Channel accepted; frames may flow.
    Accepted,
    /// Channel rejected with a stable public category.
    Rejected {
        /// Failure category.
        code: crate::protocol::ErrorCode,
    },
}

impl StreamChallenge {
    /// Creates a fresh random challenge.
    ///
    /// # Errors
    ///
    /// Returns randomness failure.
    pub fn generate() -> Result<Self, AccessError> {
        Ok(Self {
            nonce: net_crypto::random_array::<24>()?,
        })
    }
}

impl StreamProof {
    /// Answers a challenge with the paired application key.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding failure.
    pub fn create(
        application: &KeyPair,
        challenge: &StreamChallenge,
        ticket: &ServiceTicket,
    ) -> Result<Self, AccessError> {
        Ok(Self {
            ticket: ticket.clone(),
            signature: application.sign(&proof_message(challenge, ticket))?,
        })
    }

    /// Verifies the subject signature over the exact ticket and challenge.
    ///
    /// # Errors
    ///
    /// Returns authentication failure.
    pub fn verify(&self, challenge: &StreamChallenge) -> Result<(), AccessError> {
        verify_signature(
            &self.ticket.subject,
            &proof_message(challenge, &self.ticket),
            &self.signature,
        )
    }
}

fn proof_message(challenge: &StreamChallenge, ticket: &ServiceTicket) -> Vec<u8> {
    let mut message = Vec::from(STREAM_PROOF_DOMAIN);
    message.extend_from_slice(&challenge.nonce);
    message.extend_from_slice(&ticket.ticket_id);
    message.extend_from_slice(ticket.service_id.as_bytes());
    message
}
