// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sans-io data plane of one group: sessions, fragmentation, replay
//! protection, and per-packet authorization.

use alloc::collections::BTreeMap;
use core::net::Ipv6Addr;

use serde::{Deserialize, Serialize};

use super::GroupError;
use super::codec::{EventId, Id};
use super::packet::{Packet, Route, TUNNEL_MTU, is_global, overlay_prefix, parse_packet};
use super::state::GroupState;

/// Largest datagram the carrier accepts.
pub const MAX_DATAGRAM: usize = 1200;
const VERSION: u8 = 1;
const KIND_DATA: u8 = 1;
const KIND_ALIVE: u8 = 2;
/// Bytes before the fragment payload.
pub const HEADER: usize = 1 + 1 + 16 + 8 + 8 + 1 + 2;
/// Payload bytes in one fragment.
pub const FRAGMENT: usize = 1024;
/// Silence before a keepalive is sent.
pub const ALIVE_MS: u64 = 5_000;
/// Silence before a session is dropped.
pub const DEAD_MS: u64 = 20_000;
/// Delay before an unanswered handshake is repeated.
pub const RETRY_MS: u64 = 3_000;
const REASSEMBLY_MS: u64 = 2_000;
const MAX_PARTIAL: usize = 16;

/// Which traffic beyond the overlay this node sends through gateways.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    /// Only traffic between members.
    #[default]
    Overlay,
    /// Also the prefixes gateways advertise.
    Split,
    /// All global traffic through one exit gateway.
    Full,
}

/// Local forwarding choices.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Forwarding {
    /// Selected mode.
    pub mode: Mode,
    /// Chosen exit gateway in full mode.
    pub exit: Option<Id>,
    /// Whether this node forwards for others as a gateway.
    pub serve: bool,
}

/// Handshake message carried on the reliable channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    /// Group.
    pub network: Id,
    /// Epoch number.
    pub epoch: u64,
    /// Event that began the epoch.
    pub epoch_id: EventId,
    /// Sender's fresh value.
    pub fresh: Id,
    /// Receiver's fresh value, once known.
    pub echo: Option<Id>,
}

/// Parsed datagram header.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frame<'a> {
    /// Whether this is a keepalive.
    pub alive: bool,
    /// Session identifier.
    pub session: Id,
    /// Epoch the sender used.
    pub epoch: u64,
    /// Per-session packet counter.
    pub counter: u64,
    /// Fragment index.
    pub index: u8,
    /// Length of the whole packet.
    pub total: usize,
    /// Fragment bytes.
    pub payload: &'a [u8],
}

impl<'a> Frame<'a> {
    /// Parses and bounds-checks one datagram.
    pub fn parse(bytes: &'a [u8]) -> Result<Self, GroupError> {
        let bad = GroupError::Malformed("bad tunnel datagram");
        if bytes.len() < HEADER || bytes.len() > MAX_DATAGRAM || bytes[0] != VERSION {
            return Err(bad);
        }
        let mut session = [0; 16];
        session.copy_from_slice(&bytes[2..18]);
        let word = |at: usize| {
            let mut raw = [0; 8];
            raw.copy_from_slice(&bytes[at..at + 8]);
            u64::from_be_bytes(raw)
        };
        let frame = Self {
            alive: bytes[1] == KIND_ALIVE,
            session: Id::from_bytes(session),
            epoch: word(18),
            counter: word(26),
            index: bytes[34],
            total: usize::from(u16::from_be_bytes([bytes[35], bytes[36]])),
            payload: &bytes[HEADER..],
        };
        match bytes[1] {
            KIND_ALIVE if frame.total == 0 && frame.index == 0 && frame.payload.is_empty() => {
                Ok(frame)
            }
            KIND_DATA if frame.total > 0 && frame.total <= TUNNEL_MTU => {
                let start = usize::from(frame.index) * FRAGMENT;
                if start >= frame.total || frame.payload.len() != FRAGMENT.min(frame.total - start)
                {
                    return Err(bad);
                }
                Ok(frame)
            }
            _ => Err(bad),
        }
    }

