// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Authenticated mesh link handshake, chunked framing, and encrypted sessions.
//!
//! The handshake binds both endpoint identities (derived from ML-DSA-87 public
//! keys), an ephemeral ML-KEM-1024 exchange, and per-side random nonces into one
//! transcript. Both peers sign the transcript with their identity key, then
//! derive directional AES-256-GCM keys. Handshake messages are chunked so they
//! fit inside constrained mesh packets, reassembled with hard bounds, and all
//! encrypted frames ratchet forward after every successful seal/open.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::shadow_unrelated,
    reason = "link handshake codecs use explicit bounded field offsets and fixed cryptographic transcript layouts"
)]

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

use net_crypto::encoding::HEADER_LEN;
use net_crypto::hash::{hkdf_sha384, sha384};
use net_crypto::provider::{
    AeadKey, AwsLcProvider, KemCiphertext, KemKeyPair, KemPublicKey, Nonce, Provider, Signature,
    SignatureKeyPair, VerifyingKey,
};
use net_crypto::suite::{AES_256_GCM_NONCE_LEN, AES_256_GCM_TAG_LEN};
use net_crypto::{Suite, open_record, random_array, seal_record_into, sign, verify};

use crate::address::{ENDPOINT_ID_BYTES, EndpointId};

/// Current link handshake/frame wire version.
pub const LINK_PROTOCOL_VERSION: u8 = 1;
/// Maximum reassembled handshake message bytes.
pub const MAX_LINK_HANDSHAKE_BYTES: usize = 16_384;
/// Maximum bytes carried by one handshake chunk.
pub const LINK_HANDSHAKE_CHUNK_BYTES: usize = 1_024;
/// Maximum number of chunks in one handshake message.
pub const MAX_LINK_HANDSHAKE_CHUNKS: usize = 32;
/// Maximum plaintext bytes in one encrypted link frame.
pub const MAX_LINK_DATA_BYTES: usize = 32 * 1_024;
/// Maximum frames sent or received under one directional key chain.
pub const MAX_LINK_FRAMES: u64 = 1_u64 << 32;
/// Largest forward gap [`LinkSession::open_datagram`] bridges.
pub const MAX_LINK_SKIP: u64 = 512;
const MAX_SKIPPED_KEYS: usize = 64;
/// Random nonce length per handshake side.
pub const LINK_NONCE_BYTES: usize = 32;

const LINK_HELLO_DOMAIN: &[u8] = b"quantlinks.mesh.link.hello.v1";
const LINK_ACCEPT_DOMAIN: &[u8] = b"quantlinks.mesh.link.accept.v1";
const LINK_KEY_DOMAIN: &[u8] = b"quantlinks.mesh.link.keys.v1";
const LINK_RATCHET_DOMAIN: &[u8] = b"quantlinks.mesh.link.ratchet.v1";
const LINK_AAD_DOMAIN: &[u8] = b"quantlinks.mesh.link.frame.v1";

const FRAME_TYPE_CHUNK: u8 = 1;
const FRAME_TYPE_DATA: u8 = 2;
const FRAME_AAD_BYTES: usize = LINK_AAD_DOMAIN.len() + 1 + 1 + 8 + ENDPOINT_ID_BYTES * 2;
const RATCHET_INFO_BYTES: usize = LINK_RATCHET_DOMAIN.len() + 8;

/// Link handshake or session error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    /// Wire bytes were truncated, malformed, or had trailing data.
    InvalidEncoding(&'static str),
    /// A message, frame, or chunk count exceeded a hard bound.
    LimitExceeded(&'static str),
    /// Cryptographic backend failure.
    Crypto,
    /// Signature or AEAD authentication failed.
    AuthenticationFailed,
    /// Handshake response was not from the expected endpoint.
    UnexpectedEndpoint,
    /// Frame sequence was replayed, skipped, or exhausted.
    Sequence,
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => write!(formatter, "invalid link encoding: {reason}"),
            Self::LimitExceeded(field) => write!(formatter, "link {field} exceeds limit"),
            Self::Crypto => write!(formatter, "link cryptographic operation failed"),
            Self::AuthenticationFailed => write!(formatter, "link authentication failed"),
            Self::UnexpectedEndpoint => write!(formatter, "link endpoint does not match identity"),
            Self::Sequence => write!(formatter, "link frame sequence rejected"),
        }
    }
}

impl core::error::Error for LinkError {}

/// Which handshake message is carried by a chunk sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkHandshakeKind {
    /// Initiator hello.
    Hello,
    /// Responder accept.
    Accept,
}

impl LinkHandshakeKind {
    const fn to_u8(self) -> u8 {
        match self {
            Self::Hello => 1,
            Self::Accept => 2,
        }
    }

    const fn from_u8(tag: u8) -> Result<Self, LinkError> {
        match tag {
            1 => Ok(Self::Hello),
            2 => Ok(Self::Accept),
            _ => Err(LinkError::InvalidEncoding("unknown handshake kind")),
        }
    }
}

/// Initiator handshake message carrying identity proof and ephemeral KEM key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkHello {
    /// Initiator endpoint derived from the identity key.
    pub endpoint: EndpointId,
    /// ML-DSA-87 identity public key.
    pub identity_key: Vec<u8>,
    /// Ephemeral ML-KEM-1024 public key.
    pub kem_public_key: Vec<u8>,
    /// Random initiator nonce.
    pub nonce: [u8; LINK_NONCE_BYTES],
    /// Signature over the unsigned hello fields.
    pub signature: Vec<u8>,
}

