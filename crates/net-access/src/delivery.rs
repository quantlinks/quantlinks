// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-node delivery over sealed, lossy mesh-link datagrams.
//!
//! [`Envelope`] is the typed payload carried inside a link session. The
//! [`DeliveryEngine`] is a sans-io state machine: the host feeds it inbound
//! payloads and elapsed milliseconds, and collects outbound payloads.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::integer_division_remainder_used,
    clippy::integer_division,
    reason = "segment offsets are bounded by validated transfer lengths and fixed envelope field sizes"
)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::content::{MAX_CONTAINER_BYTES, ObjectId};
use crate::error::AccessError;

/// Distinguishes access payloads from message frames inside a link session.
pub const ENVELOPE_MAGIC: [u8; 4] = *b"QLA2";
/// Largest datagram payload an envelope may occupy.
pub const MAX_ENVELOPE_BYTES: usize = 1240;
/// Body bytes carried by one data segment.
pub const SEGMENT_BYTES: usize = 1180;
/// Number of later segments covered by one selective acknowledgement.
pub const WINDOW_SEGMENTS: u32 = 128;
const BITMAP_BYTES: usize = 16;
/// Declared limit on the encoded size of an object sent over radio.
pub const MAX_RADIO_OBJECT_BYTES: u64 = 256 * 1024;
/// Largest transfer body for non-object classes.
pub const MAX_CONTROL_TRANSFER_BYTES: u64 = 2 * 1024 * 1024;

const MAX_INBOUND: usize = 8;
const MAX_INBOUND_PER_PEER: usize = 3;
const MAX_INBOUND_BYTES: u64 = 160 * 1024 * 1024;
const INBOUND_IDLE_MS: u64 = 120_000;
const MAX_OUTBOUND: usize = 4;
const SEGMENTS_PER_SECOND: u64 = 6_000;
const BURST_SEGMENTS: u64 = 64;
const MIN_RTO_MS: u64 = 150;
const MAX_RTO_MS: u64 = 3_000;
const MAX_STALLED_ROUNDS: u32 = 6;
const MAX_EVENTS: usize = 256;
const MAX_OTHER: usize = 1024;
const RETRY_BASE_MS: u64 = 500;
const RETRY_MAX_MS: u64 = 30_000;
const REFUSED_RETRY_MAX_MS: u64 = 300_000;
const PING_INTERVAL_MS: u64 = 2_000;

/// Identifies one reliable transfer between two peers.
pub type TransferId = [u8; 16];

/// What a reliable transfer carries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum TransferClass {
    /// An encoded object container. Its identifier derives from the object's.
    Object,
    /// A directory exchange message.
    Directory,
    /// Bounded node-to-node control traffic for later features.
    Control,
}

impl TransferClass {
    const fn code(self) -> u8 {
        match self {
            Self::Object => 1,
            Self::Directory => 2,
            Self::Control => 3,
        }
    }

    const fn limit(self) -> u64 {
        match self {
            Self::Object => MAX_CONTAINER_BYTES as u64,
            Self::Directory | Self::Control => MAX_CONTROL_TRANSFER_BYTES,
        }
    }
}

/// Why a peer refused a transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum Refusal {
    /// The receiver does not host the mailbox or policy excludes the sender.
    Denied,
    /// The peer or node quota is exhausted.
    Quota,
    /// Too many transfers are active.
    Busy,
    /// The content failed verification.
    Invalid,
    /// Storage failed; retry later.
    Unavailable,
}

impl From<&AccessError> for Refusal {
    fn from(error: &AccessError) -> Self {
        match error {
            AccessError::Denied => Self::Denied,
            AccessError::Conflict => Self::Busy,
            AccessError::Storage(_) | AccessError::Crypto(_) | AccessError::Transport(_) => {
                Self::Unavailable
            }
            AccessError::Invalid(message) if message.contains("quota") => Self::Quota,
            _ => Self::Invalid,
        }
    }
}

impl Refusal {
    const ALL: [Self; 5] = [
        Self::Denied,
        Self::Quota,
        Self::Busy,
        Self::Invalid,
        Self::Unavailable,
    ];
}

/// One typed payload inside a sealed mesh-link frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Envelope {
    /// Liveness and round-trip probe.
    Ping(u64),
    /// Answer to a ping.
    Pong(u64),
    /// Announces an object before sending it.
    Offer {
        /// Object identifier.
        object: [u8; 48],
        /// Encoded length.
        total: u32,
    },
    /// The receiver is ready for data.
    Accept(TransferId),
    /// One segment of a transfer.
    Data {
        /// Transfer identifier.
        id: TransferId,
        /// Transfer class.
        class: TransferClass,
        /// Total body length.
        total: u32,
        /// Segment index.
        index: u32,
        /// Segment bytes.
        bytes: Vec<u8>,
    },
    /// Acknowledges every segment below `next` and those set in `seen`.
    Ack {
        /// Transfer identifier.
        id: TransferId,
        /// First missing segment.
        next: u32,
        /// Bit `i` marks segment `next + 1 + i` as received.
        seen: [u8; 16],
    },
    /// The object is durably stored. Only its addressee's receipt counts.
    Receipt([u8; 48]),
    /// A non-object transfer was consumed.
    Done(TransferId),
    /// The transfer was refused.
    Refuse {
        /// Transfer identifier.
        id: TransferId,
        /// Reason.
        reason: Refusal,
    },
    /// The receiver holds no state for this object transfer.
    Unknown(TransferId),
    /// An opaque stream frame.
    Stream(Vec<u8>),
}

