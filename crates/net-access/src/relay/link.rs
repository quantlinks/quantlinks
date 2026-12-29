// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Reliable, ordered byte streams over lossy mesh-link datagrams.

use std::collections::{BTreeMap, VecDeque};

use super::{EndReason, malformed};
use crate::error::AccessError;

/// Payload bytes in one segment.
pub const SEGMENT: usize = 1200;
const WINDOW: u32 = 64;
const MIN_RTO: u64 = 120;
const MAX_RTO: u64 = 2_000;
const KEEP_MS: u64 = 2_000;
/// Silence after which a link stream is abandoned.
pub const DEAD_MS: u64 = 15_000;

/// Identifier of one stream between two nodes.
pub type LinkId = [u8; 16];

/// One datagram payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Packet {
    /// Sequenced bytes.
    Segment(LinkId, u32, Vec<u8>),
    /// Next expected sequence and the 64 following it.
    Ack(LinkId, u32, u64),
    /// Liveness probe.
    Keep(LinkId),
    /// The stream no longer exists.
    Reset(LinkId, EndReason),
}

impl Packet {
    /// The stream this packet belongs to.
    #[must_use]
    pub const fn id(&self) -> LinkId {
        match self {
            Self::Segment(id, ..) | Self::Ack(id, ..) | Self::Keep(id) | Self::Reset(id, _) => *id,
        }
    }

    /// Wire form.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = self.id().to_vec();
        match self {
            Self::Segment(_, sequence, bytes) => {
                out.push(1);
                out.extend_from_slice(&sequence.to_be_bytes());
                out.extend_from_slice(bytes);
            }
            Self::Ack(_, next, seen) => {
                out.push(2);
                out.extend_from_slice(&next.to_be_bytes());
                out.extend_from_slice(&seen.to_be_bytes());
            }
            Self::Keep(_) => out.push(3),
            Self::Reset(_, reason) => out.extend([4, reason.code()]),
        }
        out
    }

    /// Parses a wire form.
    pub fn decode(bytes: &[u8]) -> Result<Self, AccessError> {
        if bytes.len() < 17 || bytes.len() > 21 + SEGMENT {
            return Err(malformed());
        }
        let id: LinkId = bytes[..16].try_into().map_err(|_| malformed())?;
        let body = &bytes[17..];
        let number =
            |at: usize| u32::from_be_bytes([body[at], body[at + 1], body[at + 2], body[at + 3]]);
        match (bytes[16], body.len()) {
            (1, 5..) => Ok(Self::Segment(id, number(0), body[4..].to_vec())),
            (2, 12) => Ok(Self::Ack(
                id,
                number(0),
                u64::from_be_bytes(body[4..12].try_into().map_err(|_| malformed())?),
            )),
            (3, 0) => Ok(Self::Keep(id)),
            (4, 1) => Ok(Self::Reset(id, EndReason::from_code(body[0])?)),
            _ => Err(malformed()),
        }
    }
}

#[derive(Debug)]
struct Flight {
    bytes: Vec<u8>,
    sent: u64,
    tries: u32,
    done: bool,
}

/// Send and receive state of one link stream.
#[derive(Debug)]
pub struct LinkStream {
    id: LinkId,
    queued: VecDeque<Vec<u8>>,
    flight: BTreeMap<u32, Flight>,
    base: u32,
    next: u32,
    expected: u32,
    early: BTreeMap<u32, Vec<u8>>,
    dirty: bool,
    heard: u64,
    kept: u64,
    progress: u64,
    rto: u64,
}

impl LinkStream {
    /// New stream that sent and received nothing.
    #[must_use]
    pub fn new(id: LinkId, rtt_ms: Option<u64>, now: u64) -> Self {
        Self {
            id,
            queued: VecDeque::new(),
            flight: BTreeMap::new(),
            base: 0,
            next: 0,
            expected: 0,
            early: BTreeMap::new(),
            dirty: false,
            heard: now,
            kept: now,
            progress: now,
            rto: rtt_ms.map_or(300, |rtt| {
                (rtt.saturating_mul(3).saturating_add(40)).clamp(MIN_RTO, MAX_RTO)
            }),
        }
    }

    /// Appends bytes to send.
    pub fn push(&mut self, bytes: &[u8]) {
        let mut rest = bytes;
        if let Some(tail) = self.queued.back_mut()
            && tail.len() < SEGMENT
        {
            let (head, more) = rest.split_at(rest.len().min(SEGMENT - tail.len()));
            tail.extend_from_slice(head);
            rest = more;
        }
        self.queued.extend(rest.chunks(SEGMENT).map(<[u8]>::to_vec));
    }

