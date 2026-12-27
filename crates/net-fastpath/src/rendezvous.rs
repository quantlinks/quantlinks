// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Relay rendezvous offers/answers and direct-versus-relay path selection.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use crate::auth::{FastPathError, SESSION_ID_BYTES};

/// Rendezvous wire magic.
const RENDEZVOUS_MAGIC: &[u8; 4] = b"QFP1";
/// Maximum direct socket candidates in one message.
pub const MAX_RENDEZVOUS_CANDIDATES: usize = 8;
/// Maximum reason text bytes.
pub const MAX_RENDEZVOUS_REASON_BYTES: usize = 256;
/// Default bounded lifetime of a rendezvous exchange in milliseconds.
pub const DEFAULT_RENDEZVOUS_TTL_MS: u64 = 60_000;
/// Maximum bounded lifetime of a rendezvous exchange in milliseconds.
pub const MAX_RENDEZVOUS_TTL_MS: u64 = 300_000;

/// Returns whether `address` is an acceptable direct-candidate or relay
/// address under the low-risk rendezvous policy.
///
/// Rejects unspecified, multicast, broadcast, reserved, link-local, and
/// port-zero addresses. Loopback is rejected unless `allow_loopback` is set
/// for an explicitly loopback-bound local exchange.
#[must_use]
pub fn candidate_addr_is_allowed(address: SocketAddr, allow_loopback: bool) -> bool {
    if address.port() == 0 {
        return false;
    }
    let ip = address.ip();
    let family_allowed = match ip {
        IpAddr::V4(ip) => {
            if ip.is_unspecified()
                || ip.is_multicast()
                || ip.is_broadcast()
                || ip.is_documentation()
                || ip.is_link_local()
            {
                return false;
            }
            let first = ip.octets().first().copied().unwrap_or(0);
            first != 0 && first < 240
        }
        IpAddr::V6(ip) => {
            if ip.is_unspecified() || ip.is_multicast() || ip.is_unicast_link_local() {
                return false;
            }
            let segments = ip.segments();
            if let [0x2001, 0x0db8, ..] = segments {
                return false;
            }
            let first = segments.first().copied().unwrap_or(0);
            first != 0 || ip.is_loopback()
        }
    };
    family_allowed && (!ip.is_loopback() || allow_loopback)
}

/// Filters a candidate list to allowed addresses, preserving order and
/// removing duplicates.
#[must_use]
pub fn sanitize_candidates(candidates: &[SocketAddr], allow_loopback: bool) -> Vec<SocketAddr> {
    let mut sanitized = Vec::new();
    for candidate in candidates {
        if candidate_addr_is_allowed(*candidate, allow_loopback) && !sanitized.contains(candidate) {
            sanitized.push(*candidate);
        }
    }
    sanitized
}

/// Rendezvous message kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RendezvousKind {
    /// Initiator publishes direct candidates and optional relay.
    Offer,
    /// Responder answers with its candidates and selected relay.
    Answer,
    /// Relay confirms allocated forwarding addresses.
    RelayAllocated,
    /// Session was refused or expired.
    Error,
}

impl RendezvousKind {
    const fn to_u8(self) -> u8 {
        match self {
            Self::Offer => 1,
            Self::Answer => 2,
            Self::RelayAllocated => 3,
            Self::Error => 4,
        }
    }

    const fn from_u8(tag: u8) -> Result<Self, FastPathError> {
        match tag {
            1 => Ok(Self::Offer),
            2 => Ok(Self::Answer),
            3 => Ok(Self::RelayAllocated),
            4 => Ok(Self::Error),
            _ => Err(FastPathError::InvalidEncoding("unknown rendezvous kind")),
        }
    }
}

/// Relay rendezvous message exchanged by peers through a relay/coordinator.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendezvousMessage {
    /// Session identifier shared by both peers.
    pub session: [u8; SESSION_ID_BYTES],
    /// Message kind.
    pub kind: RendezvousKind,
    /// Observed or local direct UDP candidates.
    pub direct_candidates: Vec<SocketAddr>,
    /// Relay forwarding address, or the relay coordinator endpoint.
    pub relay: Option<SocketAddr>,
    /// Bounded diagnostic reason, primarily for errors.
    pub reason: String,
}