fn malformed() -> AccessError {
    AccessError::Encoding("malformed delivery envelope".into())
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn array<const N: usize>(&mut self) -> Result<[u8; N], AccessError> {
        let (head, rest) = self.0.split_first_chunk::<N>().ok_or_else(malformed)?;
        self.0 = rest;
        Ok(*head)
    }
    fn u8(&mut self) -> Result<u8, AccessError> {
        Ok(self.array::<1>()?[0])
    }
    fn u32(&mut self) -> Result<u32, AccessError> {
        Ok(u32::from_be_bytes(self.array()?))
    }
}

fn segment_count(total: u32) -> u32 {
    total.div_ceil(SEGMENT_BYTES as u32)
}

fn segment_len(total: u32, index: u32) -> usize {
    let start = u64::from(index) * SEGMENT_BYTES as u64;
    u64::from(total)
        .saturating_sub(start)
        .min(SEGMENT_BYTES as u64) as usize
}

/// Returns the transfer identifier used for an object.
#[must_use]
pub fn object_transfer_id(object: &[u8; 48]) -> TransferId {
    let mut id = [0; 16];
    id.copy_from_slice(&object[..16]);
    id
}

fn object_array(id: &ObjectId) -> Option<[u8; 48]> {
    id.as_bytes().try_into().ok()
}

impl Envelope {
    /// Whether a link payload is an access envelope.
    #[must_use]
    pub fn matches(payload: &[u8]) -> bool {
        payload.starts_with(&ENVELOPE_MAGIC)
    }

    /// Encodes the envelope.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = ENVELOPE_MAGIC.to_vec();
        match self {
            Self::Ping(stamp) => {
                out.push(1);
                out.extend_from_slice(&stamp.to_be_bytes());
            }
            Self::Pong(stamp) => {
                out.push(2);
                out.extend_from_slice(&stamp.to_be_bytes());
            }
            Self::Offer { object, total } => {
                out.push(3);
                out.extend_from_slice(object);
                out.extend_from_slice(&total.to_be_bytes());
            }
            Self::Accept(id) => {
                out.push(4);
                out.extend_from_slice(id);
            }
            Self::Data {
                id,
                class,
                total,
                index,
                bytes,
            } => {
                out.push(5);
                out.extend_from_slice(id);
                out.push(class.code());
                out.extend_from_slice(&total.to_be_bytes());
                out.extend_from_slice(&index.to_be_bytes());
                out.extend_from_slice(bytes);
            }
            Self::Ack { id, next, seen } => {
                out.push(6);
                out.extend_from_slice(id);
                out.extend_from_slice(&next.to_be_bytes());
                out.extend_from_slice(seen);
            }
            Self::Receipt(object) => {
                out.push(7);
                out.extend_from_slice(object);
            }
            Self::Done(id) => {
                out.push(8);
                out.extend_from_slice(id);
            }
            Self::Refuse { id, reason } => {
                out.push(9);
                out.extend_from_slice(id);
                out.push(*reason as u8);
            }
            Self::Unknown(id) => {
                out.push(10);
                out.extend_from_slice(id);
            }
            Self::Stream(bytes) => {
                out.push(11);
                out.extend_from_slice(bytes);
            }
        }
        out
    }

    /// Decodes and bounds-checks one envelope.
    pub fn decode(payload: &[u8]) -> Result<Self, AccessError> {
        if !Self::matches(payload) || payload.len() > MAX_ENVELOPE_BYTES {
            return Err(malformed());
        }
        let mut reader = Reader(&payload[4..]);
        let valid_total = |total: u32, class: TransferClass| {
            if total == 0 || u64::from(total) > class.limit() {
                Err(malformed())
            } else {
                Ok(total)
            }
        };
        let envelope = match reader.u8()? {
            1 => Self::Ping(u64::from_be_bytes(reader.array()?)),
            2 => Self::Pong(u64::from_be_bytes(reader.array()?)),
            3 => Self::Offer {
                object: reader.array()?,
                total: valid_total(reader.u32()?, TransferClass::Object)?,
            },
            4 => Self::Accept(reader.array()?),
            5 => {
                let id = reader.array()?;
                let class = match reader.u8()? {
                    1 => TransferClass::Object,
                    2 => TransferClass::Directory,
                    3 => TransferClass::Control,
                    _ => return Err(malformed()),
                };
                let total = valid_total(reader.u32()?, class)?;
                let index = reader.u32()?;
                let bytes = core::mem::take(&mut reader.0).to_vec();
                if index >= segment_count(total) || bytes.len() != segment_len(total, index) {
                    return Err(malformed());
                }
                Self::Data {
                    id,
                    class,
                    total,
                    index,
                    bytes,
                }
            }
            6 => {
                let id = reader.array()?;
                let next = reader.u32()?;
                if next > segment_count(MAX_CONTAINER_BYTES as u32) {
                    return Err(malformed());
                }
                Self::Ack {
                    id,
                    next,
                    seen: reader.array()?,
                }
            }
            7 => Self::Receipt(reader.array()?),
            8 => Self::Done(reader.array()?),
            9 => Self::Refuse {
                id: reader.array()?,
                reason: *Refusal::ALL
                    .get(usize::from(reader.u8()?))
                    .ok_or_else(malformed)?,
            },
            10 => Self::Unknown(reader.array()?),
            11 => {
                let bytes = core::mem::take(&mut reader.0).to_vec();
                if bytes.is_empty() {
                    return Err(malformed());
                }
                Self::Stream(bytes)
            }
            _ => return Err(malformed()),
        };
        if reader.0.is_empty() {
            Ok(envelope)
        } else {
            Err(malformed())
        }
    }
}

