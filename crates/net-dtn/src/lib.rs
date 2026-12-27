// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-dtn`: sans-io delay-tolerant networking for quantlinks.
//!
//! Signed versioned contact plans with provenance and DSN/LunaNet import,
//! BPv7/LTP-informed bundle metadata and custody transfer, earliest-delivery
//! routing, deep-space profile invariants, partition authority (leases,
//! offline revocation epochs, large replay windows), and virtual-time contact
//! simulation with blackout/BER/clock skew.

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

pub mod bundle;
pub mod contact;
pub mod cross_envelope;
pub mod error;
pub mod simulator;
pub mod time;

pub use bundle::{
    BUNDLE_ID_LEN, Bundle, BundleId, BundlePriority, CustodyLedger, CustodyReceipt,
    DeepSpaceProfile, LargeReplayWindow, MAX_BUNDLE_PAYLOAD, MOON_BER_PPM, MOON_BLACKOUT_DAYS,
    MOON_CONTACT_HOURS_MAX, MOON_CONTACT_HOURS_MIN, MOON_DOWN_MAX_BPS, MOON_DOWN_MIN_BPS,
    MOON_RTT_MS, MOON_UP_MAX_BPS, MOON_UP_MIN_BPS, PartitionAuthority, RouteDecision,
    route_earliest,
};
pub use contact::{
    CONTACT_PLAN_VERSION, Contact, ContactDeviation, ContactPlan, ObservedContact, PlanProvenance,
    ReconciliationConfig, ReconciliationReport, import_dsn_lunanet_contacts,
    import_dsn_lunanet_plan, reconcile_contact_plan,
};
pub use cross_envelope::{
    ContactWindow, CrossEnvelopeNetwork, DeliveryReport, E0_MAX_PARCEL_PAYLOAD_BYTES,
    E0Reassembler, EnvelopeLink, EnvelopeMessage, EnvelopeNode, FRAGMENT_HEADER_BYTES,
    MessageDeliveryStatus, ReassembledMessage, StoreForwardLimits, TransportMode, TransportPlan,
    fragment_message_for_e0, fragment_message_id, plan_transport,
};
pub use error::DtnError;
pub use simulator::{
    BundleDelivery, DeliveryStatus, SimulationConfig, SimulationReport, simulate_contact_plan,
};
pub use time::{MissionClock, TaiTime, UtcTime};
