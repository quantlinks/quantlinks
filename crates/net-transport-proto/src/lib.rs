// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-transport-proto`: deterministic sans-io session engine on top of
//! `noq-proto`.
//!
//! The crate separates six application planes by ALPN, pins envelope/suite/
//! version parameters into a downgrade-checked transcript, binds control-plane
//! pq-ucan invocations to the TLS exporter and path, enforces 0-RTT guards for
//! idempotent blob ranges only, handles resumption/migration capability
//! re-evaluation, and emits deterministic qlog-style events. OS socket I/O and
//! tun devices live in `net-transport-io`/`net-vpn`.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role for readability; safety lints remain enabled"
)]

extern crate alloc;

pub mod alpn;
pub mod auth;
pub mod config;
pub mod control;
pub mod error;
pub mod qlog;
pub mod session;

pub use alpn::Plane;
pub use auth::{AuthPolicy, BoundCapability, SessionAuthMode};
pub use config::{CongestionAlgorithm, SessionConfig, TransportTuning};
pub use control::{ControlFrame, negotiate_versions};
pub use error::TransportError;
pub use qlog::QlogEvent;
pub use session::{
    ANTI_AMPLIFICATION_FACTOR, HandshakePlan, PQ_AUTH_MATERIAL_BYTES, PathId, ResumptionTicket,
    SessionEngine, SessionPhase, ZeroRttOperation,
};

#[cfg(kani)]
mod kani_proofs {
    include!("../kani/control.rs");
}
