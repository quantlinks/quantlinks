// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Sans-io VPN groups: signed membership history, authority rules, and the
//! per-packet data plane. Callers supply time, randomness, and transport.

#![allow(
    clippy::pedantic,
    clippy::nursery,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::as_conversions,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::shadow_same,
    reason = "group protocol code indexes only fixed-size headers checked on entry and counts within explicit bounds"
)]

mod codec;
mod event;
mod exercise;
mod log;
mod packet;
mod state;
mod tunnel;

use core::fmt;

pub use codec::{EventId, Id};
pub use event::{
    BATCH_BYTES, Event, EventBody, MAX_BATCH_BYTES, MAX_BATCH_EVENTS, MAX_BODY, MAX_EVENT,
    SignedConsent, decode_batch, decode_sync_batch, encode_batch,
};
pub use exercise::exercise;
pub use log::{Batch, GroupLog, Head, Inserted, MAX_ANCHORS, MAX_EVENTS};
pub use packet::{
    IPV6_HEADER, OVERLAY_PREFIX, Packet, Route, TUNNEL_MTU, is_global, is_overlay_space,
    overlay_address, overlay_prefix, parse_packet, udp_packet,
};
pub use state::{
    Action, Consent, Gateway, GroupState, MAX_GATEWAYS, MAX_INVITE_MS, MAX_MEMBERS, MAX_NAME,
    MAX_ROUTES, Member, Policy, Role, Transfer, check_name,
};
pub use tunnel::{
    ALIVE_MS, Counters, DEAD_MS, Due, FRAGMENT, Forwarding, Frame, HEADER, Hello, LinkView,
    MAX_DATAGRAM, Mode, RETRY_MS, Reassembler, Tunnel, fragment, session_id,
};

/// Why a group operation or packet was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GroupError {
    /// Bytes could not be decoded.
    Malformed(&'static str),
    /// The request does not fit the current state.
    Invalid(&'static str),
    /// The actor lacks authority.
    Denied(&'static str),
    /// A size or count bound was reached.
    Limit(&'static str),
    /// A signature did not verify.
    BadSignature,
    /// The preceding event is not known yet.
    UnknownParent,
    /// The message belongs to another epoch.
    StaleEpoch,
    /// The cryptographic backend failed.
    Crypto,
}

impl fmt::Display for GroupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(why) | Self::Invalid(why) | Self::Denied(why) | Self::Limit(why) => {
                f.write_str(why)
            }
            Self::BadSignature => f.write_str("signature verification failed"),
            Self::UnknownParent => f.write_str("earlier group history is missing"),
            Self::StaleEpoch => f.write_str("stale group epoch"),
            Self::Crypto => f.write_str("cryptographic operation failed"),
        }
    }
}

impl core::error::Error for GroupError {}