impl LinkHello {
    fn unsigned_bytes(
        endpoint: EndpointId,
        identity_key: &[u8],
        kem_public_key: &[u8],
        nonce: &[u8; LINK_NONCE_BYTES],
    ) -> Result<Vec<u8>, LinkError> {
        let mut out = Vec::new();
        out.push(LINK_PROTOCOL_VERSION);
        out.extend_from_slice(endpoint.as_bytes());
        write_bytes(&mut out, identity_key)?;
        write_bytes(&mut out, kem_public_key)?;
        out.extend_from_slice(nonce);
        Ok(out)
    }

    fn signed_bytes(&self) -> Result<Vec<u8>, LinkError> {
        let mut out = Vec::from(LINK_HELLO_DOMAIN);
        out.extend_from_slice(&Self::unsigned_bytes(
            self.endpoint,
            &self.identity_key,
            &self.kem_public_key,
            &self.nonce,
        )?);
        Ok(out)
    }

    /// Encodes the hello message canonically.
    pub fn encode(&self) -> Result<Vec<u8>, LinkError> {
        let mut out = Self::unsigned_bytes(
            self.endpoint,
            &self.identity_key,
            &self.kem_public_key,
            &self.nonce,
        )?;
        write_bytes(&mut out, &self.signature)?;
        if out.len() > MAX_LINK_HANDSHAKE_BYTES {
            return Err(LinkError::LimitExceeded("handshake message"));
        }
        Ok(out)
    }

    /// Decodes a hello message strictly.
    pub fn decode(bytes: &[u8]) -> Result<Self, LinkError> {
        if bytes.len() > MAX_LINK_HANDSHAKE_BYTES {
            return Err(LinkError::LimitExceeded("handshake message"));
        }
        let mut cursor = Cursor::new(bytes);
        if cursor.read_u8()? != LINK_PROTOCOL_VERSION {
            return Err(LinkError::InvalidEncoding("unsupported link version"));
        }
        let endpoint = EndpointId::from_bytes(cursor.read_array::<ENDPOINT_ID_BYTES>()?);
        let identity_key = cursor.read_bytes()?;
        let kem_public_key = cursor.read_bytes()?;
        let nonce = cursor.read_array::<LINK_NONCE_BYTES>()?;
        let signature = cursor.read_bytes()?;
        if !cursor.is_empty() {
            return Err(LinkError::InvalidEncoding("trailing hello bytes"));
        }
        Ok(Self {
            endpoint,
            identity_key,
            kem_public_key,
            nonce,
            signature,
        })
    }

    /// Returns the transcript hash covering the encoded hello.
    pub fn transcript_hash(&self) -> Result<[u8; 48], LinkError> {
        sha384(&self.encode()?).map_err(|_| LinkError::Crypto)
    }

    /// Creates and signs a hello using local identity material.
    pub fn create(identity: &SignatureKeyPair) -> Result<(Self, KemKeyPair), LinkError> {
        let provider = AwsLcProvider::new();
        let ephemeral = provider
            .kem_generate(&Suite::V1)
            .map_err(|_| LinkError::Crypto)?;
        let identity_key = identity.public_key().as_bytes().to_vec();
        let endpoint = EndpointId::from_public_key(&identity_key)
            .map_err(|_| LinkError::InvalidEncoding("identity endpoint"))?;
        let nonce = random_array::<LINK_NONCE_BYTES>().map_err(|_| LinkError::Crypto)?;
        let unsigned = Self::unsigned_bytes(
            endpoint,
            &identity_key,
            ephemeral.public_key().as_bytes(),
            &nonce,
        )?;
        let mut signed = Vec::from(LINK_HELLO_DOMAIN);
        signed.extend_from_slice(&unsigned);
        let signature = sign(identity.secret_key(), &signed).map_err(|_| LinkError::Crypto)?;
        let hello = Self {
            endpoint,
            identity_key,
            kem_public_key: ephemeral.public_key().as_bytes().to_vec(),
            nonce,
            signature: signature.as_bytes().to_vec(),
        };
        Ok((hello, ephemeral))
    }

    /// Verifies the endpoint binding and identity signature.
    pub fn verify(&self) -> Result<VerifyingKey, LinkError> {
        let derived = EndpointId::from_public_key(&self.identity_key)
            .map_err(|_| LinkError::InvalidEncoding("identity endpoint"))?;
        if derived != self.endpoint {
            return Err(LinkError::UnexpectedEndpoint);
        }
        let verifying = VerifyingKey::from_bytes(&self.identity_key)
            .map_err(|_| LinkError::InvalidEncoding("identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| LinkError::InvalidEncoding("hello signature"))?;
        verify(&verifying, &self.signed_bytes()?, &signature)
            .map_err(|_| LinkError::AuthenticationFailed)?;
        Ok(verifying)
    }
}

/// Responder handshake message carrying KEM ciphertext and identity proof.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkAccept {
    /// Initiator endpoint this response targets.
    pub initiator: EndpointId,
    /// Responder endpoint derived from the identity key.
    pub responder: EndpointId,
    /// Transcript hash of the initiator hello.
    pub hello_hash: [u8; 48],
    /// ML-DSA-87 responder identity public key.
    pub identity_key: Vec<u8>,
    /// ML-KEM-1024 ciphertext to the initiator ephemeral key.
    pub kem_ciphertext: Vec<u8>,
    /// Random responder nonce.
    pub nonce: [u8; LINK_NONCE_BYTES],
    /// Signature over the unsigned accept fields.
    pub signature: Vec<u8>,
}

impl LinkAccept {
    fn unsigned_bytes(
        initiator: EndpointId,
        responder: EndpointId,
        hello_hash: &[u8; 48],
        identity_key: &[u8],
        kem_ciphertext: &[u8],
        nonce: &[u8; LINK_NONCE_BYTES],
    ) -> Result<Vec<u8>, LinkError> {
        let mut out = Vec::new();
        out.push(LINK_PROTOCOL_VERSION);
        out.extend_from_slice(initiator.as_bytes());
        out.extend_from_slice(responder.as_bytes());
        out.extend_from_slice(hello_hash);
        write_bytes(&mut out, identity_key)?;
        write_bytes(&mut out, kem_ciphertext)?;
        out.extend_from_slice(nonce);
        Ok(out)
    }

