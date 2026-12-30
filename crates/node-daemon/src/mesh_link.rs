// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-side mesh link session manager.
//!
//! Binds the sans-io authenticated link handshake in `net-mesh` to daemon
//! state: chunk reassembly per remote endpoint, pending initiator state,
//! established ratcheting sessions, encrypted frame sealing/opening, and
//! bounded counters for diagnostics.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::needless_pass_by_value,
    clippy::disallowed_methods,
    reason = "mesh link runtime wraps sans-io link state, endpoint maps, and monotonic partial-handshake TTLs for daemon diagnostics"
)]

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::time::Duration;
use std::time::Instant;

use net_crypto::SignatureKeyPair;
use net_mesh::{
    EndpointId, LINK_NONCE_BYTES, LinkAccept, LinkChunkAssembler, LinkError, LinkHandshakeKind,
    LinkHello, LinkSession, PendingInitiator, accept_hello, chunk_handshake,
};

const FRAME_TYPE_CHUNK: u8 = 1;
const FRAME_TYPE_DATA: u8 = 2;
/// Maximum concurrent partial inbound handshake assemblers.
pub const MAX_PARTIAL_HANDSHAKES: usize = 64;
/// Maximum idle lifetime of one partial inbound handshake assembler.
const PARTIAL_HANDSHAKE_TTL: Duration = Duration::from_secs(30);
/// Maximum decrypted application payloads buffered for daemon consumers.
pub const MAX_RECEIVED_LINK_DATA: usize = 64;
/// Maximum lifetime of a pending outbound handshake before it is abandoned.
pub const PENDING_HANDSHAKE_TTL: Duration = Duration::from_secs(60);
/// Interval between outbound handshake hello retransmissions.
pub const HANDSHAKE_RETRANSMIT_INTERVAL: Duration = Duration::from_secs(2);
/// Maximum hello retransmission attempts before a pending handshake expires.
pub const MAX_HANDSHAKE_RETRANSMITS: u32 = 8;
/// Maximum concurrent outbound handshakes awaiting an accept message.
pub const MAX_PENDING_HANDSHAKES: usize = 64;
/// Maximum accepted hello nonces retained per remote endpoint.
const MAX_ACCEPTED_HELLO_NONCES: usize = 8;

/// One outbound handshake awaiting an accept message.
#[derive(Debug)]
struct PendingHandshake {
    /// Sans-io pending initiator state holding the ephemeral KEM secret.
    pending: PendingInitiator,
    /// Encoded hello chunks retained for retransmission.
    chunks: Vec<Vec<u8>>,
    /// First attempt timestamp.
    started_at: Instant,
    /// Last hello transmission timestamp.
    last_sent_at: Instant,
    /// Number of hello transmissions attempted so far.
    attempts: u32,
}

/// One partial inbound handshake stream and its last-activity timestamp.
#[derive(Debug)]
struct PartialHandshake {
    /// Bounded chunk assembler for the handshake message.
    assembler: LinkChunkAssembler,
    /// Last time a chunk was accepted for this source.
    updated_at: Instant,
}

/// Counters for daemon mesh link activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeshLinkCounters {
    /// Handshake attempts initiated locally.
    pub handshakes_started: u64,
    /// Handshake accept replies generated for remote initiators.
    pub handshake_replies: u64,
    /// Sessions successfully authenticated and established.
    pub sessions_established: u64,
    /// Encrypted data frames sealed locally.
    pub data_sent: u64,
    /// Encrypted data frames opened from remote peers.
    pub data_received: u64,
    /// Malformed, unauthorized, or unexpected frames rejected.
    pub rejected: u64,
    /// Outbound handshake hello retransmissions emitted.
    pub handshake_retransmits: u64,
    /// Pending outbound handshakes abandoned after timeout/retry exhaustion.
    pub handshake_timeouts: u64,
}

