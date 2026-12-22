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
    reason = "mesh link runtime wraps sans-io link state and endpoint maps for daemon diagnostics"
)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;

use net_crypto::SignatureKeyPair;
use net_mesh::{
    EndpointId, LinkAccept, LinkChunkAssembler, LinkError, LinkHandshakeKind, LinkHello,
    LinkSession, PendingInitiator, accept_hello, chunk_handshake,
};

const FRAME_TYPE_CHUNK: u8 = 1;
const FRAME_TYPE_DATA: u8 = 2;
/// Maximum decrypted application payloads buffered for daemon consumers.
pub const MAX_RECEIVED_LINK_DATA: usize = 64;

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
    pending: BTreeMap<EndpointId, PendingInitiator>,
    assemblers: BTreeMap<EndpointId, LinkChunkAssembler>,
    sessions: BTreeMap<EndpointId, LinkSession>,
    received_data: VecDeque<(EndpointId, Vec<u8>)>,
    counters: MeshLinkCounters,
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
        MeshLinkStatus {
            sessions: self.sessions.len(),
            pending_handshakes: self.pending.len(),
            partial_handshakes: self.assemblers.len(),
            counters: self.counters,
        }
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
        let (pending, hello) = PendingInitiator::start(identity, remote)?;
        let encoded = hello.encode()?;
        let chunks = chunk_handshake(LinkHandshakeKind::Hello, &encoded)?;
        self.pending.insert(remote, pending);
        self.counters.handshakes_started = self.counters.handshakes_started.saturating_add(1);
        Ok(chunks)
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
            FRAME_TYPE_CHUNK => {
                let assembler = self.assemblers.entry(source).or_default();
                let Some(message) = assembler.push(payload)? else {
                    return Ok(LinkEvent::HandshakePending { remote: source });
                };
                let kind = assembler
                    .kind()
                    .ok_or(LinkError::InvalidEncoding("missing handshake kind"))?;
                let _removed = self.assemblers.remove(&source);
                match kind {
                    LinkHandshakeKind::Hello => {
                        let hello = LinkHello::decode(&message)?;
                        let accepted = accept_hello(identity, source, &hello)?;
                        let encoded = accepted.accept.encode()?;
                        let chunks = chunk_handshake(LinkHandshakeKind::Accept, &encoded)?;
                        let _previous = self.sessions.insert(source, accepted.session);
                        self.counters.sessions_established =
                            self.counters.sessions_established.saturating_add(1);
                        self.counters.handshake_replies =
                            self.counters.handshake_replies.saturating_add(1);
                        Ok(LinkEvent::HandshakeReply {
                            remote: source,
                            chunks,
                        })
                    }
                    LinkHandshakeKind::Accept => {
                        let pending =
                            self.pending
                                .remove(&source)
                                .ok_or(LinkError::InvalidEncoding(
                                    "unexpected link accept without pending handshake",
                                ))?;
                        let accept = LinkAccept::decode(&message)?;
                        let session = pending.finish(&accept)?;
                        let _previous = self.sessions.insert(source, session);
                        self.counters.sessions_established =
                            self.counters.sessions_established.saturating_add(1);
                        Ok(LinkEvent::Established { remote: source })
                    }
                }
            }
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

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        reason = "mesh link runtime tests use fixed seeds and deterministic link endpoint fixtures"
    )]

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
}