    fn signed_bytes(&self) -> Result<Vec<u8>, LinkError> {
        let mut out = Vec::from(LINK_ACCEPT_DOMAIN);
        out.extend_from_slice(&Self::unsigned_bytes(
            self.initiator,
            self.responder,
            &self.hello_hash,
            &self.identity_key,
            &self.kem_ciphertext,
            &self.nonce,
        )?);
        Ok(out)
    }

    /// Encodes the accept message canonically.
    pub fn encode(&self) -> Result<Vec<u8>, LinkError> {
        let mut out = Self::unsigned_bytes(
            self.initiator,
            self.responder,
            &self.hello_hash,
            &self.identity_key,
            &self.kem_ciphertext,
            &self.nonce,
        )?;
        write_bytes(&mut out, &self.signature)?;
        if out.len() > MAX_LINK_HANDSHAKE_BYTES {
            return Err(LinkError::LimitExceeded("handshake message"));
        }
        Ok(out)
    }

    /// Decodes an accept message strictly.
    pub fn decode(bytes: &[u8]) -> Result<Self, LinkError> {
        if bytes.len() > MAX_LINK_HANDSHAKE_BYTES {
            return Err(LinkError::LimitExceeded("handshake message"));
        }
        let mut cursor = Cursor::new(bytes);
        if cursor.read_u8()? != LINK_PROTOCOL_VERSION {
            return Err(LinkError::InvalidEncoding("unsupported link version"));
        }
        let initiator = EndpointId::from_bytes(cursor.read_array::<ENDPOINT_ID_BYTES>()?);
        let responder = EndpointId::from_bytes(cursor.read_array::<ENDPOINT_ID_BYTES>()?);
        let hello_hash = cursor.read_array::<48>()?;
        let identity_key = cursor.read_bytes()?;
        let kem_ciphertext = cursor.read_bytes()?;
        let nonce = cursor.read_array::<LINK_NONCE_BYTES>()?;
        let signature = cursor.read_bytes()?;
        if !cursor.is_empty() {
            return Err(LinkError::InvalidEncoding("trailing accept bytes"));
        }
        Ok(Self {
            initiator,
            responder,
            hello_hash,
            identity_key,
            kem_ciphertext,
            nonce,
            signature,
        })
    }

    /// Verifies the responder endpoint binding and identity signature.
    pub fn verify(&self, expected_initiator: EndpointId) -> Result<VerifyingKey, LinkError> {
        if self.initiator != expected_initiator {
            return Err(LinkError::UnexpectedEndpoint);
        }
        let derived = EndpointId::from_public_key(&self.identity_key)
            .map_err(|_| LinkError::InvalidEncoding("identity endpoint"))?;
        if derived != self.responder {
            return Err(LinkError::UnexpectedEndpoint);
        }
        let verifying = VerifyingKey::from_bytes(&self.identity_key)
            .map_err(|_| LinkError::InvalidEncoding("identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| LinkError::InvalidEncoding("accept signature"))?;
        verify(&verifying, &self.signed_bytes()?, &signature)
            .map_err(|_| LinkError::AuthenticationFailed)?;
        Ok(verifying)
    }
}

/// Initiator-side pending handshake holding the ephemeral KEM secret.
pub struct PendingInitiator {
    hello: LinkHello,
    hello_hash: [u8; 48],
    ephemeral: KemKeyPair,
    expected_responder: EndpointId,
}

impl fmt::Debug for PendingInitiator {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PendingInitiator")
            .field("hello_hash", &self.hello_hash)
            .field("expected_responder", &self.expected_responder)
            .finish_non_exhaustive()
    }
}

impl PendingInitiator {
    /// Starts a handshake to a specific responder endpoint.
    pub fn start(
        identity: &SignatureKeyPair,
        expected_responder: EndpointId,
    ) -> Result<(Self, LinkHello), LinkError> {
        let (hello, ephemeral) = LinkHello::create(identity)?;
        let hello_hash = hello.transcript_hash()?;
        let encoded_hello = hello.clone();
        Ok((
            Self {
                hello,
                hello_hash,
                ephemeral,
                expected_responder,
            },
            encoded_hello,
        ))
    }

    /// Checks whether `accept` authentically answers this handshake.
    pub fn answers(&self, accept: &LinkAccept) -> Result<(), LinkError> {
        if accept.responder != self.expected_responder {
            return Err(LinkError::UnexpectedEndpoint);
        }
        if accept.hello_hash != self.hello_hash {
            return Err(LinkError::AuthenticationFailed);
        }
        accept.verify(self.hello.endpoint).map(drop)
    }

