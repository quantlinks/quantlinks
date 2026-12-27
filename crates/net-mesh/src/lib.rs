// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-mesh`: identity-addressed mesh packets, a bounded path table, and
//! sans-io forwarding decisions.
//!
//! The mesh layer is independent of the radio or IP interface carrying it.
//! Packets carry source and destination endpoint identifiers derived from
//! identity keys, a hop limit, a per-source sequence for duplicate suppression,
//! and an opaque payload. Announcements install next-hop paths; data and link
//! payloads are forwarded only along installed paths, while path requests may
//! be flooded when no route is known. Interface policy, airtime enforcement,
//! retransmission, and payload encryption remain in the layers around this
//! crate.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    clippy::module_name_repetitions,
    clippy::multiple_crate_versions,
    reason = "mesh wire types are intentionally exhaustive for protocol matching; helpers are grouped by API role"
)]

extern crate alloc;

pub mod address;
pub mod error;
pub mod link;
pub mod packet;
pub mod path;
pub mod router;

pub use address::{EndpointId, InterfaceId};
pub use error::MeshError;
pub use link::{
    LINK_HANDSHAKE_CHUNK_BYTES, LINK_NONCE_BYTES, LINK_PROTOCOL_VERSION, LinkAccept,
    LinkChunkAssembler, LinkError, LinkHandshakeKind, LinkHello, LinkSession, MAX_LINK_DATA_BYTES,
    MAX_LINK_FRAMES, MAX_LINK_HANDSHAKE_BYTES, MAX_LINK_HANDSHAKE_CHUNKS, PendingInitiator,
    ResponderAccepted, accept_hello, chunk_handshake,
};
pub use packet::{MAX_MESH_HOP_LIMIT, MAX_MESH_PAYLOAD_BYTES, MeshPacket, PacketKind};
pub use path::{PathEntry, PathTable, RouteMetric};
pub use router::{DropReason, MeshRouter, RouteAction};