/// Receiver decision about an offered object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferDecision {
    /// Send the data.
    Accept,
    /// Already durably stored.
    Stored,
    /// Do not send.
    Refuse(Refusal),
}

/// Services the engine needs from its node.
pub trait DeliveryHost {
    /// Decides whether to accept an offered object.
    fn offer(&mut self, peer: &str, object: &ObjectId, total: u64) -> OfferDecision;
    /// Durably stores a received object. Success releases the receipt.
    fn commit(&mut self, peer: &str, object: &ObjectId, bytes: &[u8]) -> Result<(), AccessError>;
    /// Reads an outbound object's encoded bytes.
    fn load(&mut self, object: &ObjectId) -> Option<Vec<u8>>;
    /// Returns the encoded length of an outbound object.
    fn length(&mut self, object: &ObjectId) -> Option<u64>;
    /// Durably removes an outbox entry after its receipt arrived.
    fn delivered(&mut self, peer: &str, object: &ObjectId) -> Result<(), AccessError>;
    /// Whether to accept a non-object transfer.
    fn accept_other(&mut self, _peer: &str, _class: TransferClass, _total: u64) -> bool {
        true
    }
}

/// Observable engine outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryEvent {
    /// A link session became available or was replaced.
    Linked(String),
    /// A link session went away.
    Unlinked(String),
    /// A non-object transfer arrived.
    Received {
        /// Sending peer.
        peer: String,
        /// Class.
        class: TransferClass,
        /// Body.
        bytes: Vec<u8>,
    },
    /// A non-object transfer finished; `None` means success.
    Finished {
        /// Receiving peer.
        peer: String,
        /// Transfer identifier.
        id: TransferId,
        /// Failure reason.
        failure: Option<Refusal>,
    },
    /// A stream frame arrived.
    Stream {
        /// Sending peer.
        peer: String,
        /// Frame.
        bytes: Vec<u8>,
    },
}

#[derive(Debug)]
struct Outbound {
    class: TransferClass,
    object: Option<[u8; 48]>,
    total: u32,
    body: Option<Vec<u8>>,
    base: u32,
    acked: BTreeSet<u32>,
    inflight: BTreeMap<u32, u64>,
    resend: BTreeSet<u32>,
    cursor: u32,
    window: u32,
    probe_at: u64,
    progress_at: u64,
    stalls: u32,
    rto: u64,
}

impl Outbound {
    fn new(class: TransferClass, object: Option<[u8; 48]>, total: u32, now: u64, rto: u64) -> Self {
        Self {
            class,
            object,
            total,
            body: None,
            base: 0,
            acked: BTreeSet::new(),
            inflight: BTreeMap::new(),
            resend: BTreeSet::new(),
            cursor: 0,
            window: 32,
            probe_at: now,
            progress_at: now,
            stalls: 0,
            rto,
        }
    }
}

#[derive(Debug)]
struct Inbound {
    class: TransferClass,
    object: Option<[u8; 48]>,
    total: u32,
    next: u32,
    segments: BTreeMap<u32, Vec<u8>>,
    dirty: bool,
    touched: u64,
}

impl Inbound {
    fn ack(&self, id: TransferId) -> Envelope {
        let mut seen = [0_u8; BITMAP_BYTES];
        for (&index, _) in self
            .segments
            .range(self.next.saturating_add(1)..self.next.saturating_add(1 + WINDOW_SEGMENTS))
        {
            let bit = (index - self.next - 1) as usize;
            seen[bit / 8] |= 1 << (bit % 8);
        }
        Envelope::Ack {
            id,
            next: self.next,
            seen,
        }
    }

    fn bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.total as usize);
        for segment in self.segments.values() {
            out.extend_from_slice(segment);
        }
        out
    }
}

#[derive(Debug, Default, Clone)]
struct Peer {
    generation: u64,
    rtt_ms: Option<u64>,
    ping_at: u64,
    heard: Option<u64>,
}

#[derive(Debug, Clone)]
struct Retry {
    attempts: u32,
    due: u64,
    last: Option<Refusal>,
}

/// Observed state of one linked peer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PeerLink {
    /// Mesh endpoint identifier.
    pub peer: String,
    /// Smoothed round-trip time, once measured.
    pub rtt_ms: Option<u64>,
    /// Whether the peer has answered on this protocol.
    pub reachable: bool,
}