    /// Completes the handshake from a responder accept message.
    pub fn finish(self, accept: &LinkAccept) -> Result<LinkSession, LinkError> {
        if accept.responder != self.expected_responder {
            return Err(LinkError::UnexpectedEndpoint);
        }
        if accept.hello_hash != self.hello_hash {
            return Err(LinkError::AuthenticationFailed);
        }
        let _responder_key = accept.verify(self.hello.endpoint)?;
        let provider = AwsLcProvider::new();
        let ciphertext = KemCiphertext::from_bytes(&accept.kem_ciphertext)
            .map_err(|_| LinkError::InvalidEncoding("kem ciphertext"))?;
        let shared = provider
            .kem_decapsulate(&Suite::V1, self.ephemeral.secret_key(), &ciphertext)
            .map_err(|_| LinkError::Crypto)?;
        derive_session(&self.hello, accept, shared.as_bytes(), true)
    }
}

/// Responder-side handshake completion.
#[derive(Debug)]
pub struct ResponderAccepted {
    /// Session ready to send/receive encrypted frames.
    pub session: LinkSession,
    /// Accept message to encode/chunk back to the initiator.
    pub accept: LinkAccept,
}

/// Validates an initiator hello and produces an accept message plus session.
pub fn accept_hello(
    identity: &SignatureKeyPair,
    expected_initiator: EndpointId,
    hello: &LinkHello,
) -> Result<ResponderAccepted, LinkError> {
    if hello.endpoint != expected_initiator {
        return Err(LinkError::UnexpectedEndpoint);
    }
    let sender_key = hello.verify()?;
    if sender_key.as_bytes() != hello.identity_key.as_slice() {
        return Err(LinkError::InvalidEncoding("identity key"));
    }
    let kem_public = KemPublicKey::from_bytes(&hello.kem_public_key)
        .map_err(|_| LinkError::InvalidEncoding("kem public key"))?;
    let provider = AwsLcProvider::new();
    let (ciphertext, shared) = provider
        .kem_encapsulate(&Suite::V1, &kem_public)
        .map_err(|_| LinkError::Crypto)?;
    let responder_key = identity.public_key().as_bytes().to_vec();
    let responder = EndpointId::from_public_key(&responder_key)
        .map_err(|_| LinkError::InvalidEncoding("identity endpoint"))?;
    let hello_hash = hello.transcript_hash()?;
    let nonce = random_array::<LINK_NONCE_BYTES>().map_err(|_| LinkError::Crypto)?;
    let unsigned = LinkAccept::unsigned_bytes(
        hello.endpoint,
        responder,
        &hello_hash,
        &responder_key,
        ciphertext.as_bytes(),
        &nonce,
    )?;
    let mut signed = Vec::from(LINK_ACCEPT_DOMAIN);
    signed.extend_from_slice(&unsigned);
    let signature = sign(identity.secret_key(), &signed).map_err(|_| LinkError::Crypto)?;
    let accept = LinkAccept {
        initiator: hello.endpoint,
        responder,
        hello_hash,
        identity_key: responder_key,
        kem_ciphertext: ciphertext.as_bytes().to_vec(),
        nonce,
        signature: signature.as_bytes().to_vec(),
    };
    let session = derive_session(hello, &accept, shared.as_bytes(), false)?;
    Ok(ResponderAccepted { session, accept })
}

fn derive_session(
    hello: &LinkHello,
    accept: &LinkAccept,
    shared_secret: &[u8],
    initiator: bool,
) -> Result<LinkSession, LinkError> {
    let mut transcript = Vec::new();
    transcript.extend_from_slice(&accept.hello_hash);
    transcript.extend_from_slice(&LinkAccept::unsigned_bytes(
        accept.initiator,
        accept.responder,
        &accept.hello_hash,
        &accept.identity_key,
        &accept.kem_ciphertext,
        &accept.nonce,
    )?);
    let transcript_hash = sha384(&transcript).map_err(|_| LinkError::Crypto)?;
    let material = hkdf_sha384(&transcript_hash, shared_secret, LINK_KEY_DOMAIN, 64)
        .map_err(|_| LinkError::Crypto)?;
    let initiator_to_responder = material
        .get(..32)
        .ok_or(LinkError::Crypto)
        .and_then(|bytes| AeadKey::from_bytes(bytes).map_err(|_| LinkError::Crypto))?;
    let responder_to_initiator = material
        .get(32..64)
        .ok_or(LinkError::Crypto)
        .and_then(|bytes| AeadKey::from_bytes(bytes).map_err(|_| LinkError::Crypto))?;
    let (send_key, recv_key) = if initiator {
        (initiator_to_responder, responder_to_initiator)
    } else {
        (responder_to_initiator, initiator_to_responder)
    };
    Ok(LinkSession {
        local: if initiator {
            hello.endpoint
        } else {
            accept.responder
        },
        remote: if initiator {
            accept.responder
        } else {
            hello.endpoint
        },
        send_key,
        recv_key,
        send_sequence: 0,
        recv_sequence: 0,
        skipped: Vec::new(),
    })
}

/// Established encrypted link session with ratcheting directional keys.
pub struct LinkSession {
    local: EndpointId,
    remote: EndpointId,
    send_key: AeadKey,
    recv_key: AeadKey,
    send_sequence: u64,
    recv_sequence: u64,
    skipped: Vec<(u64, AeadKey)>,
}

impl fmt::Debug for LinkSession {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("LinkSession")
            .field("local", &self.local)
            .field("remote", &self.remote)
            .field("send_sequence", &self.send_sequence)
            .field("recv_sequence", &self.recv_sequence)
            .finish_non_exhaustive()
    }
}

impl LinkSession {
    /// Returns local endpoint.
    #[must_use]
    pub const fn local(&self) -> EndpointId {
        self.local
    }

