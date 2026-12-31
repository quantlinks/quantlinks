// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Datagram-tolerant operation of mesh links: lost and reordered frames,
//! repeated handshakes, and recovery after either side restarts. Also holds
//! the bounded queues that connect access delivery to the UDP transport.

#![allow(
    clippy::redundant_pub_crate,
    clippy::doc_markdown,
    clippy::single_match_else,
    clippy::shadow_reuse,
    clippy::let_underscore_must_use,
    clippy::too_long_first_doc_paragraph,
    reason = "internal delivery plumbing shares crate-visible helpers"
)]

use alloc::collections::{BTreeMap, VecDeque};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::time::Duration;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

use net_crypto::SignatureKeyPair;
use net_mesh::{
    EndpointId, LINK_NONCE_BYTES, LinkAccept, LinkChunkAssembler, LinkError, LinkHandshakeKind,
    LinkHello, LinkSession, PendingInitiator, accept_hello, chunk_handshake,
};

use super::{
    FRAME_TYPE_CHUNK, FRAME_TYPE_DATA, LinkEvent, MAX_PARTIAL_HANDSHAKES, MAX_PENDING_HANDSHAKES,
    MAX_RECEIVED_LINK_DATA, MeshLinkRuntime, PartialHandshake, PendingHandshake,
};

/// Unauthenticated hint that the sender cannot read our frames. It can only
/// prompt a rate-limited handshake that leaves the live session in place.
const FRAME_TYPE_RESET: u8 = 3;
const CONTROL: &[u8; 4] = b"QLK1";
const RECOVERY_INTERVAL: Duration = Duration::from_secs(2);
const KEEPALIVE: Duration = Duration::from_secs(5);
const SILENCE: Duration = Duration::from_secs(16);
const CANDIDATE_TTL: Duration = Duration::from_secs(30);
const MAX_QUEUED: usize = 2048;
/// Prefix of workflow channel frames on a sealed link.
pub(crate) const WORKFLOW_MAGIC: &[u8; 4] = b"QLW1";

impl UdpLinks {
    pub(super) fn answers_clear(&mut self) {
        self.answers.clear();
        self.accepts.clear();
        self.recent.clear();
        self.links.clear();
    }
}

fn control(kind: u8) -> Vec<u8> {
    vec![b'Q', b'L', b'K', b'1', kind]
}

#[derive(Debug)]
struct Answer {
    nonce: [u8; LINK_NONCE_BYTES],
    chunks: Vec<Vec<u8>>,
    /// Replacement session awaiting proof that the initiator holds it.
    candidate: Option<LinkSession>,
    at: Instant,
}

#[derive(Debug)]
struct Link {
    generation: u64,
    heard: Instant,
    probed: Instant,
}

#[derive(Debug, Default)]
pub(super) struct UdpLinks {
    answers: BTreeMap<EndpointId, Answer>,
    accepts: BTreeMap<EndpointId, PartialHandshake>,
    /// Chunks received since the latest first chunk, in arrival order.
    recent: BTreeMap<(EndpointId, bool), Vec<Vec<u8>>>,
    links: BTreeMap<EndpointId, Link>,
    recovered: BTreeMap<EndpointId, Instant>,
    hinted: BTreeMap<EndpointId, Instant>,
    generation: u64,
}

/// What one datagram produced.
pub(crate) struct Outcome {
    pub(crate) event: Result<LinkEvent, LinkError>,
    pub(crate) replies: Vec<Vec<u8>>,
}

#[derive(Debug, Default)]
struct Queues {
    attached: u64,
    owner: u64,
    links: BTreeMap<EndpointId, (u64, Option<std::net::SocketAddr>)>,
    known: Vec<EndpointId>,
    inbound: VecDeque<(EndpointId, Vec<u8>)>,
    outbound: VecDeque<(EndpointId, Vec<u8>)>,
}

/// Bounded frame exchange between the transport worker and access delivery.
#[derive(Debug, Default)]
pub(crate) struct AccessPort {
    queues: Mutex<Queues>,
    ready: Condvar,
}