impl RendezvousMessage {
    /// Creates a validated rendezvous message.
    ///
    /// # Errors
    ///
    /// Returns a limit error for too many candidates or an over-long reason.
    pub fn new(
        session: [u8; SESSION_ID_BYTES],
        kind: RendezvousKind,
        direct_candidates: Vec<SocketAddr>,
        relay: Option<SocketAddr>,
        reason: &str,
    ) -> Result<Self, FastPathError> {
        if direct_candidates.len() > MAX_RENDEZVOUS_CANDIDATES {
            return Err(FastPathError::InvalidEncoding("too many candidates"));
        }
        if direct_candidates
            .iter()
            .any(|candidate| !candidate_addr_is_allowed(*candidate, true))
        {
            return Err(FastPathError::InvalidEncoding("invalid direct candidate"));
        }
        if relay.is_some_and(|address| !candidate_addr_is_allowed(address, true)) {
            return Err(FastPathError::InvalidEncoding("invalid relay address"));
        }
        if reason.len() > MAX_RENDEZVOUS_REASON_BYTES || reason.chars().any(char::is_control) {
            return Err(FastPathError::InvalidEncoding("invalid rendezvous reason"));
        }
        Ok(Self {
            session,
            kind,
            direct_candidates,
            relay,
            reason: reason.to_string(),
        })
    }

    /// Encodes the message canonically.
    ///
    /// # Errors
    ///
    /// Returns a limit or encoding error for invalid fields.
    pub fn encode(&self) -> Result<Vec<u8>, FastPathError> {
        let _validated = Self::new(
            self.session,
            self.kind,
            self.direct_candidates.clone(),
            self.relay,
            &self.reason,
        )?;
        let count = u8::try_from(self.direct_candidates.len())
            .map_err(|_| FastPathError::InvalidEncoding("candidate count"))?;
        let reason = self.reason.as_bytes();
        let reason_len = u16::try_from(reason.len())
            .map_err(|_| FastPathError::InvalidEncoding("reason length"))?;
        let mut out = Vec::new();
        out.extend_from_slice(RENDEZVOUS_MAGIC);
        out.push(self.kind.to_u8());
        out.extend_from_slice(&self.session);
        out.push(count);
        for candidate in &self.direct_candidates {
            encode_socket(&mut out, *candidate);
        }
        match self.relay {
            Some(address) => {
                out.push(1);
                encode_socket(&mut out, address);
            }
            None => out.push(0),
        }
        out.extend_from_slice(&reason_len.to_be_bytes());
        out.extend_from_slice(reason);
        Ok(out)
    }

