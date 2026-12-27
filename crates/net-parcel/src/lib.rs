// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-parcel`: durable E0 custody queue storage backed by redb.
//!
//! Stores custody records with TTL/priority scheduling, persists per-source
//! sequence vectors, stores sneakernet bundles, performs GC/quota accounting,
//! and uses single write transactions per operation for crash-safe semantics.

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

pub mod error;
pub mod store;

pub use error::ParcelError;
pub use store::{
    Accounting, CustodyRecord, DurableCustodyStore, GcReport, ParcelStoreConfig,
    decode_custody_record, encode_custody_record,
};
