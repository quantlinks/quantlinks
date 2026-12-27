// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-envelope`: operating envelopes, hard cutoffs, wire-cost budgets,
//! transcript pinning, and intent presets.
//!
//! Envelopes are selected per path (`select_path_envelope`). Impossible
//! operations are rejected by `enforce_cutoff` rather than silently degraded,
//! negotiated envelope/suite parameters are pinned into a
//! `NegotiatedTranscript`, and wire-cost budgets are compared against
//! `budgets/baseline.json` in CI.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    reason = "items are grouped by API role for readability; safety lints remain enabled"
)]

pub mod budgets;
pub mod envelope;
pub mod error;
pub mod presets;
pub mod transcript;

pub use budgets::{CostScope, WireCost, baseline_costs, check_budgets, parse_baseline};
pub use envelope::{
    Envelope, EnvelopeSpec, HardCutoff, PathProfile, enforce_cutoff, enforce_path_cutoff,
    select_path_envelope,
};
pub use error::EnvelopeError;
pub use presets::{IntentPreset, MediaMode, PresetRequest, RoutingProfile};
pub use transcript::{NegotiatedTranscript, SecurityState, TranscriptPolicy};
