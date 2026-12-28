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
#[derive(Debug, Clone)]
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
