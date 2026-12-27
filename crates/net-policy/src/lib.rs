// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-policy`: signed, versioned deployment `PolicyBundle`s with restrict-only
//! merging, provenance/explain types, and constraint-class reference bundles.
//!
//! Policy bundles cover spectrum, residency, features, distribution, and locale
//! constraints. Cryptography is not a policy dimension: a bundle may only raise
//! `suite_floor`, never lower it. Every layer applied over a parent must be at
//! least as restrictive in every dimension.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    reason = "items are grouped by API role for readability; safety lints remain enabled"
)]

pub mod bundle;
pub mod error;
pub mod provenance;
pub mod signed;

pub use bundle::{
    DistributionPolicy, FeaturePolicy, LocalePolicy, MAX_DUTY_CYCLE_PERMILLE,
    POLICY_BUNDLE_VERSION, PolicyBundle, ResidencyPolicy, SpectrumPolicy,
};
pub use error::PolicyError;
pub use provenance::{
    EffectivePolicy, ExplainValue, PolicyLayer, PolicyProvenance, ProvenanceEntry,
};
pub use signed::{
    REFERENCE_CONSTRAINT_CLASSES, SignedPolicyBundle, reference_bundle, reference_bundle_json,
};