/// State of one queued object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum DeliveryState {
    /// Waiting for a path or for the next retry.
    Queued,
    /// Segments are in flight.
    Sending,
    /// The destination confirmed durable storage.
    Delivered,
    /// Neither state is known.
    Unknown,
}

/// Delivery progress reported to senders and owners.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeliveryStatus {
    /// Current state.
    pub state: DeliveryState,
    /// Encoded bytes acknowledged by the destination.
    pub sent: u64,
    /// Failed attempts since this process started.
    pub attempts: u32,
    /// Most recent refusal.
    pub refusal: Option<Refusal>,
}

/// Returns the delay before retry `attempt`. Refusals by policy back off
/// further than transient failures.
#[must_use]
pub fn backoff_ms(attempt: u32, refusal: Option<Refusal>) -> u64 {
    let ceiling = match refusal {
        Some(Refusal::Denied | Refusal::Invalid | Refusal::Quota) => REFUSED_RETRY_MAX_MS,
        _ => RETRY_MAX_MS,
    };
    let start = if ceiling == REFUSED_RETRY_MAX_MS {
        RETRY_BASE_MS * 8
    } else {
        RETRY_BASE_MS
    };
    start
        .saturating_mul(1 << attempt.saturating_sub(1).min(16))
        .min(ceiling)
}

type Key = (String, TransferId);
type Queued = (String, [u8; 48]);

/// Reliable, paced, windowed transfer engine for one node.
#[derive(Debug, Default)]
pub struct DeliveryEngine {
    peers: BTreeMap<String, Peer>,
    outbound: BTreeMap<Key, Outbound>,
    inbound: BTreeMap<Key, Inbound>,
    finished: VecDeque<(Key, Envelope)>,
    retries: BTreeMap<Queued, Retry>,
    wire: Vec<(String, Vec<u8>)>,
    events: VecDeque<DeliveryEvent>,
    credit: u64,
    credit_at: u64,
    counter: u64,
    seed: u64,
}