impl AccessPort {
    fn lock(&self) -> MutexGuard<'_, Queues> {
        self.queues.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn attach(&self) -> u64 {
        let mut queues = self.lock();
        queues.owner += 1;
        queues.attached = queues.owner;
        queues.owner
    }

    pub(crate) fn detach(&self, owner: u64) {
        let mut queues = self.lock();
        if queues.attached == owner {
            queues.attached = 0;
            queues.inbound.clear();
            queues.outbound.clear();
        }
    }

    pub(crate) fn owner(&self) -> u64 {
        self.lock().owner
    }

    pub(crate) fn attached(&self) -> bool {
        self.lock().attached != 0
    }

    pub(crate) fn receive(&self, from: EndpointId, payload: Vec<u8>) {
        let mut queues = self.lock();
        if queues.attached != 0 && queues.inbound.len() < MAX_QUEUED {
            queues.inbound.push_back((from, payload));
            self.ready.notify_one();
        }
    }

    pub(crate) fn wake(&self) {
        drop(self.lock());
        self.ready.notify_one();
    }

    pub(crate) fn take_inbound(&self, wait: Duration) -> Vec<(EndpointId, Vec<u8>)> {
        let mut queues = self.lock();
        if queues.inbound.is_empty() && !wait.is_zero() {
            queues = self
                .ready
                .wait_timeout(queues, wait)
                .unwrap_or_else(PoisonError::into_inner)
                .0;
        }
        queues.inbound.drain(..).collect()
    }

    pub(crate) fn send(&self, frames: Vec<(EndpointId, Vec<u8>)>) {
        let mut queues = self.lock();
        let room = MAX_QUEUED.saturating_sub(queues.outbound.len());
        queues.outbound.extend(frames.into_iter().take(room));
    }

    pub(crate) fn take_outbound(&self) -> Vec<(EndpointId, Vec<u8>)> {
        self.lock().outbound.drain(..).collect()
    }

    pub(crate) fn publish(
        &self,
        links: BTreeMap<EndpointId, (u64, Option<std::net::SocketAddr>)>,
        known: Vec<EndpointId>,
    ) {
        let mut queues = self.lock();
        queues.links = links;
        queues.known = known;
    }

    pub(crate) fn links(&self) -> BTreeMap<EndpointId, (u64, Option<std::net::SocketAddr>)> {
        self.lock().links.clone()
    }

    pub(crate) fn knows(&self, peer: EndpointId) -> bool {
        self.lock().known.contains(&peer)
    }
}

fn due(map: &mut BTreeMap<EndpointId, Instant>, peer: EndpointId, now: Instant) -> bool {
    if map
        .get(&peer)
        .is_some_and(|last| now.saturating_duration_since(*last) < RECOVERY_INTERVAL)
    {
        return false;
    }
    if map.len() >= 256 {
        map.retain(|_, last| now.saturating_duration_since(*last) < RECOVERY_INTERVAL);
    }
    map.insert(peer, now);
    true
}

impl MeshLinkRuntime {
    pub(crate) fn access_port(&self) -> Arc<AccessPort> {
        Arc::clone(&self.port)
    }

    pub(crate) fn workflow_port(&self) -> Arc<AccessPort> {
        Arc::clone(&self.workflow_port)
    }

    fn link(&mut self, peer: EndpointId, now: Instant) -> &mut Link {
        let generation = &mut self.udp.generation;
        self.udp.links.entry(peer).or_insert_with(|| {
            *generation += 1;
            Link {
                generation: *generation,
                heard: now,
                probed: now,
            }
        })
    }

    fn install(&mut self, peer: EndpointId, session: LinkSession, now: Instant) {
        self.sessions.insert(peer, session);
        self.rekeying.remove(&peer);
        self.udp.links.remove(&peer);
        self.link(peer, now);
        self.counters.sessions_established = self.counters.sessions_established.saturating_add(1);
    }

