// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-constrained`: sans-io E0 constrained-plane core for quantlinks.
//!
//! The crate is deterministic and free of ambient I/O, filesystem, network,
//! environment, and clock reads. It implements E0 parcel framing (24-byte
//! overhead and 6-byte SCHC header), off-air ML-KEM/ML-DSA ceremony
//! import/export, a symmetric HKDF ratchet with AES-256-GCM per-parcel
//! protection, DODAG/Trickle topology and PoW-gated path requests, parcel
//! custody queues with quotas/rate limits/sneakernet bundles, RaptorQ-style
//! fountain symbols, and a virtual-time multi-hop simulator.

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

pub mod address;
pub mod ceremony;
pub mod custody;
pub mod dodag;
pub mod error;
pub mod frame;
pub mod parcel;
pub mod ratchet;
pub mod simulation;
pub mod wire;

pub use address::{
    DagNodeId, Handle, HandleBinding, HandleRotation, NODE_ID_LEN, ParcelAddress, SERVICE_ID_LEN,
    SHORT_HANDLE_LEN, ServiceId,
};
pub use ceremony::{
    CeremonyBundle, CeremonyIdentityDocument, accept_offline_ceremony, finish_offline_ceremony,
    start_offline_ceremony,
};
pub use custody::{CustodyConfig, CustodyEntry, CustodyQueue, SneakernetBundle};
pub use dodag::{
    DEFAULT_PATH_CACHE_TTL_MS, DioMessage, DiscoveryMechanism, Dodag, DodagStats, LinkMetric,
    MAX_POW_ATTEMPTS, PathRequest, PathResponse, TrickleAction, TrickleConfig, TrickleTimer,
    ensure_constrained_discovery,
};
pub use error::ConstrainedError;
pub use frame::{
    E0_MAX_MTU, E0_MAX_PAYLOAD, E0_METADATA_HEADER_LEN, E0_MIN_MTU, E0_PARCEL_OVERHEAD, E0_TAG_LEN,
    E0_VERSION, FLAG_ACK_REQUESTED, FLAG_CUSTODY, FLAG_MORE, FLAG_RESERVED_MASK, FrameType,
    ParcelFrame, ParcelHeader, RATCHET_COUNTER_LEN, SCHC_HEADER_LEN, SCHC_PARCEL_OVERHEAD,
    SchcHeader, SchcParcelFrame,
};
pub use parcel::{
    FOUNTAIN_SYMBOL_ID_LEN, FountainDecoder, FountainEncoder, FountainSymbol,
    MAX_FOUNTAIN_SOURCE_SYMBOLS, MAX_FOUNTAIN_SYMBOL_LEN, MAX_PARCEL_PAYLOAD, MESSAGE_ID_LEN,
    MIN_FOUNTAIN_SYMBOL_LEN, MessageDedupe, MessageId, Parcel, ParcelEnvelope, ParcelPriority,
    SEQUENCE_WINDOW_BITS, SequenceVector, SequenceWindow,
};
pub use ratchet::{
    DEFAULT_REKEY_INTERVAL, DefaultE0Crypto, E0SymmetricCrypto, MAX_REKEY_INTERVAL, Ratchet,
    frame_aad,
};
pub use simulation::{
    AlwaysAllowDutyCycle, DutyCycleBudget, DutyCycleHook, MAX_CONTROL_BYTES_PER_NODE,
    SIM_DEFAULT_NODES, SIM_MTU_BYTES, SIM_RTT_MS, SimulationConfig, SimulationReport,
    VirtualTimeSimulator,
};
pub use wire::{MAX_WIRE_FIELD_LEN, WireReader, put_bytes, put_u8, put_u16, put_u32, put_u64};

#[cfg(kani)]
mod kani_proofs {
    include!("../kani/frame.rs");
}
