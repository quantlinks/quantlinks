// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-air`: sans-io airtime ledger, regulatory profiles, CSMA/LBT,
//! fragmentation, energy metrics, audit semantics, and virtual-time airtime
//! simulation for quantlinks.
//!
//! The crate is deterministic and free of ambient I/O, filesystem, network,
//! environment, and clock reads. Regulatory profiles are sourced from
//! `PolicyBundle` spectrum data with no hardcoded country tables or branches.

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

pub mod audit;
pub mod csma;
pub mod error;
pub mod fragment;
pub mod ledger;
pub mod regulatory;
pub mod simulator;
pub mod types;

pub use audit::{AirController, AuditEvent, TransmitQueue};
pub use csma::{LbtConfig, LbtController, LbtDecision, LbtState};
pub use error::AirError;
pub use fragment::{
    FRAGMENT_HEADER_LEN, FecHook, Fragment, FragmentReassembler, MAX_FRAGMENT_PAYLOAD,
    MAX_FRAGMENTS, MAX_REASSEMBLED_BYTES, PassthroughFec, fragment_payload,
};
pub use ledger::{
    AirtimeLedger, AirtimeModel, DEFAULT_DUTY_WINDOW_MS, DEFAULT_MAX_FRAME_BYTES, EnergyMetrics,
    EnergyModel, InMemoryLedgerPersistence, LedgerConfig, LedgerPersistence, LedgerRecord,
    LedgerSnapshot, MAX_SNAPSHOT_RECORDS,
};
pub use regulatory::RegulatoryProfile;
pub use simulator::{
    AirBudgetBaseline, AirDutyCycleHook, AirSimulationReport, FEASIBILITY_OBJECT_BYTES,
    MIN_FIVE_BPS_100KIB_MS, MIN_LINK_RATE_BPS, check_airtime_gate, simulate_airtime_gate,
};
pub use types::{AirNodeId, InterfaceId, LedgerKey, TransmitPlan, TransmitRequest, TxReceipt};