/// Bounded mesh link diagnostics summary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct MeshLinkStatus {
    /// Active authenticated sessions.
    pub sessions: usize,
    /// Pending outbound handshakes awaiting an accept message.
    pub pending_handshakes: usize,
    /// Partial inbound handshake chunk assemblies in progress.
    pub partial_handshakes: usize,
    /// Activity counters.
    pub counters: MeshLinkCounters,
}

/// Outcome of processing one inbound link frame from a mesh path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkEvent {
    /// Handshake chunk accepted; more chunks are still required.
    HandshakePending {
        /// Remote endpoint that sent the chunk.
        remote: EndpointId,
    },
    /// Responder produced accept chunks that must be sent back to `remote`.
    HandshakeReply {
        /// Remote initiator endpoint.
        remote: EndpointId,
        /// Chunked accept frames to transmit as mesh link payloads.
        chunks: Vec<Vec<u8>>,
    },
    /// Initiator completed the handshake from an accept message.
    Established {
        /// Remote responder endpoint.
        remote: EndpointId,
    },
    /// Decrypted application payload from an established session.
    Data {
        /// Remote endpoint that sent the encrypted frame.
        remote: EndpointId,
        /// Authenticated decrypted payload bytes.
        payload: Vec<u8>,
    },
}

/// Daemon mesh link session manager.
#[derive(Debug, Default)]
pub struct MeshLinkRuntime {
    pending: BTreeMap<EndpointId, PendingHandshake>,
    assemblers: RefCell<BTreeMap<EndpointId, PartialHandshake>>,
    sessions: BTreeMap<EndpointId, LinkSession>,
    accepted_hello_nonces: BTreeMap<EndpointId, Vec<[u8; LINK_NONCE_BYTES]>>,
    rekeying: BTreeSet<EndpointId>,
    received_data: VecDeque<(EndpointId, Vec<u8>)>,
    counters: MeshLinkCounters,
    udp: udp::UdpLinks,
    port: Arc<AccessPort>,
    workflow_port: Arc<AccessPort>,
}

impl MeshLinkRuntime {
    /// Creates an empty mesh link runtime.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns diagnostic counters and session counts.
    #[must_use]
    pub fn status(&self) -> MeshLinkStatus {
        {
            let mut assemblers = self.assemblers.borrow_mut();
            Self::retain_live_assemblers(&mut assemblers, Instant::now());
        }
        let now = Instant::now();
        let expired = self
            .pending
            .iter()
            .filter(|(_, entry)| {
                now.saturating_duration_since(entry.started_at) >= PENDING_HANDSHAKE_TTL
            })
            .map(|(remote, _)| *remote)
            .collect::<Vec<_>>();
        if !expired.is_empty() {
            // Status is observational; expired entries are pruned by
            // poll_pending. Report only live entries here.
            return MeshLinkStatus {
                sessions: self.sessions.len(),
                pending_handshakes: self.pending.len().saturating_sub(expired.len()),
                partial_handshakes: self.assemblers.borrow().len(),
                counters: self.counters,
            };
        }
        MeshLinkStatus {
            sessions: self.sessions.len(),
            pending_handshakes: self.pending.len(),
            partial_handshakes: self.assemblers.borrow().len(),
            counters: self.counters,
        }
    }

    /// Removes partial handshake assemblers older than the configured TTL.
    fn retain_live_assemblers(
        assemblers: &mut BTreeMap<EndpointId, PartialHandshake>,
        now: Instant,
    ) {
        assemblers.retain(|_, entry| {
            now.saturating_duration_since(entry.updated_at) < PARTIAL_HANDSHAKE_TTL
        });
    }

    /// Clears all live sessions, pending handshakes, partial assemblies, and
    /// buffered received payloads. Returns the number of sessions removed.
    pub fn clear_sessions(&mut self) -> usize {
        let cleared = self.sessions.len();
        self.sessions.clear();
        self.pending.clear();
        self.assemblers.borrow_mut().clear();
        self.accepted_hello_nonces.clear();
        self.rekeying.clear();
        self.received_data.clear();
        self.udp.answers_clear();
        self.port.publish(BTreeMap::new(), Vec::new());
        cleared
    }

