// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-fastpath`: authenticated QUIC fast paths, relay rendezvous messages,
//! and direct-versus-relay path selection.
//!
//! The crate provides the peer-to-peer high-speed path building blocks that sit
//! on top of `net-transport-io`:
//!
//! - bounded rendezvous offers/answers carrying validated direct candidates
//!   and a relay fallback; rendezvous messages are unauthenticated until the
//!   QUIC ML-DSA-87 handshake completes;
//! - ML-DSA-87 mutual authentication over a QUIC bidirection stream before the
//!   connection is exposed to applications;
//! - path selection that prefers direct candidates and falls back to the
//!   encrypted relay path.
//!
//! The relay sees only QUIC ciphertext. Applications then use QUIC streams for
//! reliable data and QUIC datagrams for VPN/media traffic.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::module_name_repetitions,
    clippy::multiple_crate_versions,
    clippy::shadow_reuse,
    clippy::trivially_copy_pass_by_ref,
    reason = "fast-path wire types are explicit for protocol matching; helpers are grouped by API role"
)]

extern crate alloc;

pub mod auth;
pub mod live;
pub mod rendezvous;
pub mod tun;

pub use auth::{
    AUTH_DOMAIN, AuthTranscript, CHANNEL_BINDING_BYTES, CHANNEL_BINDING_LABEL, FastPathError,
    SessionId, sign_transcript, verify_transcript,
};
pub use live::{
    AuthHandshake, accept_authenticated, dial_authenticated, read_authenticated_datagram,
    read_authenticated_datagram_bytes, send_authenticated_datagram,
    send_authenticated_datagram_bytes,
};
pub use rendezvous::{
    DEFAULT_RENDEZVOUS_TTL_MS, FastPathPath, MAX_RENDEZVOUS_TTL_MS, RendezvousExchange,
    RendezvousKind, RendezvousMessage, candidate_addr_is_allowed, choose_fast_path,
    sanitize_candidates,
};
pub use tun::{
    FastPathTunBridge, FastPathTunStats, MAX_FASTPATH_DATAGRAM_BYTES, MIN_FASTPATH_TUN_MTU,
};