    /// Discards everything not yet sent or acknowledged.
    pub fn discard(&mut self) {
        self.queued.clear();
        self.flight.clear();
        self.base = self.next;
    }

    /// Whether all bytes were acknowledged.
    #[must_use]
    pub fn flushed(&self) -> bool {
        self.queued.is_empty() && self.flight.is_empty()
    }

    /// Segments waiting to be sent.
    #[must_use]
    pub fn backlog(&self) -> usize {
        self.queued.len()
    }

    /// Whether the peer has been silent or stalled for too long.
    #[must_use]
    pub fn dead(&self, now: u64) -> bool {
        now.saturating_sub(self.heard) > DEAD_MS
            || (!self.flight.is_empty() && now.saturating_sub(self.progress) > DEAD_MS)
    }

    /// Accepts one packet and returns newly in-order bytes.
    pub fn receive(&mut self, packet: Packet, now: u64) -> Vec<u8> {
        self.heard = now;
        let mut out = Vec::new();
        match packet {
            Packet::Segment(_, sequence, bytes) => {
                self.dirty = true;
                if sequence == self.expected {
                    self.expected = self.expected.saturating_add(1);
                    out = bytes;
                    while let Some(more) = self.early.remove(&self.expected) {
                        self.expected = self.expected.saturating_add(1);
                        out.extend_from_slice(&more);
                    }
                } else if sequence > self.expected && sequence - self.expected < WINDOW {
                    self.early.entry(sequence).or_insert(bytes);
                }
            }
            Packet::Ack(_, next, seen) => {
                if next > self.next {
                    return out;
                }
                if next > self.base {
                    self.base = next;
                    self.flight.retain(|sequence, _| *sequence >= next);
                    self.progress = now;
                }
                for bit in 0..64 {
                    if seen & (1 << bit) != 0
                        && let Some(flight) = self.flight.get_mut(&next.saturating_add(1 + bit))
                    {
                        if !flight.done {
                            self.progress = now;
                        }
                        flight.done = true;
                    }
                }
            }
            Packet::Keep(_) | Packet::Reset(..) => {}
        }
        out
    }

    /// Acknowledgement or keepalive due now.
    pub fn control(&mut self, now: u64) -> Option<Packet> {
        if core::mem::take(&mut self.dirty) {
            let mut seen = 0_u64;
            for sequence in self.early.keys() {
                seen |= 1 << (sequence - self.expected - 1);
            }
            self.kept = now;
            return Some(Packet::Ack(self.id, self.expected, seen));
        }
        if now.saturating_sub(self.kept) >= KEEP_MS {
            self.kept = now;
            return Some(Packet::Keep(self.id));
        }
        None
    }

    /// One segment to send now, preferring retransmissions.
    pub fn segment(&mut self, now: u64) -> Option<Packet> {
        for (sequence, flight) in &mut self.flight {
            let wait = (self.rto << flight.tries.min(3)).min(MAX_RTO);
            if !flight.done && now.saturating_sub(flight.sent) >= wait {
                flight.sent = now;
                flight.tries = flight.tries.saturating_add(1);
                return Some(Packet::Segment(self.id, *sequence, flight.bytes.clone()));
            }
        }
        if self.next - self.base >= WINDOW || self.next == u32::MAX {
            return None;
        }
        let bytes = self.queued.pop_front()?;
        if self.flight.is_empty() {
            self.progress = now;
        }
        let sequence = self.next;
        self.next += 1;
        self.kept = now;
        self.flight.insert(
            sequence,
            Flight {
                bytes: bytes.clone(),
                sent: now,
                tries: 0,
                done: false,
            },
        );
        Some(Packet::Segment(self.id, sequence, bytes))
    }
}

pub(crate) fn fuzz(data: &[u8]) {
    let mut stream = LinkStream::new([7; 16], None, 0);
    stream.push(&[1; SEGMENT * 3]);
    let mut now = 0;
    for chunk in data.chunks(8) {
        drop(Packet::decode(chunk));
        drop(stream.segment(now));
        for pair in chunk.as_chunks::<2>().0 {
            let (op, value) = (pair[0], u32::from(pair[1]));
            let packet = if op & 1 == 0 {
                Packet::Segment([7; 16], value, vec![op])
            } else {
                Packet::Ack([7; 16], value % 8, u64::from(op))
            };
            drop(stream.receive(packet, now));
        }
        drop(stream.control(now));
        now += 100;
    }
    drop(Packet::decode(data));
}
