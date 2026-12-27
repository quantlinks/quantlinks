// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-plugins`: sandboxed Wasmtime Component Model plugin host and local IPC.
//!
//! Provides signed plugin manifests, manifest-bound attenuated pq-UCAN tokens,
//! deny-by-default WASI 0.3 sandboxing with opaque resource handles, fuel,
//! memory, and disk limits, lifecycle supervision with failure containment,
//! and schema-enforced gRPC over Unix Domain Sockets or Windows Named Pipes.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::struct_excessive_bools,
    reason = "items are grouped by API role; dependency duplicates are governed by cargo-deny; capability structs are intentional"
)]

extern crate alloc;

pub mod error;
pub mod host;
pub mod ipc;
pub mod lifecycle;
pub mod limits;
pub mod manifest;
pub mod runtime;
pub mod sandbox;
pub mod token;
pub mod wit;

pub use error::PluginError;
pub use ipc::{
    HealthRequest, HealthResponse, IpcRequest, IpcResponse, LocalIpcEndpoint, LocalIpcListener,
    LocalIpcStream, PLUGIN_IPC_HEALTH_PATH, PLUGIN_IPC_INVOKE_PATH, PLUGIN_IPC_SERVICE_NAME,
    PluginIpcClient, PluginIpcServer, PluginIpcService, connect_local,
};
pub use lifecycle::{NoopHooks, PluginHealth, PluginStatus, PluginSupervisor, SupervisorHooks};
pub use limits::{
    DEFAULT_MAX_DISK_BYTES, DEFAULT_MAX_FUEL, DEFAULT_MAX_MEMORY_BYTES, HARD_MAX_FUEL,
    HARD_MAX_MEMORY_BYTES, PluginLimits, ResourceAccounting,
};
pub use manifest::{
    MAX_PLUGIN_MANIFEST_BYTES, PLUGIN_MANIFEST_VERSION, PluginManifest, PluginWorld,
    SignedPluginManifest, resource_covers,
};
pub use runtime::{PluginStoreState, SandboxedInstance, WasmPluginRuntime};
pub use sandbox::{
    HostResource, HostResourceTable, NodeRole, OpaqueResourceHandle, PluginRuntimeGuard,
    SandboxConfig, WasiAccessPolicy,
};
pub use token::BoundPluginToken;