    /// Lists live datagram sessions and their generations.
    pub(crate) fn udp_sessions(
        &mut self,
        peers: &[(EndpointId, std::net::SocketAddr)],
    ) -> BTreeMap<EndpointId, (u64, Option<std::net::SocketAddr>)> {
        let now = Instant::now();
        let sessions = &self.sessions;
        self.udp.links.retain(|peer, _| sessions.contains_key(peer));
        let mut out = BTreeMap::new();
        for (peer, address) in peers {
            if self.sessions.contains_key(peer) {
                let link = self.link(*peer, now);
                out.insert(*peer, (link.generation, Some(*address)));
            }
        }
        out
    }

    /// Starts replacing a session without dropping it.
    fn recover(
        &mut self,
        peer: EndpointId,
        identity: &SignatureKeyPair,
        now: Instant,
    ) -> Vec<Vec<u8>> {
        let Ok(local) = EndpointId::from_public_key(identity.public_key().as_bytes()) else {
            return Vec::new();
        };
        if self.pending.contains_key(&peer) || !due(&mut self.udp.recovered, peer, now) {
            return Vec::new();
        }
        if local > peer {
            // Ask the designated initiator to start over.
            return vec![vec![net_mesh::LINK_PROTOCOL_VERSION, FRAME_TYPE_RESET]];
        }
        if self.pending.len() >= MAX_PENDING_HANDSHAKES {
            return Vec::new();
        }
        let Ok((pending, chunks)) =
            PendingInitiator::start(identity, peer).and_then(|(pending, hello)| {
                Ok((
                    pending,
                    chunk_handshake(LinkHandshakeKind::Hello, &hello.encode()?)?,
                ))
            })
        else {
            return Vec::new();
        };
        self.pending.insert(
            peer,
            PendingHandshake {
                pending,
                chunks: chunks.clone(),
                started_at: now,
                last_sent_at: now,
                attempts: 1,
            },
        );
        self.counters.handshakes_started = self.counters.handshakes_started.saturating_add(1);
        chunks
    }

    fn hint(&mut self, peer: EndpointId, now: Instant) -> Vec<Vec<u8>> {
        if due(&mut self.udp.hinted, peer, now) && !self.pending.contains_key(&peer) {
            vec![vec![net_mesh::LINK_PROTOCOL_VERSION, FRAME_TYPE_RESET]]
        } else {
            Vec::new()
        }
    }

    /// Probes idle sessions and replaces ones that stopped answering.
    pub(crate) fn udp_maintain(
        &mut self,
        peers: &[EndpointId],
        identity: &SignatureKeyPair,
    ) -> Vec<(EndpointId, Vec<u8>)> {
        let now = Instant::now();
        self.udp
            .answers
            .retain(|_, answer| now.saturating_duration_since(answer.at) < CANDIDATE_TTL);
        let mut out = Vec::new();
        for peer in peers {
            if !self.sessions.contains_key(peer) {
                continue;
            }
            let link = self.link(*peer, now);
            if now.saturating_duration_since(link.probed) < KEEPALIVE {
                continue;
            }
            link.probed = now;
            let silent = now.saturating_duration_since(link.heard);
            if silent >= SILENCE {
                out.extend(
                    self.recover(*peer, identity, now)
                        .into_iter()
                        .map(|frame| (*peer, frame)),
                );
            } else if silent >= KEEPALIVE
                && let Ok(frame) = self.seal(*peer, &control(1))
            {
                out.push((*peer, frame));
            }
        }
        out
    }