    /// Drains bounded decrypted application payloads received from peers.
    pub fn drain_received_data(&mut self) -> Vec<(EndpointId, Vec<u8>)> {
        self.received_data.drain(..).collect()
    }

    /// Returns whether an authenticated session exists to `remote`.
    #[must_use]
    pub fn has_session(&self, remote: EndpointId) -> bool {
        self.sessions.contains_key(&remote)
    }

    /// Returns the remote endpoint identifiers with active authenticated sessions.
    #[must_use]
    pub fn session_endpoints(&self) -> Vec<EndpointId> {
        self.sessions.keys().copied().collect()
    }

    /// Returns whether an outbound handshake to `remote` is pending.
    #[must_use]
    pub fn has_pending_handshake(&self, remote: EndpointId) -> bool {
        self.pending.contains_key(&remote)
    }

    /// Starts a handshake to `remote` and returns chunked hello frames.
    pub fn initiate(
        &mut self,
        identity: &SignatureKeyPair,
        remote: EndpointId,
    ) -> Result<Vec<Vec<u8>>, LinkError> {
        if self.sessions.contains_key(&remote) {
            self.counters.rejected = self.counters.rejected.saturating_add(1);
            return Err(LinkError::InvalidEncoding(
                "mesh link session already established",
            ));
        }
        if self.pending.contains_key(&remote) {
            self.counters.rejected = self.counters.rejected.saturating_add(1);
            return Err(LinkError::InvalidEncoding(
                "mesh link handshake already pending",
            ));
        }
        if self.pending.len() >= MAX_PENDING_HANDSHAKES {
            self.counters.rejected = self.counters.rejected.saturating_add(1);
            return Err(LinkError::LimitExceeded("pending outbound handshakes"));
        }
        let (pending, hello) = PendingInitiator::start(identity, remote)?;
        let encoded = hello.encode()?;
        let chunks = chunk_handshake(LinkHandshakeKind::Hello, &encoded)?;
        let now = Instant::now();
        self.pending.insert(
            remote,
            PendingHandshake {
                pending,
                chunks: chunks.clone(),
                started_at: now,
                last_sent_at: now,
                attempts: 1,
            },
        );
        self.counters.handshakes_started = self.counters.handshakes_started.saturating_add(1);
        Ok(chunks)
    }

    /// Returns due handshake hello retransmissions and prunes timed-out pending
    /// handshakes. The caller queues returned chunks on the mesh path.
    pub fn poll_pending(&mut self, now: Instant) -> Vec<(EndpointId, Vec<Vec<u8>>)> {
        let mut retransmits = Vec::new();
        let mut expired = Vec::new();
        for (remote, entry) in &mut self.pending {
            let age = now.saturating_duration_since(entry.started_at);
            if age >= PENDING_HANDSHAKE_TTL || entry.attempts > MAX_HANDSHAKE_RETRANSMITS {
                expired.push(*remote);
                continue;
            }
            if now.saturating_duration_since(entry.last_sent_at) >= HANDSHAKE_RETRANSMIT_INTERVAL {
                entry.last_sent_at = now;
                entry.attempts = entry.attempts.saturating_add(1);
                self.counters.handshake_retransmits =
                    self.counters.handshake_retransmits.saturating_add(1);
                retransmits.push((*remote, entry.chunks.clone()));
            }
        }
        for remote in expired {
            let _removed = self.pending.remove(&remote);
            self.counters.handshake_timeouts = self.counters.handshake_timeouts.saturating_add(1);
        }
        retransmits
    }

    /// Processes one inbound link payload from `source`.
    pub fn handle_inbound(
        &mut self,
        source: EndpointId,
        payload: &[u8],
        identity: &SignatureKeyPair,
    ) -> Result<LinkEvent, LinkError> {
        match self.handle_inbound_inner(source, payload, identity) {
            Ok(event) => Ok(event),
            Err(error) => {
                self.counters.rejected = self.counters.rejected.saturating_add(1);
                Err(error)
            }
        }
    }