    /// Encodes the datagram.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(HEADER + self.payload.len());
        out.push(VERSION);
        out.push(if self.alive { KIND_ALIVE } else { KIND_DATA });
        out.extend_from_slice(self.session.as_bytes());
        out.extend_from_slice(&self.epoch.to_be_bytes());
        out.extend_from_slice(&self.counter.to_be_bytes());
        out.push(self.index);
        out.extend_from_slice(&u16::try_from(self.total).unwrap_or(0).to_be_bytes());
        out.extend_from_slice(self.payload);
        out
    }
}

/// Splits one packet into datagrams.
pub fn fragment(
    session: Id,
    epoch: u64,
    counter: u64,
    packet: &[u8],
) -> Result<Vec<Vec<u8>>, GroupError> {
    if packet.is_empty() || packet.len() > TUNNEL_MTU {
        return Err(GroupError::Malformed("packet size out of range"));
    }
    Ok(packet
        .chunks(FRAGMENT)
        .zip(0_u8..)
        .map(|(payload, index)| {
            Frame {
                alive: false,
                session,
                epoch,
                counter,
                index,
                total: packet.len(),
                payload,
            }
            .encode()
        })
        .collect())
}

/// Sliding window over the last 64 counters.
#[derive(Debug, Clone, Default)]
struct Window {
    top: Option<u64>,
    seen: u64,
}

impl Window {
    fn accept(&mut self, counter: u64) -> bool {
        let Some(top) = self.top else {
            self.top = Some(counter);
            self.seen = 1;
            return true;
        };
        if counter > top {
            let shift = counter - top;
            self.seen = if shift >= 64 {
                1
            } else {
                (self.seen << shift) | 1
            };
            self.top = Some(counter);
            return true;
        }
        let back = top - counter;
        if back >= 64 || self.seen & (1 << back) != 0 {
            return false;
        }
        self.seen |= 1 << back;
        true
    }
}

#[derive(Debug, Clone)]
struct Partial {
    since: u64,
    total: usize,
    parts: [Option<Vec<u8>>; 2],
}

/// Bounded reassembly of fragmented packets for one session.
#[derive(Debug, Clone, Default)]
pub struct Reassembler {
    window: Window,
    partial: BTreeMap<u64, Partial>,
}

impl Reassembler {
    /// Accepts one frame and returns a completed packet once.
    pub fn push(&mut self, frame: &Frame<'_>, now: u64) -> Result<Option<Vec<u8>>, GroupError> {
        if frame.alive {
            return if self.window.accept(frame.counter) {
                Ok(None)
            } else {
                Err(GroupError::Denied("replayed datagram"))
            };
        }
        if frame.total <= FRAGMENT {
            return if self.window.accept(frame.counter) {
                Ok(Some(frame.payload.to_vec()))
            } else {
                Err(GroupError::Denied("replayed datagram"))
            };
        }
        if !self.window.clone().accept(frame.counter) {
            return Err(GroupError::Denied("replayed datagram"));
        }
        self.partial
            .retain(|_, partial| now.saturating_sub(partial.since) < REASSEMBLY_MS);
        if !self.partial.contains_key(&frame.counter) && self.partial.len() >= MAX_PARTIAL {
            self.partial.pop_first();
        }
        let partial = self.partial.entry(frame.counter).or_insert(Partial {
            since: now,
            total: frame.total,
            parts: [None, None],
        });
        if partial.total != frame.total {
            self.partial.remove(&frame.counter);
            return Err(GroupError::Malformed("fragments disagree"));
        }
        let slot = partial
            .parts
            .get_mut(usize::from(frame.index))
            .ok_or(GroupError::Malformed("bad fragment"))?;
        *slot = Some(frame.payload.to_vec());
        if let [Some(first), Some(second)] = &partial.parts {
            let whole = [first.as_slice(), second.as_slice()].concat();
            self.partial.remove(&frame.counter);
            self.window.accept(frame.counter);
            return Ok(Some(whole));
        }
        Ok(None)
    }
}

/// Traffic counters of one session or tunnel.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Counters {
    /// Packets sent.
    pub sent_packets: u64,
    /// Bytes sent.
    pub sent_bytes: u64,
    /// Packets received.
    pub received_packets: u64,
    /// Bytes received.
    pub received_bytes: u64,
    /// Packets refused or undeliverable.
    pub dropped: u64,
}