    /// Decodes a rendezvous message strictly.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error for truncated or malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, FastPathError> {
        let magic = bytes
            .get(..4)
            .ok_or(FastPathError::InvalidEncoding("truncated rendezvous magic"))?;
        if magic != RENDEZVOUS_MAGIC {
            return Err(FastPathError::InvalidEncoding("invalid rendezvous magic"));
        }
        let kind = RendezvousKind::from_u8(
            *bytes
                .get(4)
                .ok_or(FastPathError::InvalidEncoding("missing rendezvous kind"))?,
        )?;
        let session: [u8; SESSION_ID_BYTES] = bytes
            .get(5..21)
            .ok_or(FastPathError::InvalidEncoding("missing session id"))?
            .try_into()
            .map_err(|_| FastPathError::InvalidEncoding("truncated session id"))?;
        let candidate_count = usize::from(
            *bytes
                .get(21)
                .ok_or(FastPathError::InvalidEncoding("missing candidate count"))?,
        );
        if candidate_count > MAX_RENDEZVOUS_CANDIDATES {
            return Err(FastPathError::InvalidEncoding("too many candidates"));
        }
        let mut offset = 22_usize;
        let mut direct_candidates = Vec::with_capacity(candidate_count);
        for _ in 0..candidate_count {
            let (address, used) = decode_socket(bytes, offset)?;
            offset = offset.saturating_add(used);
            direct_candidates.push(address);
        }
        let relay_flag = *bytes
            .get(offset)
            .ok_or(FastPathError::InvalidEncoding("missing relay flag"))?;
        offset = offset.saturating_add(1);
        let relay = match relay_flag {
            0 => None,
            1 => {
                let (address, used) = decode_socket(bytes, offset)?;
                offset = offset.saturating_add(used);
                Some(address)
            }
            _ => return Err(FastPathError::InvalidEncoding("invalid relay flag")),
        };
        let reason_len_bytes: [u8; 2] = bytes
            .get(offset..offset.saturating_add(2))
            .ok_or(FastPathError::InvalidEncoding("missing reason length"))?
            .try_into()
            .map_err(|_| FastPathError::InvalidEncoding("truncated reason length"))?;
        offset = offset.saturating_add(2);
        let reason_len = usize::from(u16::from_be_bytes(reason_len_bytes));
        if reason_len > MAX_RENDEZVOUS_REASON_BYTES {
            return Err(FastPathError::InvalidEncoding("reason too long"));
        }
        let reason_bytes = bytes.get(offset..offset.saturating_add(reason_len)).ok_or(
            FastPathError::InvalidEncoding("truncated rendezvous reason"),
        )?;
        if offset.saturating_add(reason_len) != bytes.len() {
            return Err(FastPathError::InvalidEncoding("trailing rendezvous bytes"));
        }
        let reason = core::str::from_utf8(reason_bytes)
            .map_err(|_| FastPathError::InvalidEncoding("reason is not utf-8"))?
            .to_string();
        Self::new(session, kind, direct_candidates, relay, &reason)
    }
}

fn encode_socket(out: &mut Vec<u8>, address: SocketAddr) {
    match address.ip() {
        IpAddr::V4(ip) => {
            out.push(4);
            out.extend_from_slice(&address.port().to_be_bytes());
            out.extend_from_slice(&ip.octets());
        }
        IpAddr::V6(ip) => {
            out.push(6);
            out.extend_from_slice(&address.port().to_be_bytes());
            out.extend_from_slice(&ip.octets());
        }
    }
}

fn decode_socket(bytes: &[u8], offset: usize) -> Result<(SocketAddr, usize), FastPathError> {
    let family = *bytes
        .get(offset)
        .ok_or(FastPathError::InvalidEncoding("missing address family"))?;
    let port_bytes: [u8; 2] = bytes
        .get(offset.saturating_add(1)..offset.saturating_add(3))
        .ok_or(FastPathError::InvalidEncoding("missing address port"))?
        .try_into()
        .map_err(|_| FastPathError::InvalidEncoding("truncated address port"))?;
    let port = u16::from_be_bytes(port_bytes);
    match family {
        4 => {
            let octets: [u8; 4] = bytes
                .get(offset.saturating_add(3)..offset.saturating_add(7))
                .ok_or(FastPathError::InvalidEncoding("missing ipv4 address"))?
                .try_into()
                .map_err(|_| FastPathError::InvalidEncoding("truncated ipv4 address"))?;
            Ok((SocketAddr::new(IpAddr::V4(Ipv4Addr::from(octets)), port), 7))
        }
        6 => {
            let octets: [u8; 16] = bytes
                .get(offset.saturating_add(3)..offset.saturating_add(19))
                .ok_or(FastPathError::InvalidEncoding("missing ipv6 address"))?
                .try_into()
                .map_err(|_| FastPathError::InvalidEncoding("truncated ipv6 address"))?;
            Ok((
                SocketAddr::new(IpAddr::V6(Ipv6Addr::from(octets)), port),
                19,
            ))
        }
        _ => Err(FastPathError::InvalidEncoding("unknown address family")),
    }
}