    /// Returns remote endpoint.
    #[must_use]
    pub const fn remote(&self) -> EndpointId {
        self.remote
    }

    /// Returns number of frames sent.
    #[must_use]
    pub const fn send_sequence(&self) -> u64 {
        self.send_sequence
    }

    /// Returns number of frames opened from the remote side.
    #[must_use]
    pub const fn recv_sequence(&self) -> u64 {
        self.recv_sequence
    }

    /// Encrypts one plaintext frame and ratchets the send key.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<u8>, LinkError> {
        if plaintext.len() > MAX_LINK_DATA_BYTES {
            return Err(LinkError::LimitExceeded("data payload"));
        }
        if self.send_sequence >= MAX_LINK_FRAMES {
            return Err(LinkError::LimitExceeded("frame sequence"));
        }
        let sequence = self
            .send_sequence
            .checked_add(1)
            .ok_or(LinkError::Sequence)?;
        let nonce_bytes = random_array::<12>().map_err(|_| LinkError::Crypto)?;
        let nonce = Nonce::from_bytes(&nonce_bytes).map_err(|_| LinkError::Crypto)?;
        let aad = frame_aad(sequence, self.local, self.remote);
        let sealed_len = HEADER_LEN
            .checked_add(AES_256_GCM_NONCE_LEN)
            .and_then(|value| value.checked_add(plaintext.len()))
            .and_then(|value| value.checked_add(AES_256_GCM_TAG_LEN))
            .ok_or(LinkError::LimitExceeded("sealed frame"))?;
        let sealed_len_u32 =
            u32::try_from(sealed_len).map_err(|_| LinkError::LimitExceeded("sealed frame"))?;
        let mut out = Vec::with_capacity(14_usize.saturating_add(sealed_len));
        out.push(LINK_PROTOCOL_VERSION);
        out.push(FRAME_TYPE_DATA);
        out.extend_from_slice(&sequence.to_be_bytes());
        out.extend_from_slice(&sealed_len_u32.to_be_bytes());
        seal_record_into(
            &AwsLcProvider::new(),
            &Suite::V1,
            &self.send_key,
            &nonce,
            &aad,
            plaintext,
            &mut out,
        )
        .map_err(|_| LinkError::Crypto)?;
        let next_key = ratchet_key(&self.send_key, sequence)?;
        self.send_key = next_key;
        self.send_sequence = sequence;
        Ok(out)
    }

    /// Decrypts one wire frame in strict sequence order and ratchets the receive key.
    pub fn open(&mut self, frame: &[u8]) -> Result<Vec<u8>, LinkError> {
        if frame.len() > MAX_LINK_DATA_BYTES.saturating_add(64) {
            return Err(LinkError::LimitExceeded("data frame"));
        }
        let mut cursor = Cursor::new(frame);
        if cursor.read_u8()? != LINK_PROTOCOL_VERSION {
            return Err(LinkError::InvalidEncoding("unsupported link version"));
        }
        if cursor.read_u8()? != FRAME_TYPE_DATA {
            return Err(LinkError::InvalidEncoding("expected data frame"));
        }
        let sequence = u64::from_be_bytes(cursor.read_array::<8>()?);
        let expected = self
            .recv_sequence
            .checked_add(1)
            .ok_or(LinkError::Sequence)?;
        if sequence != expected || sequence > MAX_LINK_FRAMES {
            return Err(LinkError::Sequence);
        }
        let sealed_len = u32::from_be_bytes(cursor.read_array::<4>()?);
        let sealed = cursor.read_exact(sealed_len as usize)?;
        if !cursor.is_empty() {
            return Err(LinkError::InvalidEncoding("trailing frame bytes"));
        }
        let aad = frame_aad(sequence, self.remote, self.local);
        let mut plaintext = open_record(
            &AwsLcProvider::new(),
            &Suite::V1,
            &self.recv_key,
            &aad,
            sealed,
        )
        .map_err(|_| LinkError::AuthenticationFailed)?;
        let next_key = ratchet_key(&self.recv_key, sequence)?;
        self.recv_key = next_key;
        self.recv_sequence = sequence;
        Ok(core::mem::take(&mut *plaintext))
    }