#[derive(Debug, Clone)]
struct Link {
    mine: Id,
    theirs: Option<Id>,
    session: Option<Id>,
    tried: u64,
    heard: u64,
    spoke: u64,
    counter: u64,
    inbound: Reassembler,
    counters: Counters,
}

/// Observable state of one peer link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LinkView {
    /// Remote member.
    pub peer: Id,
    /// Session identifier once established.
    pub session: Option<Id>,
    /// Epoch the link is bound to.
    pub epoch: u64,
    /// Traffic on this link.
    pub counters: Counters,
}

/// Derives the session identifier both ends agree on.
pub fn session_id(
    network: Id,
    epoch_id: EventId,
    a: (Id, Id),
    b: (Id, Id),
) -> Result<Id, GroupError> {
    let (low, high) = if a.0 < b.0 { (a, b) } else { (b, a) };
    Id::digest(&[
        b"quantlinks.vpn.session.v1\0",
        network.as_bytes(),
        epoch_id.as_bytes(),
        low.0.as_bytes(),
        low.1.as_bytes(),
        high.0.as_bytes(),
        high.1.as_bytes(),
    ])
}

/// Output of [`Tunnel::tick`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Due {
    /// Handshakes to send.
    pub hellos: Vec<(Id, Hello)>,
    /// Keepalive datagrams to send.
    pub datagrams: Vec<(Id, Vec<u8>)>,
    /// Peers whose session timed out.
    pub expired: Vec<Id>,
}

/// Data plane of one group on one node.
#[derive(Debug, Clone)]
pub struct Tunnel {
    me: Id,
    address: Ipv6Addr,
    state: GroupState,
    by_address: BTreeMap<Ipv6Addr, Id>,
    forwarding: Forwarding,
    links: BTreeMap<Id, Link>,
    counters: Counters,
}

impl Tunnel {
    /// Opens the data plane for `me`.
    pub fn new(state: &GroupState, me: Id, forwarding: Forwarding) -> Result<Self, GroupError> {
        let address = state.may_connect(me)?.address;
        let mut tunnel = Self {
            me,
            address,
            state: state.clone(),
            by_address: BTreeMap::new(),
            forwarding,
            links: BTreeMap::new(),
            counters: Counters::default(),
        };
        tunnel.index();
        Ok(tunnel)
    }

    fn index(&mut self) {
        self.by_address = self
            .state
            .members
            .iter()
            .map(|(id, member)| (member.address, *id))
            .collect();
    }

    /// Adopts newer group state. An epoch change closes every session.
    /// Returns the peers whose sessions closed, or an error when this node
    /// may no longer be connected.
    pub fn update(&mut self, state: &GroupState) -> Result<Vec<Id>, GroupError> {
        if state.network != self.state.network {
            return Err(GroupError::Invalid("state of another group"));
        }
        let moved = state.epoch != self.state.epoch || state.epoch_id != self.state.epoch_id;
        self.address = state.may_connect(self.me)?.address;
        self.state = state.clone();
        self.index();
        let closed: Vec<Id> = self
            .links
            .keys()
            .copied()
            .filter(|peer| moved || self.state.may_connect(*peer).is_err())
            .collect();
        for peer in &closed {
            self.links.remove(peer);
        }
        Ok(closed)
    }

    /// Local overlay address.
    #[must_use]
    pub const fn address(&self) -> Ipv6Addr {
        self.address
    }

    /// Epoch in force.
    #[must_use]
    pub const fn epoch(&self) -> u64 {
        self.state.epoch
    }

    /// Local forwarding choices.
    #[must_use]
    pub const fn forwarding(&self) -> Forwarding {
        self.forwarding
    }

    /// Changes local forwarding choices.
    pub const fn set_forwarding(&mut self, forwarding: Forwarding) {
        self.forwarding = forwarding;
    }

    /// Totals for this tunnel.
    #[must_use]
    pub const fn counters(&self) -> Counters {
        self.counters
    }

    /// Current links.
    #[must_use]
    pub fn links(&self) -> Vec<LinkView> {
        self.links
            .iter()
            .map(|(peer, link)| LinkView {
                peer: *peer,
                session: link.session,
                epoch: self.state.epoch,
                counters: link.counters,
            })
            .collect()
    }