impl DeliveryEngine {
    /// Creates an engine. `seed` keeps identifiers distinct across restarts.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            credit: BURST_SEGMENTS,
            ..Self::default()
        }
    }

    fn send(&mut self, peer: &str, envelope: &Envelope) {
        self.wire.push((peer.to_owned(), envelope.encode()));
    }

    fn emit(&mut self, event: DeliveryEvent) {
        if self.events.len() >= MAX_OTHER {
            self.events.pop_front();
        }
        self.events.push_back(event);
    }

    fn rto(&self, peer: &str) -> u64 {
        self.peers
            .get(peer)
            .and_then(|state| state.rtt_ms)
            .map_or(400, |rtt| (rtt * 3 + 50).clamp(MIN_RTO_MS, MAX_RTO_MS))
    }

    /// Publishes the currently established link sessions and generations.
    pub fn set_links(&mut self, links: &BTreeMap<String, u64>, now: u64) {
        let gone: Vec<String> = self
            .peers
            .keys()
            .filter(|peer| !links.contains_key(*peer))
            .cloned()
            .collect();
        for peer in gone {
            self.peers.remove(&peer);
            self.emit(DeliveryEvent::Unlinked(peer));
        }
        for (peer, generation) in links {
            if self
                .peers
                .get(peer)
                .is_some_and(|state| state.generation == *generation)
            {
                continue;
            }
            self.peers.insert(
                peer.clone(),
                Peer {
                    generation: *generation,
                    ping_at: now,
                    ..Peer::default()
                },
            );
            for ((queued, _), retry) in &mut self.retries {
                if queued == peer && retry.last != Some(Refusal::Denied) {
                    retry.due = now;
                    retry.attempts = retry.attempts.min(1);
                }
            }
            // A fresh session may mean the receiver lost state; ask again.
            for ((target, _), out) in &mut self.outbound {
                if target == peer && out.object.is_some() {
                    out.probe_at = now;
                    out.inflight.clear();
                    out.resend.clear();
                    out.cursor = out.base;
                }
            }
            self.emit(DeliveryEvent::Linked(peer.clone()));
        }
    }

    /// Reports linked peers.
    #[must_use]
    pub fn links(&self) -> Vec<PeerLink> {
        self.peers
            .iter()
            .map(|(peer, state)| PeerLink {
                peer: peer.clone(),
                rtt_ms: state.rtt_ms,
                reachable: state.heard.is_some(),
            })
            .collect()
    }

    /// Whether `peer` currently has a link session.
    #[must_use]
    pub fn is_linked(&self, peer: &str) -> bool {
        self.peers.contains_key(peer)
    }

    /// Reports engine-side progress of one outbox entry.
    #[must_use]
    pub fn status(&self, peer: &str, object: &ObjectId) -> DeliveryStatus {
        let mut status = DeliveryStatus {
            state: DeliveryState::Queued,
            sent: 0,
            attempts: 0,
            refusal: None,
        };
        let Some(object) = object_array(object) else {
            return status;
        };
        if let Some(retry) = self.retries.get(&(peer.to_owned(), object)) {
            status.attempts = retry.attempts;
            status.refusal = retry.last;
        }
        if let Some(out) = self
            .outbound
            .get(&(peer.to_owned(), object_transfer_id(&object)))
            && out.body.is_some()
        {
            status.state = DeliveryState::Sending;
            status.sent = (u64::from(out.base) * SEGMENT_BYTES as u64).min(u64::from(out.total));
        }
        status
    }

    /// Number of active transfers in either direction.
    #[must_use]
    pub fn active(&self) -> usize {
        self.outbound.len() + self.inbound.len()
    }

    /// Aligns scheduled objects with the durable outbox and starts due ones.
    pub fn sync_outbox(
        &mut self,
        entries: &[(String, ObjectId)],
        host: &mut dyn DeliveryHost,
        now: u64,
    ) {
        let wanted: BTreeSet<Queued> = entries
            .iter()
            .filter_map(|(peer, id)| Some((peer.clone(), object_array(id)?)))
            .collect();
        self.retries.retain(|key, _| wanted.contains(key));
        self.outbound.retain(|(peer, _), out| {
            out.object
                .is_none_or(|object| wanted.contains(&(peer.clone(), object)))
        });
        for (peer, object) in wanted {
            let key = (peer.clone(), object_transfer_id(&object));
            if self.outbound.contains_key(&key) || !self.peers.contains_key(&peer) {
                continue;
            }
            if self.outbound.len() >= MAX_OUTBOUND * 2 {
                break;
            }
            // One object per peer at a time keeps memory and fairness bounded.
            if self
                .outbound
                .iter()
                .any(|((other, _), out)| *other == peer && out.object.is_some())
            {
                continue;
            }
            let queued = (peer.clone(), object);
            let retry = self.retries.entry(queued).or_insert(Retry {
                attempts: 0,
                due: now,
                last: None,
            });
            if now < retry.due {
                continue;
            }
            let Some(total) = ObjectId::from_bytes(object.to_vec())
                .ok()
                .and_then(|id| host.length(&id))
                .filter(|total| *total > 0 && *total <= MAX_CONTAINER_BYTES as u64)
            else {
                continue;
            };
            let rto = self.rto(&peer);
            self.outbound.insert(
                key,
                Outbound::new(TransferClass::Object, Some(object), total as u32, now, rto),
            );
        }
    }

    /// Starts a reliable non-object transfer. It is attempted once; the
    /// outcome arrives as [`DeliveryEvent::Finished`].
    pub fn start(
        &mut self,
        peer: &str,
        class: TransferClass,
        bytes: Vec<u8>,
        now: u64,
    ) -> Result<TransferId, AccessError> {
        if class == TransferClass::Object || bytes.is_empty() || bytes.len() as u64 > class.limit()
        {
            return Err(AccessError::Invalid("invalid transfer body".into()));
        }
        if !self.peers.contains_key(peer) {
            return Err(AccessError::Transport("peer is not linked".into()));
        }
        if self.outbound.len() >= MAX_OUTBOUND * 4 {
            return Err(AccessError::Conflict);
        }
        self.counter += 1;
        let mut id = [0; 16];
        id[..8].copy_from_slice(&self.seed.to_be_bytes());
        id[8..].copy_from_slice(&self.counter.to_be_bytes());
        let mut out = Outbound::new(class, None, bytes.len() as u32, now, self.rto(peer));
        out.body = Some(bytes);
        self.outbound.insert((peer.to_owned(), id), out);
        Ok(id)
    }

    /// Samples round-trip times more often while streams depend on them.
    pub fn watch_paths(&mut self, now: u64) {
        for state in self.peers.values_mut() {
            state.ping_at = state.ping_at.min(now + PING_INTERVAL_MS / 2);
        }
    }

    /// Queues one unreliable stream frame.
    pub fn send_stream(&mut self, peer: &str, bytes: Vec<u8>) -> bool {
        if bytes.is_empty() || bytes.len() > MAX_ENVELOPE_BYTES - 5 || !self.is_linked(peer) {
            return false;
        }
        self.send(peer, &Envelope::Stream(bytes));
        true
    }

    /// Takes payloads to put on the wire.
    pub fn take_wire(&mut self) -> Vec<(String, Vec<u8>)> {
        core::mem::take(&mut self.wire)
    }

    /// Takes accumulated events.
    pub fn take_events(&mut self) -> Vec<DeliveryEvent> {
        self.events.drain(..).collect()
    }

    fn fail(&mut self, key: &Key, refusal: Refusal, now: u64) {
        let Some(out) = self.outbound.remove(key) else {
            return;
        };
        if let Some(object) = out.object {
            let retry = self
                .retries
                .entry((key.0.clone(), object))
                .or_insert(Retry {
                    attempts: 0,
                    due: now,
                    last: None,
                });
            retry.attempts = retry.attempts.saturating_add(1);
            retry.last = Some(refusal);
            retry.due = now + backoff_ms(retry.attempts, Some(refusal));
        } else {
            self.emit(DeliveryEvent::Finished {
                peer: key.0.clone(),
                id: key.1,
                failure: Some(refusal),
            });
        }
    }

    fn remember(&mut self, key: Key, reply: Envelope) {
        if self.finished.len() >= MAX_EVENTS {
            self.finished.pop_front();
        }
        self.finished.push_back((key, reply));
    }

    fn has_room(&self, peer: &str, total: u32) -> bool {
        let reserved: u64 = self
            .inbound
            .values()
            .map(|inbound| u64::from(inbound.total))
            .sum();
        self.inbound.len() < MAX_INBOUND
            && self.inbound.keys().filter(|(from, _)| from == peer).count() < MAX_INBOUND_PER_PEER
            && reserved + u64::from(total) <= MAX_INBOUND_BYTES
    }

    /// Processes one authenticated payload from `peer`.
    pub fn receive(&mut self, peer: &str, payload: &[u8], host: &mut dyn DeliveryHost, now: u64) {
        let Ok(envelope) = Envelope::decode(payload) else {
            return;
        };
        if let Some(state) = self.peers.get_mut(peer) {
            state.heard = Some(now);
        }
        let key = |id: TransferId| (peer.to_owned(), id);
        match envelope {
            Envelope::Ping(stamp) => self.send(peer, &Envelope::Pong(stamp)),
            Envelope::Pong(stamp) => {
                if let Some(state) = self.peers.get_mut(peer)
                    && stamp <= now
                {
                    let sample = now - stamp;
                    state.rtt_ms = Some(state.rtt_ms.map_or(sample, |old| (old * 3 + sample) / 4));
                }
            }
            Envelope::Offer { object, total } => {
                let id = object_transfer_id(&object);
                let Ok(object_id) = ObjectId::from_bytes(object.to_vec()) else {
                    return;
                };
                let reply = match host.offer(peer, &object_id, u64::from(total)) {
                    OfferDecision::Stored => Envelope::Receipt(object),
                    OfferDecision::Refuse(reason) => {
                        self.inbound.remove(&key(id));
                        Envelope::Refuse { id, reason }
                    }
                    OfferDecision::Accept => {
                        let known = self.inbound.get(&key(id)).is_some_and(|inbound| {
                            inbound.total == total && inbound.object == Some(object)
                        });
                        if !known {
                            self.inbound.remove(&key(id));
                        }
                        if known || self.has_room(peer, total) {
                            self.finished.retain(|(done, _)| *done != key(id));
                            let inbound = self.inbound.entry(key(id)).or_insert_with(|| Inbound {
                                class: TransferClass::Object,
                                object: Some(object),
                                total,
                                next: 0,
                                segments: BTreeMap::new(),
                                dirty: false,
                                touched: now,
                            });
                            inbound.touched = now;
                            inbound.dirty = inbound.next > 0 || !inbound.segments.is_empty();
                            Envelope::Accept(id)
                        } else {
                            Envelope::Refuse {
                                id,
                                reason: Refusal::Busy,
                            }
                        }
                    }
                };
                self.send(peer, &reply);
            }
            Envelope::Accept(id) => {
                let Some(out) = self.outbound.get_mut(&key(id)) else {
                    return;
                };
                let Some(object) = out.object else {
                    return;
                };
                if out.body.is_some() {
                    return;
                }
                let body = ObjectId::from_bytes(object.to_vec())
                    .ok()
                    .and_then(|object| host.load(&object))
                    .filter(|body| body.len() == out.total as usize);
                let Some(body) = body else {
                    self.fail(&key(id), Refusal::Unavailable, now);
                    return;
                };
                out.body = Some(body);
                out.progress_at = now;
                out.stalls = 0;
            }
            Envelope::Data {
                id,
                class,
                total,
                index,
                bytes,
            } => {
                let address = key(id);
                if !self.inbound.contains_key(&address) {
                    if let Some((_, reply)) =
                        self.finished.iter().find(|(done, _)| *done == address)
                    {
                        let reply = reply.clone();
                        // Answer a burst of late segments once.
                        let encoded = (peer.to_owned(), reply.encode());
                        if !self.wire.contains(&encoded) {
                            self.wire.push(encoded);
                        }
                        return;
                    }
                    if class == TransferClass::Object {
                        let encoded = (peer.to_owned(), Envelope::Unknown(id).encode());
                        if !self.wire.contains(&encoded) {
                            self.wire.push(encoded);
                        }
                        return;
                    }
                    let refusal = if !host.accept_other(peer, class, u64::from(total)) {
                        Some(Refusal::Denied)
                    } else if !self.has_room(peer, total) {
                        Some(Refusal::Busy)
                    } else {
                        None
                    };
                    if let Some(reason) = refusal {
                        let reply = Envelope::Refuse { id, reason };
                        self.send(peer, &reply);
                        self.remember(address, reply);
                        return;
                    }
                    self.inbound.insert(
                        address.clone(),
                        Inbound {
                            class,
                            object: None,
                            total,
                            next: 0,
                            segments: BTreeMap::new(),
                            dirty: false,
                            touched: now,
                        },
                    );
                }
                let Some(inbound) = self.inbound.get_mut(&address) else {
                    return;
                };
                if inbound.total != total || inbound.class != class {
                    return;
                }
                inbound.touched = now;
                inbound.dirty = true;
                inbound.segments.entry(index).or_insert(bytes);
                while inbound.segments.contains_key(&inbound.next) {
                    inbound.next += 1;
                }
                if inbound.next < segment_count(total) {
                    return;
                }
                let Some(done) = self.inbound.remove(&address) else {
                    return;
                };
                let body = done.bytes();
                let reply = match done.object {
                    Some(object) => {
                        let stored = ObjectId::from_bytes(object.to_vec())
                            .and_then(|object| host.commit(peer, &object, &body));
                        match stored {
                            Ok(()) => Envelope::Receipt(object),
                            Err(error) => Envelope::Refuse {
                                id,
                                reason: Refusal::from(&error),
                            },
                        }
                    }
                    None => {
                        self.emit(DeliveryEvent::Received {
                            peer: peer.to_owned(),
                            class,
                            bytes: body,
                        });
                        Envelope::Done(id)
                    }
                };
                self.send(peer, &reply);
                self.remember(address, reply);
            }
            Envelope::Ack { id, next, seen } => {
                let Some(out) = self.outbound.get_mut(&key(id)) else {
                    return;
                };
                let count = segment_count(out.total);
                if out.body.is_none() || next > count || next < out.base {
                    return;
                }
                let mut progressed = next > out.base;
                out.base = next;
                out.cursor = out.cursor.max(next);
                for bit in 0..WINDOW_SEGMENTS {
                    if seen[(bit / 8) as usize] & (1 << (bit % 8)) != 0 {
                        let index = next + 1 + bit;
                        if index < count {
                            progressed |= out.acked.insert(index);
                        }
                    }
                }
                let base = out.base;
                out.acked.retain(|index| *index > base);
                let acked = &out.acked;
                out.inflight
                    .retain(|index, _| *index >= base && !acked.contains(index));
                out.resend
                    .retain(|index| *index >= base && !acked.contains(index));
                // Several later arrivals mean this segment was lost.
                if let Some(&highest) = out.acked.last() {
                    let lost: Vec<u32> = out
                        .inflight
                        .range(..highest.saturating_sub(3))
                        .map(|(index, _)| *index)
                        .collect();
                    for index in lost {
                        out.inflight.remove(&index);
                        out.resend.insert(index);
                        out.window = (out.window * 7 / 8).max(8);
                    }
                }
                if progressed {
                    out.progress_at = now;
                    out.stalls = 0;
                    out.window = (out.window + 8).min(WINDOW_SEGMENTS);
                }
            }
            Envelope::Receipt(object) => {
                let address = key(object_transfer_id(&object));
                let queued = (peer.to_owned(), object);
                if !self.retries.contains_key(&queued) && !self.outbound.contains_key(&address) {
                    return;
                }
                let Ok(object_id) = ObjectId::from_bytes(object.to_vec()) else {
                    return;
                };
                if host.delivered(peer, &object_id).is_ok() {
                    self.outbound.remove(&address);
                    self.retries.remove(&queued);
                } else {
                    self.fail(&address, Refusal::Unavailable, now);
                }
            }
            Envelope::Done(id) => {
                if self
                    .outbound
                    .get(&key(id))
                    .is_some_and(|out| out.object.is_none())
                {
                    self.outbound.remove(&key(id));
                    self.emit(DeliveryEvent::Finished {
                        peer: peer.to_owned(),
                        id,
                        failure: None,
                    });
                }
            }
            Envelope::Refuse { id, reason } => self.fail(&key(id), reason, now),
            Envelope::Unknown(id) => {
                let rto = self.rto(peer);
                if let Some(out) = self.outbound.get_mut(&key(id))
                    && out.object.is_some()
                    && out.body.is_some()
                {
                    // Keep the stall count so a flapping receiver still ends.
                    let stalls = out.stalls + 1;
                    *out = Outbound::new(out.class, out.object, out.total, now, rto);
                    out.stalls = stalls;
                    if stalls > MAX_STALLED_ROUNDS {
                        self.fail(&key(id), Refusal::Unavailable, now);
                    }
                }
            }
            Envelope::Stream(bytes) => self.emit(DeliveryEvent::Stream {
                peer: peer.to_owned(),
                bytes,
            }),
        }
    }

    /// Advances timers and emits due acknowledgements and segments.
    pub fn poll(&mut self, now: u64) {
        let elapsed = now.saturating_sub(self.credit_at);
        let earned = elapsed * SEGMENTS_PER_SECOND / 1000;
        if earned > 0 {
            self.credit = (self.credit + earned).min(BURST_SEGMENTS);
            self.credit_at = now;
        }
        let mut pings = Vec::new();
        for (peer, state) in &mut self.peers {
            if now >= state.ping_at {
                let interval = if state.rtt_ms.is_some() {
                    PING_INTERVAL_MS * 5
                } else {
                    PING_INTERVAL_MS
                };
                state.ping_at = now + interval;
                pings.push(peer.clone());
            }
        }
        for peer in pings {
            self.send(&peer, &Envelope::Ping(now));
        }
        self.inbound
            .retain(|_, inbound| now.saturating_sub(inbound.touched) < INBOUND_IDLE_MS);
        for ((peer, id), inbound) in &mut self.inbound {
            if core::mem::take(&mut inbound.dirty) {
                self.wire.push((peer.clone(), inbound.ack(*id).encode()));
            }
        }
        let keys: Vec<Key> = self.outbound.keys().cloned().collect();
        for key in keys {
            if !self.advance(&key, now) {
                self.fail(&key, Refusal::Unavailable, now);
            }
        }
    }

    /// Returns false when the transfer has stalled for too long.
    fn advance(&mut self, key: &Key, now: u64) -> bool {
        let linked = self.peers.contains_key(&key.0);
        let rto = self.rto(&key.0);
        let credit = &mut self.credit;
        let wire = &mut self.wire;
        let Some(out) = self.outbound.get_mut(key) else {
            return true;
        };
        let mut put = |envelope: Envelope| wire.push((key.0.clone(), envelope.encode()));
        let Some(body) = out.body.as_ref() else {
            if now < out.probe_at {
                return true;
            }
            if out.stalls >= MAX_STALLED_ROUNDS {
                return false;
            }
            if linked && let Some(object) = out.object {
                put(Envelope::Offer {
                    object,
                    total: out.total,
                });
            }
            out.probe_at = now + (rto.max(300) << out.stalls.min(3)).min(MAX_RTO_MS);
            out.stalls += 1;
            return true;
        };
        let count = segment_count(out.total);
        if out.base >= count {
            return false;
        }
        // Each full timeout without progress counts as one round.
        let patience = (rto.max(300) * 2).min(MAX_RTO_MS * 2);
        while now.saturating_sub(out.progress_at) >= patience {
            out.progress_at += patience;
            out.stalls += 1;
            out.rto = (out.rto * 2).min(MAX_RTO_MS);
            out.window = (out.window / 2).max(8);
            if out.stalls >= MAX_STALLED_ROUNDS {
                return false;
            }
        }
        if out.stalls == 0 {
            out.rto = rto;
        }
        let expired: Vec<u32> = out
            .inflight
            .iter()
            .filter(|(_, sent)| now.saturating_sub(**sent) >= out.rto)
            .map(|(index, _)| *index)
            .collect();
        for index in expired {
            out.inflight.remove(&index);
            out.resend.insert(index);
        }
        if !linked {
            return true;
        }
        let limit = (out.base + out.window).min(count);
        let mut budget = *credit;
        let mut indices = Vec::new();
        while budget > 0
            && let Some(index) = out.resend.pop_first()
        {
            indices.push(index);
            budget -= 1;
        }
        while budget > 0 && out.cursor < limit {
            let index = out.cursor;
            out.cursor += 1;
            if !out.acked.contains(&index) && !out.inflight.contains_key(&index) {
                indices.push(index);
                budget -= 1;
            }
        }
        *credit = budget;
        for index in indices {
            let start = index as usize * SEGMENT_BYTES;
            let bytes = body[start..start + segment_len(out.total, index)].to_vec();
            out.inflight.insert(index, now);
            put(Envelope::Data {
                id: key.1,
                class: out.class,
                total: out.total,
                index,
                bytes,
            });
        }
        true
    }
}