/// Bounded direct-versus-relay rendezvous state machine for one fast-path
/// session. The daemon uses it to track peer candidates, relay allocation, and
/// direct confirmation before selecting a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RendezvousExchange {
    /// Session identifier shared by both peers.
    pub session: [u8; SESSION_ID_BYTES],
    /// Local direct UDP candidates advertised in an offer.
    pub local_candidates: Vec<SocketAddr>,
    /// Local or coordinator relay address.
    pub relay: Option<SocketAddr>,
    /// Peer direct candidates learned from an offer or answer.
    pub peer_candidates: Vec<SocketAddr>,
    /// Peer relay address learned from an offer or answer.
    pub peer_relay: Option<SocketAddr>,
    /// Whether a direct punch was confirmed.
    pub direct_confirmed: bool,
    /// Whether a relay path is allocated/available.
    pub relay_available: bool,
    /// Whether the exchange was refused or expired.
    pub failed: bool,
    /// Monotonic deadline in milliseconds; `u64::MAX` means no deadline.
    pub expires_at_ms: u64,
    /// Last timestamp observed by a timed state transition.
    last_now_ms: u64,
}

impl RendezvousExchange {
    /// Creates a rendezvous exchange for one session without a deadline.
    ///
    /// # Errors
    ///
    /// Returns a limit or validation error for too many or unsafe candidates.
    pub fn new(
        session: [u8; SESSION_ID_BYTES],
        local_candidates: Vec<SocketAddr>,
        relay: Option<SocketAddr>,
    ) -> Result<Self, FastPathError> {
        if local_candidates.len() > MAX_RENDEZVOUS_CANDIDATES {
            return Err(FastPathError::InvalidEncoding("too many candidates"));
        }
        if local_candidates
            .iter()
            .any(|candidate| !candidate_addr_is_allowed(*candidate, true))
        {
            return Err(FastPathError::InvalidEncoding("invalid local candidate"));
        }
        if relay.is_some_and(|address| !candidate_addr_is_allowed(address, true)) {
            return Err(FastPathError::InvalidEncoding("invalid relay address"));
        }
        let mut deduped = Vec::new();
        for candidate in local_candidates {
            if !deduped.contains(&candidate) {
                deduped.push(candidate);
            }
        }
        Ok(Self {
            session,
            local_candidates: deduped,
            relay,
            peer_candidates: Vec::new(),
            peer_relay: None,
            direct_confirmed: false,
            relay_available: false,
            failed: false,
            expires_at_ms: u64::MAX,
            last_now_ms: 0,
        })
    }

    /// Creates a bounded rendezvous exchange with a TTL clamped to the
    /// documented maximum.
    ///
    /// # Errors
    ///
    /// Returns a limit or validation error for too many or unsafe candidates.
    pub fn new_with_expiry(
        session: [u8; SESSION_ID_BYTES],
        local_candidates: Vec<SocketAddr>,
        relay: Option<SocketAddr>,
        now_ms: u64,
        ttl_ms: u64,
    ) -> Result<Self, FastPathError> {
        let mut exchange = Self::new(session, local_candidates, relay)?;
        let bounded_ttl = ttl_ms.clamp(1, MAX_RENDEZVOUS_TTL_MS);
        exchange.expires_at_ms = now_ms.saturating_add(bounded_ttl);
        exchange.last_now_ms = now_ms;
        Ok(exchange)
    }

    /// Returns whether the exchange has reached its deadline.
    #[must_use]
    pub const fn is_expired(&self, now_ms: u64) -> bool {
        self.expires_at_ms != u64::MAX && now_ms >= self.expires_at_ms
    }

    /// Marks the exchange failed and clears pending addresses when expired.
    /// Returns `true` if the exchange is expired.
    pub fn expire_if_due(&mut self, now_ms: u64) -> bool {
        self.last_now_ms = now_ms;
        if !self.is_expired(now_ms) {
            return false;
        }
        self.failed = true;
        self.direct_confirmed = false;
        self.relay_available = false;
        self.local_candidates.clear();
        self.peer_candidates.clear();
        self.peer_relay = None;
        true
    }