    /// Decrypts a frame from a lossy datagram path. Bounded forward gaps are
    /// bridged and a few skipped keys are kept briefly for reordered frames.
    /// Every key opens at most one frame, and state changes only after the
    /// frame authenticates.
    pub fn open_datagram(&mut self, frame: &[u8]) -> Result<Vec<u8>, LinkError> {
        if frame.len() > MAX_LINK_DATA_BYTES.saturating_add(64) {
            return Err(LinkError::LimitExceeded("data frame"));
        }
        let mut cursor = Cursor::new(frame);
        if cursor.read_u8()? != LINK_PROTOCOL_VERSION || cursor.read_u8()? != FRAME_TYPE_DATA {
            return Err(LinkError::InvalidEncoding("expected data frame"));
        }
        let sequence = u64::from_be_bytes(cursor.read_array::<8>()?);
        let sealed_len = u32::from_be_bytes(cursor.read_array::<4>()?);
        let sealed = cursor.read_exact(sealed_len as usize)?;
        if !cursor.is_empty() {
            return Err(LinkError::InvalidEncoding("trailing frame bytes"));
        }
        if sequence == 0 || sequence > MAX_LINK_FRAMES {
            return Err(LinkError::Sequence);
        }
        let aad = frame_aad(sequence, self.remote, self.local);
        let open = |key: &AeadKey| {
            open_record(&AwsLcProvider::new(), &Suite::V1, key, &aad, sealed)
                .map(|mut plaintext| core::mem::take(&mut *plaintext))
                .map_err(|_| LinkError::AuthenticationFailed)
        };
        if sequence <= self.recv_sequence {
            let position = self
                .skipped
                .iter()
                .position(|(known, _)| *known == sequence)
                .ok_or(LinkError::Sequence)?;
            let plaintext = open(&self.skipped[position].1)?;
            self.skipped.remove(position);
            return Ok(plaintext);
        }
        if sequence - self.recv_sequence > MAX_LINK_SKIP {
            return Err(LinkError::Sequence);
        }
        let mut key =
            AeadKey::from_bytes(self.recv_key.as_bytes()).map_err(|_| LinkError::Crypto)?;
        let mut passed = Vec::new();
        for gap in (self.recv_sequence + 1)..sequence {
            let next = ratchet_key(&key, gap)?;
            if sequence - gap <= MAX_SKIPPED_KEYS as u64 {
                passed.push((gap, key));
            }
            key = next;
        }
        let plaintext = open(&key)?;
        self.recv_key = ratchet_key(&key, sequence)?;
        self.recv_sequence = sequence;
        self.skipped.append(&mut passed);
        let excess = self.skipped.len().saturating_sub(MAX_SKIPPED_KEYS);
        self.skipped.drain(..excess);
        self.skipped
            .retain(|(known, _)| sequence - known <= MAX_LINK_SKIP);
        Ok(plaintext)
    }
}

fn ratchet_key(key: &AeadKey, sequence: u64) -> Result<AeadKey, LinkError> {
    let info = ratchet_info(sequence);
    let derived = hkdf_sha384(&sequence.to_be_bytes(), key.as_bytes(), &info, 32)
        .map_err(|_| LinkError::Crypto)?;
    AeadKey::from_bytes(derived.as_slice()).map_err(|_| LinkError::Crypto)
}

fn ratchet_info(sequence: u64) -> [u8; RATCHET_INFO_BYTES] {
    let mut out = [0_u8; RATCHET_INFO_BYTES];
    out[..LINK_RATCHET_DOMAIN.len()].copy_from_slice(LINK_RATCHET_DOMAIN);
    out[LINK_RATCHET_DOMAIN.len()..].copy_from_slice(&sequence.to_be_bytes());
    out
}

fn frame_aad(sequence: u64, source: EndpointId, destination: EndpointId) -> [u8; FRAME_AAD_BYTES] {
    let mut out = [0_u8; FRAME_AAD_BYTES];
    let mut offset = 0_usize;
    out[offset..offset + LINK_AAD_DOMAIN.len()].copy_from_slice(LINK_AAD_DOMAIN);
    offset += LINK_AAD_DOMAIN.len();
    out[offset] = LINK_PROTOCOL_VERSION;
    offset += 1;
    out[offset] = FRAME_TYPE_DATA;
    offset += 1;
    out[offset..offset + 8].copy_from_slice(&sequence.to_be_bytes());
    offset += 8;
    out[offset..offset + ENDPOINT_ID_BYTES].copy_from_slice(source.as_bytes());
    offset += ENDPOINT_ID_BYTES;
    out[offset..offset + ENDPOINT_ID_BYTES].copy_from_slice(destination.as_bytes());
    out
}

/// Splits a handshake message into bounded mesh-payload-sized chunks.
pub fn chunk_handshake(kind: LinkHandshakeKind, message: &[u8]) -> Result<Vec<Vec<u8>>, LinkError> {
    if message.is_empty() {
        return Err(LinkError::InvalidEncoding("empty handshake message"));
    }
    if message.len() > MAX_LINK_HANDSHAKE_BYTES {
        return Err(LinkError::LimitExceeded("handshake message"));
    }
    let total = message.len().div_ceil(LINK_HANDSHAKE_CHUNK_BYTES);
    if total > MAX_LINK_HANDSHAKE_CHUNKS {
        return Err(LinkError::LimitExceeded("handshake chunks"));
    }
    let total_u16 =
        u16::try_from(total).map_err(|_| LinkError::LimitExceeded("handshake chunks"))?;
    let mut chunks = Vec::with_capacity(total);
    for (index, part) in message.chunks(LINK_HANDSHAKE_CHUNK_BYTES).enumerate() {
        let index_u16 =
            u16::try_from(index).map_err(|_| LinkError::LimitExceeded("chunk index"))?;
        let len_u16 = u16::try_from(part.len()).map_err(|_| LinkError::LimitExceeded("chunk"))?;
        let mut chunk = Vec::with_capacity(9_usize.saturating_add(part.len()));
        chunk.push(LINK_PROTOCOL_VERSION);
        chunk.push(FRAME_TYPE_CHUNK);
        chunk.push(kind.to_u8());
        chunk.extend_from_slice(&index_u16.to_be_bytes());
        chunk.extend_from_slice(&total_u16.to_be_bytes());
        chunk.extend_from_slice(&len_u16.to_be_bytes());
        chunk.extend_from_slice(part);
        chunks.push(chunk);
    }
    Ok(chunks)
}