    /// Whether an established session with `peer` exists.
    #[must_use]
    pub fn is_live(&self, peer: Id) -> bool {
        self.links
            .get(&peer)
            .is_some_and(|link| link.session.is_some())
    }

    /// Members this node could hold sessions with.
    #[must_use]
    pub fn candidates(&self) -> Vec<Id> {
        self.state
            .members
            .keys()
            .copied()
            .filter(|peer| *peer != self.me && self.state.may_connect(*peer).is_ok())
            .collect()
    }

    /// Gateways this node's forwarding depends on.
    #[must_use]
    pub fn gateways(&self) -> Vec<Id> {
        self.state
            .policy
            .gateways
            .iter()
            .filter(|gateway| gateway.member != self.me)
            .filter(|gateway| match self.forwarding.mode {
                Mode::Overlay => false,
                Mode::Split => !gateway.routes.is_empty(),
                Mode::Full => gateway.exit && self.forwarding.exit == Some(gateway.member),
            })
            .map(|gateway| gateway.member)
            .collect()
    }

    /// Split routes and whether each one's gateway is live.
    #[must_use]
    pub fn routes(&self) -> Vec<(Route, bool)> {
        if self.forwarding.mode != Mode::Split {
            return Vec::new();
        }
        self.state
            .policy
            .gateways
            .iter()
            .filter(|gateway| gateway.member != self.me)
            .flat_map(|gateway| {
                let live = self.is_live(gateway.member);
                gateway.routes.iter().map(move |route| (*route, live))
            })
            .collect()
    }

    /// Whether every gateway in use has a live session.
    #[must_use]
    pub fn gateways_live(&self) -> bool {
        let gateways = self.gateways();
        !gateways.is_empty() && gateways.iter().all(|gateway| self.is_live(*gateway))
    }

    /// Closes the link with `peer`. Returns whether one existed.
    pub fn close(&mut self, peer: Id) -> bool {
        self.links.remove(&peer).is_some()
    }

    fn hello(&self, link: &Link) -> Hello {
        Hello {
            network: self.state.network,
            epoch: self.state.epoch,
            epoch_id: self.state.epoch_id,
            fresh: link.mine,
            echo: link.theirs,
        }
    }

    fn fresh_link(mine: Id, now: u64) -> Link {
        Link {
            mine,
            theirs: None,
            session: None,
            tried: now,
            heard: now,
            spoke: now,
            counter: 0,
            inbound: Reassembler::default(),
            counters: Counters::default(),
        }
    }

    fn check_peer(&self, peer: Id) -> Result<Ipv6Addr, GroupError> {
        if peer == self.me {
            return Err(GroupError::Invalid("cannot connect to this node"));
        }
        self.state.may_connect(self.me)?;
        Ok(self.state.may_connect(peer)?.address)
    }

    /// Handles a handshake from `peer`. `fresh` is used if a new link starts.
    /// Returns the reply to send, if any.
    pub fn on_hello(
        &mut self,
        peer: Id,
        hello: &Hello,
        fresh: Id,
        now: u64,
    ) -> Result<Option<Hello>, GroupError> {
        if hello.network != self.state.network {
            return Err(GroupError::Invalid("handshake for another group"));
        }
        self.check_peer(peer)?;
        if hello.epoch != self.state.epoch || hello.epoch_id != self.state.epoch_id {
            return Err(GroupError::StaleEpoch);
        }
        let mut link = match self.links.remove(&peer) {
            Some(link) if link.theirs.is_none_or(|known| known == hello.fresh) => link,
            Some(mut link) if link.session.is_none() && hello.echo == Some(link.mine) => {
                link.theirs = None;
                link
            }
            // A different value from a known peer means it restarted.
            _ => Self::fresh_link(fresh, now),
        };
        if hello.echo.is_some_and(|echo| echo != link.mine) {
            // The peer answered an attempt this side abandoned.
            link.theirs = Some(hello.fresh);
            link.tried = now;
            let reply = Hello {
                echo: None,
                ..self.hello(&link)
            };
            self.links.insert(peer, link);
            return Ok(Some(reply));
        }
        let learned = link.theirs.is_none();
        link.theirs = Some(hello.fresh);
        link.heard = now;
        if hello.echo.is_some() && link.session.is_none() {
            link.session = Some(session_id(
                self.state.network,
                self.state.epoch_id,
                (self.me, link.mine),
                (peer, hello.fresh),
            )?);
            link.spoke = now;
        }
        let reply = (learned || hello.echo.is_none()).then(|| {
            link.tried = now;
            self.hello(&link)
        });
        self.links.insert(peer, link);
        Ok(reply)
    }