    /// Builds the initiator offer message carrying local candidates and relay.
    ///
    /// # Errors
    ///
    /// Returns an encoding/limit error for invalid candidates or relay text.
    pub fn offer(&self) -> Result<RendezvousMessage, FastPathError> {
        RendezvousMessage::new(
            self.session,
            RendezvousKind::Offer,
            self.local_candidates.clone(),
            self.relay,
            "",
        )
    }

    /// Handles one rendezvous message with an explicit timestamp and loopback
    /// policy for peer-supplied addresses.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error for a session mismatch, malformed
    /// message, or unsafe peer candidate/relay address.
    pub fn handle_at(
        &mut self,
        message: &RendezvousMessage,
        now_ms: u64,
        allow_loopback: bool,
    ) -> Result<FastPathPath, FastPathError> {
        self.last_now_ms = now_ms;
        if self.expire_if_due(now_ms) {
            return Ok(self.selected_path());
        }
        if message.session != self.session {
            return Err(FastPathError::InvalidEncoding(
                "rendezvous session mismatch",
            ));
        }
        if message
            .direct_candidates
            .iter()
            .any(|candidate| !candidate_addr_is_allowed(*candidate, allow_loopback))
        {
            return Err(FastPathError::InvalidEncoding("unsafe peer candidate"));
        }
        if message
            .relay
            .is_some_and(|address| !candidate_addr_is_allowed(address, allow_loopback))
        {
            return Err(FastPathError::InvalidEncoding("unsafe peer relay"));
        }
        let peer_candidates = sanitize_candidates(&message.direct_candidates, allow_loopback);
        match message.kind {
            RendezvousKind::Offer | RendezvousKind::Answer => {
                self.peer_candidates = peer_candidates;
                self.peer_relay = message.relay;
            }
            RendezvousKind::RelayAllocated => {
                self.peer_relay = message.relay;
                self.relay_available = message.relay.is_some();
            }
            RendezvousKind::Error => {
                self.failed = true;
                self.direct_confirmed = false;
                self.relay_available = false;
                self.peer_candidates.clear();
                self.peer_relay = None;
            }
        }
        Ok(self.selected_path())
    }

    /// Records a confirmed direct candidate and returns whether it matched a
    /// peer candidate.
    pub fn confirm_direct(&mut self, candidate: SocketAddr) -> bool {
        if self.expire_if_due(self.last_now_ms) || self.failed {
            return false;
        }
        if self.peer_candidates.contains(&candidate) {
            self.direct_confirmed = true;
            true
        } else {
            false
        }
    }

    /// Returns the selected path preferring confirmed direct over relay.
    #[must_use]
    pub const fn selected_path(&self) -> FastPathPath {
        if self.failed {
            FastPathPath::Unavailable
        } else {
            choose_fast_path(self.direct_confirmed, self.relay_available)
        }
    }
}

/// Selected high-speed path for a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastPathPath {
    /// Direct QUIC over a punched/observed UDP candidate.
    Direct,
    /// Encrypted QUIC forwarded through a relay.
    Relay,
    /// No path is currently available.
    Unavailable,
}