    fn handle_inbound_inner(
        &mut self,
        source: EndpointId,
        payload: &[u8],
        identity: &SignatureKeyPair,
    ) -> Result<LinkEvent, LinkError> {
        let version = payload
            .first()
            .copied()
            .ok_or(LinkError::InvalidEncoding("empty link frame"))?;
        if version != net_mesh::LINK_PROTOCOL_VERSION {
            return Err(LinkError::InvalidEncoding("unsupported link version"));
        }
        let frame_type = payload
            .get(1)
            .copied()
            .ok_or(LinkError::InvalidEncoding("missing link frame type"))?;
        match frame_type {
            FRAME_TYPE_CHUNK => self.handle_chunk_frame(source, payload, identity),
            FRAME_TYPE_DATA => {
                let Some(session) = self.sessions.get_mut(&source) else {
                    return Err(LinkError::InvalidEncoding(
                        "link data frame without established session",
                    ));
                };
                let plaintext = session.open(payload)?;
                if self.received_data.len() >= MAX_RECEIVED_LINK_DATA {
                    let _dropped = self.received_data.pop_front();
                }
                self.received_data.push_back((source, plaintext.clone()));
                self.counters.data_received = self.counters.data_received.saturating_add(1);
                Ok(LinkEvent::Data {
                    remote: source,
                    payload: plaintext,
                })
            }
            _ => Err(LinkError::InvalidEncoding("unknown link frame type")),
        }
    }

    /// Processes one chunked handshake frame for `source`.
    fn handle_chunk_frame(
        &mut self,
        source: EndpointId,
        payload: &[u8],
        identity: &SignatureKeyPair,
    ) -> Result<LinkEvent, LinkError> {
        let now = Instant::now();
        {
            let mut assemblers = self.assemblers.borrow_mut();
            Self::retain_live_assemblers(&mut assemblers, now);
        }
        let (kind, message) = {
            let mut assemblers = self.assemblers.borrow_mut();
            if !assemblers.contains_key(&source) && assemblers.len() >= MAX_PARTIAL_HANDSHAKES {
                return Err(LinkError::LimitExceeded("partial handshake assemblers"));
            }
            let push_result = {
                let entry = assemblers
                    .entry(source)
                    .or_insert_with(|| PartialHandshake {
                        assembler: LinkChunkAssembler::new(),
                        updated_at: now,
                    });
                entry.updated_at = now;
                entry.assembler.push(payload)
            };
            let Some(message) = (match push_result {
                Ok(message) => message,
                Err(error) => {
                    let _removed = assemblers.remove(&source);
                    return Err(error);
                }
            }) else {
                return Ok(LinkEvent::HandshakePending { remote: source });
            };
            let kind = assemblers
                .get(&source)
                .and_then(|entry| entry.assembler.kind())
                .ok_or(LinkError::InvalidEncoding("missing handshake kind"))?;
            let _removed = assemblers.remove(&source);
            (kind, message)
        };
        match kind {
            LinkHandshakeKind::Hello => {
                let hello = LinkHello::decode(&message)?;
                if self.hello_nonce_accepted(source, &hello.nonce) {
                    return Err(LinkError::InvalidEncoding("replayed link hello nonce"));
                }
                if self.sessions.contains_key(&source) && !self.rekeying.contains(&source) {
                    return Err(LinkError::InvalidEncoding(
                        "mesh link session already established",
                    ));
                }
                let accepted = accept_hello(identity, source, &hello)?;
                let encoded = accepted.accept.encode()?;
                let chunks = chunk_handshake(LinkHandshakeKind::Accept, &encoded)?;
                self.remember_hello_nonce(source, hello.nonce);
                let _previous_session = self.sessions.insert(source, accepted.session);
                let _rekey = self.rekeying.remove(&source);
                self.counters.sessions_established =
                    self.counters.sessions_established.saturating_add(1);
                self.counters.handshake_replies = self.counters.handshake_replies.saturating_add(1);
                Ok(LinkEvent::HandshakeReply {
                    remote: source,
                    chunks,
                })
            }
            LinkHandshakeKind::Accept => {
                let pending = self
                    .pending
                    .remove(&source)
                    .ok_or(LinkError::InvalidEncoding(
                        "unexpected link accept without pending handshake",
                    ))?;
                let accept = LinkAccept::decode(&message)?;
                let session = pending.pending.finish(&accept)?;
                let _previous_session = self.sessions.insert(source, session);
                self.counters.sessions_established =
                    self.counters.sessions_established.saturating_add(1);
                Ok(LinkEvent::Established { remote: source })
            }
        }
    }