    /// Starts and retries handshakes with `reachable` peers, emits
    /// keepalives, and drops silent sessions.
    pub fn tick(
        &mut self,
        now: u64,
        reachable: &[Id],
        mut fresh: impl FnMut() -> Option<Id>,
    ) -> Due {
        let mut due = Due::default();
        let stale: Vec<Id> = self
            .links
            .iter()
            .filter(|(peer, link)| {
                !reachable.contains(peer)
                    || (link.theirs.is_some() && now.saturating_sub(link.heard) >= DEAD_MS)
            })
            .map(|(peer, _)| *peer)
            .collect();
        for peer in stale {
            if self
                .links
                .remove(&peer)
                .is_some_and(|l| l.session.is_some())
            {
                due.expired.push(peer);
            }
        }
        for peer in reachable {
            if self.check_peer(*peer).is_err() {
                continue;
            }
            if !self.links.contains_key(peer) {
                let Some(mine) = fresh() else { continue };
                let link = Self::fresh_link(mine, now);
                due.hellos.push((*peer, self.hello(&link)));
                self.links.insert(*peer, link);
                continue;
            }
            let (network, epoch, epoch_id) =
                (self.state.network, self.state.epoch, self.state.epoch_id);
            let Some(link) = self.links.get_mut(peer) else {
                continue;
            };
            match link.session {
                None if now.saturating_sub(link.tried) >= RETRY_MS => {
                    link.tried = now;
                    due.hellos.push((
                        *peer,
                        Hello {
                            network,
                            epoch,
                            epoch_id,
                            fresh: link.mine,
                            echo: link.theirs,
                        },
                    ));
                }
                Some(session) if now.saturating_sub(link.spoke) >= ALIVE_MS => {
                    link.spoke = now;
                    let frame = Frame {
                        alive: true,
                        session,
                        epoch,
                        counter: link.counter,
                        index: 0,
                        total: 0,
                        payload: &[],
                    };
                    link.counter += 1;
                    due.datagrams.push((*peer, frame.encode()));
                }
                _ => {}
            }
        }
        due
    }

    fn in_overlay(&self, address: Ipv6Addr) -> bool {
        address.octets()[..8] == overlay_prefix(self.state.network).octets()[..8]
    }

    /// Whether `gateway` may carry traffic for `address` under the policy.
    fn carries(&self, gateway: Id, address: Ipv6Addr) -> bool {
        !self.in_overlay(address)
            && self.state.policy.gateway(gateway).is_some_and(|entry| {
                (entry.exit && is_global(address))
                    || entry.routes.iter().any(|route| route.contains(address))
            })
    }

    /// Gateway this node chose for `address`.
    fn chosen(&self, address: Ipv6Addr) -> Option<Id> {
        if self.in_overlay(address) {
            return None;
        }
        self.state
            .policy
            .gateways
            .iter()
            .filter(|gateway| gateway.member != self.me)
            .find(|gateway| match self.forwarding.mode {
                Mode::Overlay => false,
                Mode::Split => gateway.routes.iter().any(|route| route.contains(address)),
                Mode::Full => {
                    gateway.exit
                        && self.forwarding.exit == Some(gateway.member)
                        && is_global(address)
                }
            })
            .map(|gateway| gateway.member)
    }

    fn route_out(&self, packet: &Packet) -> Result<Id, GroupError> {
        let target = self.by_address.get(&packet.destination).copied();
        if packet.source == self.address {
            return target
                .or_else(|| self.chosen(packet.destination))
                .ok_or(GroupError::Denied("no route to destination"));
        }
        if self.forwarding.serve && self.carries(self.me, packet.source) {
            return target.ok_or(GroupError::Denied("no route to destination"));
        }
        Err(GroupError::Denied("source address is not allowed"))
    }