/// Selects a fast path, preferring a confirmed direct path and falling back to
/// an available encrypted relay.
#[must_use]
pub const fn choose_fast_path(direct_confirmed: bool, relay_available: bool) -> FastPathPath {
    if direct_confirmed {
        FastPathPath::Direct
    } else if relay_available {
        FastPathPath::Relay
    } else {
        FastPathPath::Unavailable
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "rendezvous tests use fixed socket fixtures and bounded encodings"
    )]

    use super::*;

    #[test]
    fn rendezvous_round_trips_candidates_and_relay() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let relay = SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), 4433);
        let message = RendezvousMessage::new(
            [7; 16],
            RendezvousKind::Answer,
            vec![local],
            Some(relay),
            "punch",
        )
        .unwrap();
        let bytes = message.encode().unwrap();
        assert_eq!(RendezvousMessage::decode(&bytes).unwrap(), message);
        let mut trailing = bytes;
        trailing.push(0);
        assert!(RendezvousMessage::decode(&trailing).is_err());
    }

    #[test]
    fn chooses_direct_first_then_relay() {
        assert_eq!(choose_fast_path(true, true), FastPathPath::Direct);
        assert_eq!(choose_fast_path(false, true), FastPathPath::Relay);
        assert_eq!(choose_fast_path(false, false), FastPathPath::Unavailable);
    }

    #[test]
    fn rejects_invalid_magic_and_candidate_count() {
        let mut bytes = RendezvousMessage::new([1; 16], RendezvousKind::Offer, vec![], None, "")
            .unwrap()
            .encode()
            .unwrap();
        bytes[0] = b'X';
        assert!(RendezvousMessage::decode(&bytes).is_err());
        let mut too_many = RendezvousMessage::new([1; 16], RendezvousKind::Offer, vec![], None, "")
            .unwrap()
            .encode()
            .unwrap();
        too_many[21] = 9;
        assert!(RendezvousMessage::decode(&too_many).is_err());
    }
    #[test]
    fn rendezvous_exchange_prefers_confirmed_direct_then_relay() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 6)), 4444);
        let relay = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)), 4433);
        let mut exchange = RendezvousExchange::new([7; 16], vec![local], Some(relay)).unwrap();
        let offer = exchange.offer().unwrap();
        assert_eq!(offer.kind, RendezvousKind::Offer);
        assert_eq!(exchange.selected_path(), FastPathPath::Unavailable);
        let answer =
            RendezvousMessage::new([7; 16], RendezvousKind::Answer, vec![peer], Some(relay), "")
                .unwrap();
        assert_eq!(
            exchange.handle_at(&answer, 0, false).unwrap(),
            FastPathPath::Unavailable
        );
        assert!(!exchange.confirm_direct(local));
        assert_eq!(exchange.selected_path(), FastPathPath::Unavailable);
        assert!(exchange.confirm_direct(peer));
        assert_eq!(exchange.selected_path(), FastPathPath::Direct);
        let allocated = RendezvousMessage::new(
            [7; 16],
            RendezvousKind::RelayAllocated,
            vec![],
            Some(relay),
            "",
        )
        .unwrap();
        assert_eq!(
            exchange.handle_at(&allocated, 0, false).unwrap(),
            FastPathPath::Direct
        );
        assert!(exchange.relay_available);
        let error =
            RendezvousMessage::new([7; 16], RendezvousKind::Error, vec![], None, "nope").unwrap();
        assert_eq!(
            exchange.handle_at(&error, 0, false).unwrap(),
            FastPathPath::Unavailable
        );
        let wrong =
            RendezvousMessage::new([8; 16], RendezvousKind::Answer, vec![], None, "").unwrap();
        assert!(exchange.handle_at(&wrong, 0, false).is_err());
    }

    #[test]
    fn relay_fallback_requires_allocation() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 6)), 4444);
        let relay = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 7)), 4433);
        let mut exchange = RendezvousExchange::new([7; 16], vec![local], Some(relay)).unwrap();
        let answer =
            RendezvousMessage::new([7; 16], RendezvousKind::Answer, vec![peer], None, "").unwrap();
        assert_eq!(
            exchange.handle_at(&answer, 0, false).unwrap(),
            FastPathPath::Unavailable
        );
        let allocated = RendezvousMessage::new(
            [7; 16],
            RendezvousKind::RelayAllocated,
            vec![],
            Some(relay),
            "",
        )
        .unwrap();
        assert_eq!(
            exchange.handle_at(&allocated, 0, false).unwrap(),
            FastPathPath::Relay
        );
        assert!(!exchange.direct_confirmed);
        assert!(exchange.relay_available);
    }

    #[test]
    fn rejects_unsafe_candidates_and_enforces_loopback_policy() {
        let unicast = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4444);
        let multicast = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(224, 0, 0, 1)), 4444);
        let broadcast = SocketAddr::new(IpAddr::V4(Ipv4Addr::BROADCAST), 4444);
        let unspecified = SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), 4444);
        let zero_port = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 0);
        let documentation = "192.0.2.5:4444".parse::<SocketAddr>().unwrap();
        let v4_link_local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(169, 254, 1, 1)), 4444);
        let v6_link_local = "[fe80::1]:4444".parse::<SocketAddr>().unwrap();
        for candidate in [
            multicast,
            broadcast,
            unspecified,
            zero_port,
            documentation,
            v4_link_local,
            v6_link_local,
        ] {
            assert!(!candidate_addr_is_allowed(candidate, true));
            assert!(RendezvousExchange::new([1; 16], vec![candidate], None).is_err());
            assert!(
                RendezvousMessage::new([1; 16], RendezvousKind::Offer, vec![candidate], None, "")
                    .is_err()
            );
        }
        assert!(candidate_addr_is_allowed(unicast, false));
        assert!(!candidate_addr_is_allowed(loopback, false));
        assert!(candidate_addr_is_allowed(loopback, true));
        let deduped = RendezvousExchange::new([2; 16], vec![unicast, unicast], None).unwrap();
        assert_eq!(deduped.local_candidates, vec![unicast]);

        let mut exchange = RendezvousExchange::new([3; 16], vec![unicast], None).unwrap();
        let loopback_answer =
            RendezvousMessage::new([3; 16], RendezvousKind::Answer, vec![loopback], None, "")
                .unwrap();
        assert!(exchange.handle_at(&loopback_answer, 0, false).is_err());
        assert_eq!(
            exchange.handle_at(&loopback_answer, 0, true).unwrap(),
            FastPathPath::Unavailable
        );
        assert!(exchange.peer_candidates.contains(&loopback));
    }

    #[test]
    fn expires_bounded_exchange_and_clears_addresses() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 6)), 4444);
        let mut exchange = RendezvousExchange::new_with_expiry(
            [4; 16],
            vec![local],
            None,
            1_000,
            MAX_RENDEZVOUS_TTL_MS.saturating_add(5_000),
        )
        .unwrap();
        assert_eq!(
            exchange.expires_at_ms,
            1_000_u64.saturating_add(MAX_RENDEZVOUS_TTL_MS)
        );
        let answer =
            RendezvousMessage::new([4; 16], RendezvousKind::Answer, vec![peer], None, "").unwrap();
        assert_eq!(
            exchange
                .handle_at(&answer, exchange.expires_at_ms.saturating_sub(1), true)
                .unwrap(),
            FastPathPath::Unavailable
        );
        assert!(exchange.confirm_direct(peer));
        assert_eq!(exchange.selected_path(), FastPathPath::Direct);
        assert!(exchange.expire_if_due(exchange.expires_at_ms));
        assert!(exchange.failed);
        assert_eq!(exchange.selected_path(), FastPathPath::Unavailable);
        assert_eq!(exchange.local_candidates.len(), 0);
        assert_eq!(exchange.peer_candidates.len(), 0);
        assert!(!exchange.confirm_direct(peer));
    }

    #[test]
    fn confirm_direct_expires_timed_out_exchange() {
        let local = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 4444);
        let peer = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 6)), 4444);
        let mut exchange =
            RendezvousExchange::new_with_expiry([5; 16], vec![local], None, 1_000, 50).unwrap();
        let answer =
            RendezvousMessage::new([5; 16], RendezvousKind::Answer, vec![peer], None, "").unwrap();
        assert_eq!(
            exchange.handle_at(&answer, 1_049, false).unwrap(),
            FastPathPath::Unavailable
        );
        exchange.last_now_ms = exchange.expires_at_ms;
        assert!(!exchange.confirm_direct(peer));
        assert!(exchange.failed);
        assert!(!exchange.direct_confirmed);
        assert_eq!(exchange.selected_path(), FastPathPath::Unavailable);
    }
}