    /// Marks `remote` for a local rekey so the next verified hello may replace
    /// the established session.
    pub fn begin_rekey(&mut self, remote: EndpointId) {
        if self.sessions.contains_key(&remote) {
            self.rekeying.insert(remote);
        }
    }

    fn hello_nonce_accepted(&self, remote: EndpointId, nonce: &[u8; LINK_NONCE_BYTES]) -> bool {
        self.accepted_hello_nonces
            .get(&remote)
            .is_some_and(|nonces| nonces.iter().any(|accepted| accepted == nonce))
    }

    fn remember_hello_nonce(&mut self, remote: EndpointId, nonce: [u8; LINK_NONCE_BYTES]) {
        let nonces = self.accepted_hello_nonces.entry(remote).or_default();
        if nonces.len() >= MAX_ACCEPTED_HELLO_NONCES {
            nonces.remove(0);
        }
        nonces.push(nonce);
    }

    /// Encrypts one application payload for an established session.
    pub fn seal(&mut self, remote: EndpointId, plaintext: &[u8]) -> Result<Vec<u8>, LinkError> {
        let Some(session) = self.sessions.get_mut(&remote) else {
            self.counters.rejected = self.counters.rejected.saturating_add(1);
            return Err(LinkError::InvalidEncoding(
                "mesh link session is not established",
            ));
        };
        let frame = session.seal(plaintext)?;
        self.counters.data_sent = self.counters.data_sent.saturating_add(1);
        Ok(frame)
    }
}

mod udp;
pub(crate) use udp::{AccessPort, WORKFLOW_MAGIC};

