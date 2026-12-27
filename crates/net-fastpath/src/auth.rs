// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Identity authentication transcript and signature helpers for fast paths.

use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;

use net_crypto::provider::{Signature, VerifyingKey};
use net_crypto::{SignatureKeyPair, hash::sha384, sign, verify};

/// Domain separator for fast-path authentication transcripts.
pub const AUTH_DOMAIN: &[u8] = b"quantlinks.fastpath.auth.v1";
/// Length of a fast-path session identifier in bytes.
pub const SESSION_ID_BYTES: usize = 16;
/// Length of each handshake nonce in bytes.
pub const NONCE_BYTES: usize = 32;
/// Length of the TLS exporter channel binding mixed into auth transcripts.
pub const CHANNEL_BINDING_BYTES: usize = 32;
/// TLS exporter label for fast-path channel binding.
pub const CHANNEL_BINDING_LABEL: &[u8] = b"quantlinks.fastpath.channel.v1";
/// Maximum accepted handshake message bytes.
pub const MAX_AUTH_MESSAGE_BYTES: usize = 32 * 1024;

/// Fast-path protocol, authentication, or transport error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FastPathError {
    /// Wire bytes were malformed, truncated, or exceeded a bound.
    InvalidEncoding(&'static str),
    /// A peer signature or transcript failed verification.
    AuthenticationFailed,
    /// Cryptographic operation failed.
    Crypto(String),
    /// QUIC transport operation failed.
    Transport(String),
}

impl fmt::Display for FastPathError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => {
                write!(formatter, "invalid fast-path encoding: {reason}")
            }
            Self::AuthenticationFailed => write!(formatter, "fast-path authentication failed"),
            Self::Crypto(reason) => write!(formatter, "fast-path crypto error: {reason}"),
            Self::Transport(reason) => write!(formatter, "fast-path transport error: {reason}"),
        }
    }
}

impl core::error::Error for FastPathError {}

/// 128-bit fast-path session identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SessionId([u8; SESSION_ID_BYTES]);

impl SessionId {
    /// Derives a session identifier from a completed authentication transcript.
    ///
    /// # Errors
    ///
    /// Returns a crypto error if hashing fails.
    pub fn from_transcript(transcript: &[u8]) -> Result<Self, FastPathError> {
        let mut input = Vec::with_capacity(AUTH_DOMAIN.len().saturating_add(transcript.len()));
        input.extend_from_slice(AUTH_DOMAIN);
        input.extend_from_slice(transcript);
        let digest = sha384(&input).map_err(|error| FastPathError::Crypto(error.to_string()))?;
        let bytes: [u8; SESSION_ID_BYTES] = digest
            .get(..SESSION_ID_BYTES)
            .ok_or(FastPathError::InvalidEncoding("session id digest short"))?
            .try_into()
            .map_err(|_| FastPathError::InvalidEncoding("session id digest short"))?;
        Ok(Self(bytes))
    }

    /// Creates a session identifier from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; SESSION_ID_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns raw identifier bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; SESSION_ID_BYTES] {
        &self.0
    }
}

/// Inputs bound into one mutually authenticated fast-path transcript.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthTranscript {
    /// Initiator/client nonce.
    pub client_nonce: [u8; NONCE_BYTES],
    /// Responder/server nonce.
    pub server_nonce: [u8; NONCE_BYTES],
    /// Initiator ML-DSA-87 public key bytes.
    pub client_public_key: Vec<u8>,
    /// Responder ML-DSA-87 public key bytes.
    pub server_public_key: Vec<u8>,
}

impl AuthTranscript {
    /// Encodes the transcript deterministically with length prefixes.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        self.encode_fields(None)
    }

    /// Encodes the transcript bound to a live TLS exporter value.
    ///
    /// Signatures over this encoding fail verification when the peer is on a
    /// different QUIC/TLS channel.
    #[must_use]
    pub fn encode_with_channel_binding(
        &self,
        channel_binding: &[u8; CHANNEL_BINDING_BYTES],
    ) -> Vec<u8> {
        self.encode_fields(Some(channel_binding))
    }

    fn encode_fields(&self, channel_binding: Option<&[u8; CHANNEL_BINDING_BYTES]>) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(AUTH_DOMAIN);
        out.extend_from_slice(&self.client_nonce);
        out.extend_from_slice(&self.server_nonce);
        if let Some(binding) = channel_binding {
            out.extend_from_slice(binding);
        }
        for field in [&self.client_public_key, &self.server_public_key] {
            let length = u32::try_from(field.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&length.to_be_bytes());
            out.extend_from_slice(field);
        }
        out
    }
}

/// Signs an encoded authentication transcript with the local identity.
///
/// # Errors
///
/// Returns a crypto error if signing fails.
pub fn sign_transcript(
    identity: &SignatureKeyPair,
    transcript: &[u8],
) -> Result<Vec<u8>, FastPathError> {
    let signature = sign(identity.secret_key(), transcript)
        .map_err(|error| FastPathError::Crypto(error.to_string()))?;
    Ok(signature.as_bytes().to_vec())
}

/// Verifies a transcript signature against an ML-DSA-87 public key.
///
/// # Errors
///
/// Returns authentication failure for an invalid signature or malformed key.
pub fn verify_transcript(
    public_key: &[u8],
    transcript: &[u8],
    signature: &[u8],
) -> Result<(), FastPathError> {
    let key =
        VerifyingKey::from_bytes(public_key).map_err(|_| FastPathError::AuthenticationFailed)?;
    let signature =
        Signature::from_bytes(signature).map_err(|_| FastPathError::AuthenticationFailed)?;
    verify(&key, transcript, &signature).map_err(|_| FastPathError::AuthenticationFailed)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        reason = "transcript encoding tests use fixed nonce and key fixtures"
    )]

    use super::*;

    #[test]
    fn channel_binding_changes_transcript_encoding() {
        let transcript = AuthTranscript {
            client_nonce: [1; NONCE_BYTES],
            server_nonce: [2; NONCE_BYTES],
            client_public_key: vec![3; 8],
            server_public_key: vec![4; 8],
        };
        let unbound = transcript.encode();
        let bound = transcript.encode_with_channel_binding(&[9; CHANNEL_BINDING_BYTES]);
        let other = transcript.encode_with_channel_binding(&[8; CHANNEL_BINDING_BYTES]);
        assert_ne!(unbound, bound);
        assert_ne!(bound, other);
        assert!(bound.len() > unbound.len());
    }
}