/// Reassembles one handshake message from out-of-order unique chunks.
#[derive(Debug, Default)]
pub struct LinkChunkAssembler {
    kind: Option<LinkHandshakeKind>,
    total: Option<usize>,
    parts: Vec<Option<Vec<u8>>>,
    received: usize,
}

impl LinkChunkAssembler {
    /// Creates an empty bounded assembler.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the expected handshake kind once a first chunk was accepted.
    #[must_use]
    pub const fn kind(&self) -> Option<LinkHandshakeKind> {
        self.kind
    }

    /// Adds one chunk from a lossy path. Repeats are ignored, and a chunk
    /// that conflicts with held state starts a new message.
    pub fn push_datagram(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, LinkError> {
        let mut probe = Self::new();
        probe.push(chunk)?;
        if let Some(total) = self.total {
            let index = usize::from(u16::from_be_bytes([chunk[3], chunk[4]]));
            if self.kind != probe.kind || probe.total != Some(total) {
                *self = Self::new();
            } else if let Some(held) = self.parts.get(index).and_then(Option::as_ref) {
                if held.as_slice() == &chunk[9..] {
                    return Ok(None);
                }
                *self = Self::new();
            }
        }
        self.push(chunk)
    }

    /// Adds one chunk; returns the complete message once all chunks arrive.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Option<Vec<u8>>, LinkError> {
        let mut cursor = Cursor::new(chunk);
        if cursor.read_u8()? != LINK_PROTOCOL_VERSION {
            return Err(LinkError::InvalidEncoding("unsupported link version"));
        }
        if cursor.read_u8()? != FRAME_TYPE_CHUNK {
            return Err(LinkError::InvalidEncoding("expected handshake chunk"));
        }
        let kind = LinkHandshakeKind::from_u8(cursor.read_u8()?)?;
        let index = usize::from(u16::from_be_bytes(cursor.read_array::<2>()?));
        let total = usize::from(u16::from_be_bytes(cursor.read_array::<2>()?));
        let data_len = usize::from(u16::from_be_bytes(cursor.read_array::<2>()?));
        let data = cursor.read_exact(data_len)?.to_vec();
        if !cursor.is_empty() {
            return Err(LinkError::InvalidEncoding("trailing chunk bytes"));
        }
        if total == 0 || total > MAX_LINK_HANDSHAKE_CHUNKS || index >= total {
            return Err(LinkError::InvalidEncoding("invalid chunk bounds"));
        }
        if data.is_empty() || data.len() > LINK_HANDSHAKE_CHUNK_BYTES {
            return Err(LinkError::InvalidEncoding("invalid chunk length"));
        }
        if index + 1 < total && data.len() != LINK_HANDSHAKE_CHUNK_BYTES {
            return Err(LinkError::InvalidEncoding("non-final chunk is short"));
        }
        match (self.kind, self.total) {
            (None, None) => {
                self.kind = Some(kind);
                self.total = Some(total);
                self.parts = vec![None; total];
            }
            (Some(existing), Some(expected_total)) => {
                if existing != kind || expected_total != total {
                    return Err(LinkError::InvalidEncoding("inconsistent chunk stream"));
                }
            }
            _ => return Err(LinkError::InvalidEncoding("inconsistent chunk state")),
        }
        let Some(slot) = self.parts.get_mut(index) else {
            return Err(LinkError::InvalidEncoding("chunk index out of range"));
        };
        if slot.is_some() {
            return Err(LinkError::InvalidEncoding("duplicate chunk"));
        }
        *slot = Some(data);
        self.received = self.received.saturating_add(1);
        if self.received != self.total.unwrap_or(0) {
            return Ok(None);
        }
        let mut message = Vec::new();
        for part in &self.parts {
            let Some(part_data) = part else {
                return Err(LinkError::InvalidEncoding("incomplete chunk set"));
            };
            message.extend_from_slice(part_data);
        }
        if message.len() > MAX_LINK_HANDSHAKE_BYTES {
            return Err(LinkError::LimitExceeded("handshake message"));
        }
        Ok(Some(message))
    }
}