    /// Handles one datagram from a UDP peer.
    pub(crate) fn handle_datagram(
        &mut self,
        source: EndpointId,
        frame: &[u8],
        identity: &SignatureKeyPair,
    ) -> Outcome {
        let now = Instant::now();
        let mut replies = Vec::new();
        let event = match frame.get(1).copied() {
            Some(FRAME_TYPE_DATA) => self.open_datagram(source, frame, identity, now, &mut replies),
            Some(FRAME_TYPE_CHUNK) => {
                self.chunk_datagram(source, frame, identity, now, &mut replies)
            }
            Some(FRAME_TYPE_RESET) if frame.len() == 2 => {
                if self.sessions.contains_key(&source) {
                    let local = EndpointId::from_public_key(identity.public_key().as_bytes());
                    if local.is_ok_and(|local| local < source) {
                        replies = self.recover(source, identity, now);
                    }
                }
                Ok(LinkEvent::HandshakePending { remote: source })
            }
            _ => self.handle_inbound_inner(source, frame, identity),
        };
        if event.is_err() {
            self.counters.rejected = self.counters.rejected.saturating_add(1);
        }
        Outcome { event, replies }
    }

    fn open_datagram(
        &mut self,
        source: EndpointId,
        frame: &[u8],
        identity: &SignatureKeyPair,
        now: Instant,
        replies: &mut Vec<Vec<u8>>,
    ) -> Result<LinkEvent, LinkError> {
        let confirmed = self.udp.answers.get_mut(&source).and_then(|answer| {
            let plaintext = answer.candidate.as_mut()?.open_datagram(frame).ok()?;
            Some((answer.candidate.take()?, plaintext))
        });
        let plaintext = if let Some((session, plaintext)) = confirmed {
            self.install(source, session, now);
            plaintext
        } else {
            let Some(session) = self.sessions.get_mut(&source) else {
                replies.extend(self.hint(source, now));
                return Err(LinkError::InvalidEncoding(
                    "link data frame without established session",
                ));
            };
            match session.open_datagram(frame) {
                Ok(plaintext) => plaintext,
                Err(error) => {
                    // An unreadable frame while idle suggests lost state.
                    let idle = now.saturating_duration_since(self.link(source, now).heard)
                        >= RECOVERY_INTERVAL;
                    if idle {
                        replies.extend(self.recover(source, identity, now));
                    }
                    return Err(error);
                }
            }
        };
        self.link(source, now).heard = now;
        if plaintext.len() == 5 && plaintext.starts_with(CONTROL) {
            if plaintext.get(4) == Some(&1)
                && let Ok(reply) = self.seal(source, &control(2))
            {
                replies.push(reply);
            }
            return Ok(LinkEvent::HandshakePending { remote: source });
        }
        self.counters.data_received = self.counters.data_received.saturating_add(1);
        if !net_access::delivery::Envelope::matches(&plaintext)
            && !plaintext.starts_with(WORKFLOW_MAGIC)
        {
            if self.received_data.len() >= MAX_RECEIVED_LINK_DATA {
                self.received_data.pop_front();
            }
            self.received_data.push_back((source, plaintext.clone()));
        }
        Ok(LinkEvent::Data {
            remote: source,
            payload: plaintext,
        })
    }