    fn check_in(&self, peer: Id, from: Ipv6Addr, packet: &Packet) -> Result<(), GroupError> {
        let source_ok = packet.source == from || self.chosen(packet.source) == Some(peer);
        if !source_ok {
            return Err(GroupError::Denied("source address is not allowed"));
        }
        let destination_ok = packet.destination == self.address
            || (self.forwarding.serve
                && packet.source == from
                && self.carries(self.me, packet.destination));
        if !destination_ok {
            return Err(GroupError::Denied("destination address is not allowed"));
        }
        Ok(())
    }

    /// Turns a packet read from the local device into datagrams for one peer.
    pub fn outbound(&mut self, bytes: &[u8], now: u64) -> Result<(Id, Vec<Vec<u8>>), GroupError> {
        let result = self.try_outbound(bytes, now);
        match &result {
            Ok(_) => {
                self.counters.sent_packets += 1;
                self.counters.sent_bytes += bytes.len() as u64;
            }
            Err(_) => self.counters.dropped += 1,
        }
        result
    }

    fn try_outbound(&mut self, bytes: &[u8], now: u64) -> Result<(Id, Vec<Vec<u8>>), GroupError> {
        let packet = parse_packet(bytes)?;
        let peer = self.route_out(&packet)?;
        self.check_peer(peer)?;
        let epoch = self.state.epoch;
        let link = self
            .links
            .get_mut(&peer)
            .ok_or(GroupError::Denied("no session with that member"))?;
        let session = link
            .session
            .ok_or(GroupError::Denied("no session with that member"))?;
        let frames = fragment(session, epoch, link.counter, bytes)?;
        link.counter += 1;
        link.spoke = now;
        link.counters.sent_packets += 1;
        link.counters.sent_bytes += bytes.len() as u64;
        Ok((peer, frames))
    }

    /// Handles a datagram from `peer` and returns a packet for the device.
    pub fn inbound(
        &mut self,
        peer: Id,
        bytes: &[u8],
        now: u64,
    ) -> Result<Option<Vec<u8>>, GroupError> {
        let result = self.try_inbound(peer, bytes, now);
        match &result {
            Ok(Some(packet)) => {
                self.counters.received_packets += 1;
                self.counters.received_bytes += packet.len() as u64;
            }
            Ok(None) => {}
            Err(_) => self.counters.dropped += 1,
        }
        result
    }

    fn try_inbound(
        &mut self,
        peer: Id,
        bytes: &[u8],
        now: u64,
    ) -> Result<Option<Vec<u8>>, GroupError> {
        let frame = Frame::parse(bytes)?;
        let from = self.check_peer(peer)?;
        if frame.epoch != self.state.epoch {
            return Err(GroupError::StaleEpoch);
        }
        let (network, epoch_id, me) = (self.state.network, self.state.epoch_id, self.me);
        let link = self
            .links
            .get_mut(&peer)
            .ok_or(GroupError::Denied("no session with that member"))?;
        if link.session.is_none()
            && let Some(theirs) = link.theirs
        {
            // The peer finished the handshake and its reply is still in flight.
            let expected = session_id(network, epoch_id, (me, link.mine), (peer, theirs))?;
            if expected == frame.session {
                link.session = Some(expected);
                link.spoke = now;
            }
        }
        if link.session != Some(frame.session) {
            return Err(GroupError::Denied("datagram for another session"));
        }
        let whole = link.inbound.push(&frame, now)?;
        link.heard = now;
        let Some(whole) = whole else {
            return Ok(None);
        };
        let packet = parse_packet(&whole)?;
        self.check_in(peer, from, &packet)?;
        if let Some(link) = self.links.get_mut(&peer) {
            link.counters.received_packets += 1;
            link.counters.received_bytes += whole.len() as u64;
        }
        Ok(Some(whole))
    }

    /// Whether `frame` could belong to this tunnel's link with `peer`.
    #[must_use]
    pub fn owns(&self, peer: Id, frame: &Frame<'_>) -> bool {
        self.links
            .get(&peer)
            .is_some_and(|link| match (link.session, link.theirs) {
                (Some(session), _) => session == frame.session,
                (None, Some(theirs)) => {
                    session_id(
                        self.state.network,
                        self.state.epoch_id,
                        (self.me, link.mine),
                        (peer, theirs),
                    ) == Ok(frame.session)
                }
                (None, None) => false,
            })
    }
}