fn write_bytes(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), LinkError> {
    let length = u16::try_from(bytes.len()).map_err(|_| LinkError::LimitExceeded("field"))?;
    out.extend_from_slice(&length.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    const fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }

    fn read_u8(&mut self) -> Result<u8, LinkError> {
        let value = *self
            .bytes
            .get(self.offset)
            .ok_or(LinkError::InvalidEncoding("truncated field"))?;
        self.offset = self.offset.saturating_add(1);
        Ok(value)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], LinkError> {
        let bytes = self.read_exact(N)?;
        bytes
            .try_into()
            .map_err(|_| LinkError::InvalidEncoding("truncated array"))
    }

    fn read_bytes(&mut self) -> Result<Vec<u8>, LinkError> {
        let length = usize::from(u16::from_be_bytes(self.read_array::<2>()?));
        Ok(self.read_exact(length)?.to_vec())
    }

    fn read_exact(&mut self, length: usize) -> Result<&'a [u8], LinkError> {
        let end = self
            .offset
            .checked_add(length)
            .ok_or(LinkError::InvalidEncoding("length overflow"))?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(LinkError::InvalidEncoding("truncated field"))?;
        self.offset = end;
        Ok(slice)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "link tests use fixed seeds, endpoints, and bounded frames"
    )]

    use net_crypto::identity_from_seed;

    use super::*;

    fn endpoint(identity: &SignatureKeyPair) -> EndpointId {
        EndpointId::from_public_key(identity.public_key().as_bytes()).unwrap()
    }

    #[test]
    fn handshake_chunks_reassemble_and_establish_ratcheted_session() {
        let initiator = identity_from_seed(&[1_u8; 32]).unwrap();
        let responder = identity_from_seed(&[2_u8; 32]).unwrap();
        let initiator_ep = endpoint(&initiator);
        let responder_ep = endpoint(&responder);
        let (pending, hello) = PendingInitiator::start(&initiator, responder_ep).unwrap();

        let hello_bytes = hello.encode().unwrap();
        let mut chunks = chunk_handshake(LinkHandshakeKind::Hello, &hello_bytes).unwrap();
        assert!(chunks.len() > 1);
        chunks.reverse();
        let mut assembler = LinkChunkAssembler::new();
        let mut reassembled = None;
        for chunk in &chunks {
            reassembled = assembler.push(chunk).unwrap();
        }
        assert_eq!(reassembled.unwrap(), hello_bytes);
        let decoded_hello = LinkHello::decode(&hello_bytes).unwrap();
        assert_eq!(decoded_hello, hello);

        let accepted = accept_hello(&responder, initiator_ep, &decoded_hello).unwrap();
        let accept_bytes = accepted.accept.encode().unwrap();
        let accept = LinkAccept::decode(&accept_bytes).unwrap();
        let mut initiator_session = pending.finish(&accept).unwrap();
        let mut responder_session = accepted.session;
        assert_eq!(initiator_session.local(), initiator_ep);
        assert_eq!(initiator_session.remote(), responder_ep);
        assert_eq!(responder_session.local(), responder_ep);
        assert_eq!(responder_session.remote(), initiator_ep);

        for index in 0..3_u8 {
            let plaintext = vec![index; 100 + usize::from(index)];
            let frame = initiator_session.seal(&plaintext).unwrap();
            assert_eq!(responder_session.open(&frame).unwrap(), plaintext);
            let reply = responder_session.seal(b"ack").unwrap();
            assert_eq!(initiator_session.open(&reply).unwrap(), b"ack");
        }
        assert_eq!(initiator_session.send_sequence(), 3);
        assert_eq!(responder_session.recv_sequence(), 3);
    }

    #[test]
    fn rejects_tampering_replay_and_mismatched_identities() {
        let initiator = identity_from_seed(&[3_u8; 32]).unwrap();
        let responder = identity_from_seed(&[4_u8; 32]).unwrap();
        let other = identity_from_seed(&[5_u8; 32]).unwrap();
        let initiator_ep = endpoint(&initiator);
        let responder_ep = endpoint(&responder);
        let (pending, hello) = PendingInitiator::start(&initiator, responder_ep).unwrap();
        let mut tampered_hello = hello.clone();
        tampered_hello.nonce[0] ^= 1;
        assert_eq!(
            tampered_hello.verify(),
            Err(LinkError::AuthenticationFailed)
        );
        assert!(accept_hello(&responder, endpoint(&other), &hello).is_err());

        let accepted = accept_hello(&responder, initiator_ep, &hello).unwrap();
        let mut accept = accepted.accept;
        accept.nonce[1] ^= 1;
        assert!(matches!(
            pending.finish(&accept),
            Err(LinkError::AuthenticationFailed)
        ));

        let (pending, hello) = PendingInitiator::start(&initiator, responder_ep).unwrap();
        let accepted = accept_hello(&responder, initiator_ep, &hello).unwrap();
        let mut initiator_session = pending.finish(&accepted.accept).unwrap();
        let mut responder_session = accepted.session;
        let frame = initiator_session.seal(b"hello").unwrap();
        let mut tampered = frame.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xff;
        assert_eq!(
            responder_session.open(&tampered),
            Err(LinkError::AuthenticationFailed)
        );
        assert_eq!(responder_session.open(&frame).unwrap(), b"hello");
        assert_eq!(responder_session.open(&frame), Err(LinkError::Sequence));
        assert_eq!(
            initiator_session
                .seal(&vec![0_u8; MAX_LINK_DATA_BYTES + 1])
                .unwrap_err(),
            LinkError::LimitExceeded("data payload")
        );
    }

    #[test]
    fn rejects_malformed_and_duplicate_chunks() {
        let message = vec![7_u8; LINK_HANDSHAKE_CHUNK_BYTES + 5];
        let chunks = chunk_handshake(LinkHandshakeKind::Hello, &message).unwrap();
        assert_eq!(chunks.len(), 2);
        let mut assembler = LinkChunkAssembler::new();
        assert!(assembler.push(&chunks[0]).unwrap().is_none());
        assert!(assembler.push(&chunks[0]).is_err());
        assert!(assembler.push(&chunks[1]).unwrap().is_some());
        assert!(chunk_handshake(LinkHandshakeKind::Hello, &[]).is_err());
        assert!(
            chunk_handshake(
                LinkHandshakeKind::Hello,
                &vec![0_u8; MAX_LINK_HANDSHAKE_BYTES + 1]
            )
            .is_err()
        );
        let mut truncated = chunks[1].clone();
        truncated.pop();
        let mut fresh = LinkChunkAssembler::new();
        assert!(fresh.push(&truncated).is_err());
    }
}
