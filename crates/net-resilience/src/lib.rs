// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-resilience`: sans-io link adaptation, FEC/erasure preferences,
//! NACK-only ARQ, make-before-break path change queueing, and resilience mode
//! policies for best effort, contact-aware, and deep-space paths.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod arq;
pub mod erasure;
pub mod error;
pub mod fec;
pub mod link;
pub mod mode;
pub mod path;

pub use arq::{NackMessage, NackOnlyArq, NackRange, RetransmissionPolicy};
pub use erasure::{
    ErasureTransferReport, decode_erasure_symbols, encode_erasure_symbols, simulate_contact_erasure,
};
pub use error::ResilienceError;
pub use fec::{FecDecision, FecPolicy, FecPreference, ResilienceFecHook};
pub use link::{
    CodingRate, LinkAdapter, LinkObservation, LinkPolicy, LinkProfile, NoopTxPowerHook,
    TxPowerPolicyHook,
};
pub use mode::{
    PathCharacteristics, ResilienceMode, ResilienceModePolicy, ResilienceReport, select_and_report,
    select_resilience_mode,
};
pub use path::{MakeBeforeBreakQueue, PathChangePhase};