/// Drives an engine with arbitrary envelopes for fuzzing.
pub(crate) fn fuzz(data: &[u8]) {
    struct Sink(bool);
    impl DeliveryHost for Sink {
        fn offer(&mut self, _: &str, _: &ObjectId, _: u64) -> OfferDecision {
            if self.0 {
                OfferDecision::Accept
            } else {
                OfferDecision::Stored
            }
        }
        fn commit(&mut self, _: &str, _: &ObjectId, _: &[u8]) -> Result<(), AccessError> {
            Err(AccessError::Denied)
        }
        fn load(&mut self, _: &ObjectId) -> Option<Vec<u8>> {
            Some(vec![0; 3000])
        }
        fn length(&mut self, _: &ObjectId) -> Option<u64> {
            Some(3000)
        }
        fn delivered(&mut self, _: &str, _: &ObjectId) -> Result<(), AccessError> {
            Ok(())
        }
    }
    let Ok(object) = ObjectId::from_bytes(vec![0; 48]) else {
        return;
    };
    let mut host = Sink(data.first().is_some_and(|byte| byte & 1 == 0));
    let mut engine = DeliveryEngine::new(0);
    engine.set_links(&BTreeMap::from([("p".to_owned(), 0)]), 0);
    engine.sync_outbox(&[("p".to_owned(), object)], &mut host, 0);
    drop(engine.start("p", TransferClass::Control, vec![1; 2000], 0));
    engine.receive("p", &Envelope::Accept([0; 16]).encode(), &mut host, 0);
    let mut rest = data;
    let mut now = 0;
    while let Some((length, tail)) = rest.split_first_chunk::<2>() {
        let length = usize::from(u16::from_be_bytes(*length)) % (MAX_ENVELOPE_BYTES + 1);
        let (frame, tail) = tail.split_at(length.min(tail.len()));
        let id = if frame.first().is_some_and(|byte| byte & 0x80 != 0) {
            [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1]
        } else {
            [0; 16]
        };
        let mut payload = vec![b'Q', b'L', b'A', b'2'];
        if let Some((kind, body)) = frame.split_first() {
            payload.push(kind & 0x0f);
            payload.extend_from_slice(&id);
            payload.extend_from_slice(body);
        }
        engine.receive("p", &payload, &mut host, now);
        now += 700;
        engine.poll(now);
        drop(engine.take_wire());
        rest = tail;
    }
}