    fn chunk_datagram(
        &mut self,
        source: EndpointId,
        frame: &[u8],
        identity: &SignatureKeyPair,
        now: Instant,
        replies: &mut Vec<Vec<u8>>,
    ) -> Result<LinkEvent, LinkError> {
        let waiting = LinkEvent::HandshakePending { remote: source };
        // Leftover chunks of one direction must not disturb the other.
        let is_accept = frame.get(2) == Some(&2);
        let assemblers = if is_accept {
            &mut self.udp.accepts
        } else {
            self.assemblers.get_mut()
        };
        Self::retain_live_assemblers(assemblers, now);
        if !assemblers.contains_key(&source) && assemblers.len() >= MAX_PARTIAL_HANDSHAKES {
            return Err(LinkError::LimitExceeded("partial handshake assemblers"));
        }
        let entry = assemblers
            .entry(source)
            .or_insert_with(|| PartialHandshake {
                assembler: LinkChunkAssembler::new(),
                updated_at: now,
            });
        entry.updated_at = now;
        let result = entry.assembler.push_datagram(frame);
        let kind = entry.assembler.kind();
        if result != Ok(None) {
            assemblers.remove(&source);
        }
        if self.udp.recent.len() > MAX_PARTIAL_HANDSHAKES * 2 {
            self.udp.recent.clear();
        }
        let recent = self.udp.recent.entry((source, is_accept)).or_default();
        if frame.get(3..5) == Some(&[0, 0]) || recent.len() >= 32 {
            recent.clear();
        }
        recent.push(frame.to_vec());
        let Some(message) = result? else {
            return Ok(waiting);
        };
        let outcome = match kind {
            Some(LinkHandshakeKind::Hello) => self.answer_hello(source, &message, identity, now),
            Some(LinkHandshakeKind::Accept) => self.take_accept(source, &message, now, replies),
            None => Ok(waiting),
        };
        if matches!(
            outcome,
            Err(LinkError::AuthenticationFailed
                | LinkError::InvalidEncoding(_)
                | LinkError::UnexpectedEndpoint)
        ) {
            // Chunks carry no message id, so a tail left by one message can
            // complete early with the head of the next. Keep that head.
            let recent = self
                .udp
                .recent
                .get(&(source, is_accept))
                .cloned()
                .unwrap_or_default();
            let mut assembler = LinkChunkAssembler::new();
            let mut partial = !recent.is_empty();
            for chunk in &recent {
                if assembler.push_datagram(chunk) != Ok(None) {
                    partial = false;
                    break;
                }
            }
            if partial {
                let assemblers = if is_accept {
                    &mut self.udp.accepts
                } else {
                    self.assemblers.get_mut()
                };
                assemblers.insert(
                    source,
                    PartialHandshake {
                        assembler,
                        updated_at: now,
                    },
                );
            }
        }
        outcome
    }

    fn take_accept(
        &mut self,
        source: EndpointId,
        message: &[u8],
        now: Instant,
        replies: &mut Vec<Vec<u8>>,
    ) -> Result<LinkEvent, LinkError> {
        let accept = LinkAccept::decode(message)?;
        let pending = self
            .pending
            .get(&source)
            .ok_or(LinkError::AuthenticationFailed)?;
        pending.pending.answers(&accept)?;
        let pending = self
            .pending
            .remove(&source)
            .ok_or(LinkError::AuthenticationFailed)?;
        let session = pending.pending.finish(&accept)?;
        self.udp.answers.remove(&source);
        self.install(source, session, now);
        replies.push(self.seal(source, &control(1))?);
        Ok(LinkEvent::Established { remote: source })
    }