#[cfg(test)]
mod tests {
    #![allow(
        clippy::assert_is_empty,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::panic,
        reason = "mesh link runtime tests use fixed seeds and deterministic link endpoint fixtures"
    )]

    use alloc::vec;

    use net_crypto::identity_from_seed;

    use super::*;

    fn endpoint(identity: &SignatureKeyPair) -> EndpointId {
        EndpointId::from_public_key(identity.public_key().as_bytes()).unwrap()
    }

    #[test]
    fn establishes_session_exchanges_encrypted_data_and_reports_status() {
        let alice_id = identity_from_seed(&[41_u8; 32]).unwrap();
        let bob_id = identity_from_seed(&[42_u8; 32]).unwrap();
        let alice_ep = endpoint(&alice_id);
        let bob_ep = endpoint(&bob_id);
        let mut alice = MeshLinkRuntime::new();
        let mut bob = MeshLinkRuntime::new();
        let hello_chunks = alice.initiate(&alice_id, bob_ep).unwrap();
        assert!(hello_chunks.len() > 1);
        let mut reply_chunks = Vec::new();
        for chunk in hello_chunks {
            match bob.handle_inbound(alice_ep, &chunk, &bob_id).unwrap() {
                LinkEvent::HandshakePending { .. } => {}
                LinkEvent::HandshakeReply { remote, chunks } => {
                    assert_eq!(remote, alice_ep);
                    reply_chunks = chunks;
                }
                other => panic!("unexpected hello event {other:?}"),
            }
        }
        assert_ne!(reply_chunks.len(), 0);
        for chunk in reply_chunks {
            match alice.handle_inbound(bob_ep, &chunk, &alice_id).unwrap() {
                LinkEvent::HandshakePending { .. } => {}
                LinkEvent::Established { remote } => assert_eq!(remote, bob_ep),
                other => panic!("unexpected accept event {other:?}"),
            }
        }
        assert!(alice.has_session(bob_ep));
        assert!(bob.has_session(alice_ep));
        assert_eq!(alice.status().sessions, 1);
        assert_eq!(bob.status().counters.handshake_replies, 1);
        assert_eq!(alice.status().counters.sessions_established, 1);

        let frame = alice.seal(bob_ep, b"mesh link payload").unwrap();
        let event = bob.handle_inbound(alice_ep, &frame, &bob_id).unwrap();
        assert_eq!(
            event,
            LinkEvent::Data {
                remote: alice_ep,
                payload: b"mesh link payload".to_vec(),
            }
        );
        let reply = bob.seal(alice_ep, b"reply payload").unwrap();
        let reply_event = alice.handle_inbound(bob_ep, &reply, &alice_id).unwrap();
        assert_eq!(
            reply_event,
            LinkEvent::Data {
                remote: bob_ep,
                payload: b"reply payload".to_vec(),
            }
        );
        assert_eq!(alice.status().counters.data_sent, 1);
        assert_eq!(bob.status().counters.data_received, 1);
        assert_eq!(
            bob.drain_received_data(),
            vec![(alice_ep, b"mesh link payload".to_vec())]
        );
        assert_eq!(bob.drain_received_data(), Vec::new());
    }

    #[test]
    fn rejects_duplicate_pending_data_without_session_and_bad_frames() {
        let alice_id = identity_from_seed(&[43_u8; 32]).unwrap();
        let bob_id = identity_from_seed(&[44_u8; 32]).unwrap();
        let alice_ep = endpoint(&alice_id);
        let bob_ep = endpoint(&bob_id);
        let mut alice = MeshLinkRuntime::new();
        let mut bob = MeshLinkRuntime::new();
        let _chunks = alice.initiate(&alice_id, bob_ep).unwrap();
        assert!(alice.initiate(&alice_id, bob_ep).is_err());
        assert!(alice.seal(bob_ep, b"no session").is_err());
        assert!(
            bob.handle_inbound(
                alice_ep,
                &[net_mesh::LINK_PROTOCOL_VERSION, FRAME_TYPE_DATA, 0, 0],
                &bob_id
            )
            .is_err()
        );
        assert!(
            bob.handle_inbound(alice_ep, &[net_mesh::LINK_PROTOCOL_VERSION, 99], &bob_id)
                .is_err()
        );
        assert!(bob.status().counters.rejected >= 2);
        assert_eq!(alice.status().pending_handshakes, 1);
    }

    #[test]
    fn bounds_and_expires_partial_handshake_assemblers() {
        let bob_id = identity_from_seed(&[45_u8; 32]).unwrap();
        let mut bob = MeshLinkRuntime::new();
        let chunks = chunk_handshake(LinkHandshakeKind::Hello, &vec![0_u8; 2_048]).unwrap();
        let first = chunks.first().unwrap();
        for index in 0..MAX_PARTIAL_HANDSHAKES {
            let byte = u8::try_from(index).unwrap();
            let source = EndpointId::from_bytes([byte; 16]);
            assert_eq!(
                bob.handle_inbound(source, first, &bob_id).unwrap(),
                LinkEvent::HandshakePending { remote: source }
            );
        }
        assert_eq!(bob.status().partial_handshakes, MAX_PARTIAL_HANDSHAKES);
        let extra = EndpointId::from_bytes([0xaa; 16]);
        assert!(matches!(
            bob.handle_inbound(extra, first, &bob_id),
            Err(LinkError::LimitExceeded(_))
        ));
        assert_eq!(bob.status().counters.rejected, 1);

        let stale = Instant::now()
            .checked_sub(PARTIAL_HANDSHAKE_TTL + Duration::from_secs(1))
            .unwrap();
        {
            let mut assemblers = bob.assemblers.borrow_mut();
            let oldest = EndpointId::from_bytes([0; 16]);
            let entry = assemblers.get_mut(&oldest).unwrap();
            entry.updated_at = stale;
        }
        assert_eq!(bob.status().partial_handshakes, MAX_PARTIAL_HANDSHAKES - 1);
        assert!(matches!(
            bob.handle_inbound(extra, first, &bob_id).unwrap(),
            LinkEvent::HandshakePending { .. }
        ));
        assert_eq!(bob.status().partial_handshakes, MAX_PARTIAL_HANDSHAKES);
    }
    #[test]
    fn retransmits_and_expires_pending_outbound_handshakes() {
        let alice_id = identity_from_seed(&[46_u8; 32]).unwrap();
        let bob_ep = endpoint(&identity_from_seed(&[47_u8; 32]).unwrap());
        let mut alice = MeshLinkRuntime::new();
        let chunks = alice.initiate(&alice_id, bob_ep).unwrap();
        let start = Instant::now();
        assert!(alice.poll_pending(start).is_empty());
        let due = alice.poll_pending(start + HANDSHAKE_RETRANSMIT_INTERVAL);
        assert_eq!(due.len(), 1);
        assert_eq!(due[0].0, bob_ep);
        assert_eq!(due[0].1, chunks);
        assert_eq!(alice.status().counters.handshake_retransmits, 1);
        let _expired = alice.poll_pending(start + PENDING_HANDSHAKE_TTL);
        assert_eq!(alice.status().pending_handshakes, 0);
        assert_eq!(alice.status().counters.handshake_timeouts, 1);
    }

    #[test]
    fn rejects_replayed_hello_and_caps_pending_handshakes() {
        let alice_id = identity_from_seed(&[48_u8; 32]).unwrap();
        let bob_id = identity_from_seed(&[49_u8; 32]).unwrap();
        let alice_ep = endpoint(&alice_id);
        let bob_ep = endpoint(&bob_id);
        let mut alice = MeshLinkRuntime::new();
        let mut bob = MeshLinkRuntime::new();
        let hello_chunks = alice.initiate(&alice_id, bob_ep).unwrap();
        let mut reply_chunks = Vec::new();
        for chunk in &hello_chunks {
            if let LinkEvent::HandshakeReply { chunks, .. } =
                bob.handle_inbound(alice_ep, chunk, &bob_id).unwrap()
            {
                reply_chunks = chunks;
            }
        }
        for chunk in reply_chunks {
            let _event = alice.handle_inbound(bob_ep, &chunk, &alice_id).unwrap();
        }
        assert!(bob.has_session(alice_ep));
        let mut replay_rejected = false;
        for chunk in &hello_chunks {
            if bob.handle_inbound(alice_ep, chunk, &bob_id).is_err() {
                replay_rejected = true;
            }
        }
        assert!(replay_rejected);
        assert!(bob.has_session(alice_ep));
        let sealed = alice.seal(bob_ep, b"still bound").unwrap();
        assert!(matches!(
            bob.handle_inbound(alice_ep, &sealed, &bob_id).unwrap(),
            LinkEvent::Data { .. }
        ));

        let mut capped = MeshLinkRuntime::new();
        for index in 0..MAX_PENDING_HANDSHAKES {
            let byte = u8::try_from(index).unwrap();
            capped
                .initiate(&alice_id, EndpointId::from_bytes([byte; 16]))
                .unwrap();
        }
        assert_eq!(capped.status().pending_handshakes, MAX_PENDING_HANDSHAKES);
        assert!(matches!(
            capped.initiate(&alice_id, EndpointId::from_bytes([0xff; 16])),
            Err(LinkError::LimitExceeded(_))
        ));
    }
}
