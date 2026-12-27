// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-transport-io`: cross-platform UDP datapaths, batching/offload,
//! multi-flow connection sharding, shared buffer pools, pacing/constrained-path
//! hooks, and tokio/compio runtime workers.
//!
//! This is an approved platform crate: small, documented `unsafe` blocks wrap
//! OS socket syscalls in `platform/linux.rs`, `platform/bsd.rs`, and
//! `platform/windows.rs`. Every unsafe block carries a `SAFETY` comment.

#![allow(
    unsafe_code,
    reason = "approved platform I/O crate for OS socket syscalls"
)]
#![deny(missing_docs)]
#![forbid(unsafe_op_in_unsafe_fn)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; optional-feature dependency graph duplicates are governed by cargo-deny; capability flag structs are intentional"
)]

extern crate alloc;

pub mod buffer;
#[cfg(all(target_os = "linux", feature = "compio"))]
pub mod compio_worker;
pub mod config;
pub mod doq;
pub mod driver;
pub mod error;
pub mod live;
pub mod offload;
pub mod platform;
pub mod reactor;
pub mod runtime;
pub mod shard;
pub mod worker;

pub use buffer::{BufferPool, BufferPoolStats, PooledBuffer};
pub use bytes::Bytes;
pub use config::{
    CONSTRAINED_BANDWIDTH_BPS, CONSTRAINED_LOSS_PPM, CONSTRAINED_QUEUE_DELAY_MS,
    ConstrainedDecision, ConstrainedPathInputs, HIGH_BDP_SOCKET_BUFFER_BYTES, PacingConfig,
    RMEM_MAX_GUIDANCE, ShrinkReason, SocketBuffers, SocketConfig, TokenBucketPacer,
    TransportPolicy, rmem_max_guidance,
};
pub use doq::{DEFAULT_DOQ_TIMEOUT, DOQ_ALPN, LiveDoqClient};
pub use driver::{
    DEFAULT_MAX_DATAGRAMS_PER_BATCH, EcnCodepoint, MAX_DATAGRAMS_PER_BATCH, MAX_UDP_PAYLOAD_BYTES,
    OutboundDatagram, ReceivedDatagram, UdpDriver,
};
pub use error::IoError;
pub use live::{
    LiveBiStream, LiveConnection, LiveEndpoint, build_client_config, build_client_config_with_alpn,
    build_server_config, build_server_config_with_alpn, root_store_from_certificates,
};
pub use offload::{
    MAX_GSO_SEGMENTS, OffloadCapabilities, OffloadPlan, OffloadRequest, parse_kernel_major_minor,
    supports_io_uring, supports_udp_gso,
};
pub use platform::PlatformDriver;
pub use reactor::{DatagramHandler, OwnedOutboundDatagram, ReactorStats, ReactorTick, UdpReactor};
pub use runtime::{BulkWorkerKind, ControlCommand, ControlEvent, ControlPlane, select_bulk_worker};
pub use shard::{
    BulkFlowSet, BulkSendReport, ChunkPlan, DEFAULT_CHUNK_BYTES, MAX_SHARDS, ShardConfig, ShardId,
    ShardSendStats, WorkerSlot, plan_striped_chunks,
};
pub use worker::{WorkerContext, WorkerPool};