    fn answer_hello(
        &mut self,
        source: EndpointId,
        message: &[u8],
        identity: &SignatureKeyPair,
        now: Instant,
    ) -> Result<LinkEvent, LinkError> {
        let hello = LinkHello::decode(message)?;
        if let Some(answer) = self.udp.answers.get(&source)
            && answer.nonce == hello.nonce
            && now.saturating_duration_since(answer.at) < CANDIDATE_TTL
            && (answer.candidate.is_some()
                || self
                    .sessions
                    .get(&source)
                    .is_some_and(|session| session.recv_sequence() == 0))
        {
            // Our accept was lost; the same answer is safe to repeat.
            return Ok(LinkEvent::HandshakeReply {
                remote: source,
                chunks: answer.chunks.clone(),
            });
        }
        if self.hello_nonce_accepted(source, &hello.nonce) {
            return Err(LinkError::InvalidEncoding("replayed link hello nonce"));
        }
        let replacing = self.sessions.contains_key(&source) && !self.rekeying.contains(&source);
        if replacing
            && self
                .udp
                .answers
                .get(&source)
                .is_some_and(|answer| now.saturating_duration_since(answer.at) < RECOVERY_INTERVAL)
        {
            return Err(LinkError::LimitExceeded("link recovery rate"));
        }
        let accepted = accept_hello(identity, source, &hello)?;
        let chunks = chunk_handshake(LinkHandshakeKind::Accept, &accepted.accept.encode()?)?;
        self.remember_hello_nonce(source, hello.nonce);
        if self.udp.answers.len() >= MAX_PENDING_HANDSHAKES * 4 {
            self.udp.answers.clear();
        }
        let candidate = if replacing {
            Some(accepted.session)
        } else {
            self.install(source, accepted.session, now);
            None
        };
        self.udp.answers.insert(
            source,
            Answer {
                nonce: hello.nonce,
                chunks: chunks.clone(),
                candidate,
                at: now,
            },
        );
        self.counters.handshake_replies = self.counters.handshake_replies.saturating_add(1);
        Ok(LinkEvent::HandshakeReply {
            remote: source,
            chunks,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::assert_is_empty,
        reason = "fixed test fixtures"
    )]

    use super::*;

    struct Side {
        id: EndpointId,
        key: SignatureKeyPair,
        links: MeshLinkRuntime,
    }

    fn pair() -> (Side, Side) {
        let side = |seed: u8| {
            let key = net_crypto::identity_from_seed(&[seed; 32]).unwrap();
            Side {
                id: EndpointId::from_public_key(key.public_key().as_bytes()).unwrap(),
                key,
                links: MeshLinkRuntime::new(),
            }
        };
        let (a, b) = (side(1), side(2));
        if a.id < b.id { (a, b) } else { (b, a) }
    }

    fn deliver(from: EndpointId, to: &mut Side, frames: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for frame in frames {
            let outcome = to.links.handle_datagram(from, &frame, &to.key);
            if let Ok(LinkEvent::HandshakeReply { chunks, .. }) = outcome.event {
                out.extend(chunks);
            }
            out.extend(outcome.replies);
        }
        out
    }

    fn exchange(a: &mut Side, b: &mut Side, mut frames: Vec<Vec<u8>>) {
        for _ in 0..6 {
            frames = deliver(a.id, b, frames);
            frames = deliver(b.id, a, frames);
        }
    }

    fn carries(a: &mut Side, b: &mut Side) -> bool {
        let frame = a.links.seal(b.id, b"hello").unwrap();
        matches!(
            b.links.handle_datagram(a.id, &frame, &b.key).event,
            Ok(LinkEvent::Data { .. })
        )
    }

    #[test]
    fn survives_loss_and_either_restart() {
        let (mut a, mut b) = pair();
        let hello = a.links.initiate(&a.key, b.id).unwrap();
        // A lost chunk followed by a full retransmission completes.
        deliver(a.id, &mut b, hello[1..].to_vec());
        let accept = deliver(a.id, &mut b, hello.clone());
        assert!(!accept.is_empty());
        assert_eq!(deliver(a.id, &mut b, hello.clone()), accept);
        exchange(&mut b, &mut a, accept);
        a.links.seal(b.id, b"lost").unwrap();
        let late = a.links.seal(b.id, b"late").unwrap();
        assert!(carries(&mut a, &mut b));
        assert!(b.links.handle_datagram(a.id, &late, &b.key).event.is_ok());
        assert!(b.links.handle_datagram(a.id, &late, &b.key).event.is_err());

        // The initiator restarts.
        a.links = MeshLinkRuntime::new();
        let fresh = a.links.initiate(&a.key, b.id).unwrap();
        b.links.udp.answers.clear();
        exchange(&mut a, &mut b, fresh);
        assert!(carries(&mut a, &mut b));
        assert!(carries(&mut b, &mut a));

        // A replayed hello does not displace the live session.
        b.links.udp.answers.clear();
        b.links.accepted_hello_nonces.clear();
        assert!(!deliver(a.id, &mut b, hello).is_empty());
        assert!(carries(&mut a, &mut b));

        // The responder restarts.
        b.links = MeshLinkRuntime::new();
        let stale = a.links.seal(b.id, b"stale").unwrap();
        exchange(&mut a, &mut b, vec![stale]);
        assert!(carries(&mut a, &mut b));
        assert!(carries(&mut b, &mut a));
    }
}
