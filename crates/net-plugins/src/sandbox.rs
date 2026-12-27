// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deny-by-default sandbox policy, role guards, and opaque host resources.

use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

use net_blobs::Hash;
use net_envelope::{Envelope, HardCutoff, enforce_cutoff};
use wasmtime::component::{Resource, ResourceTable};
use wasmtime_wasi::{WasiCtx, WasiCtxBuilder};

use crate::error::PluginError;

/// Node role from `docs/roles.md`.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NodeRole {
    /// Workstation/personal node; full workloads including plugins.
    Desktop,
    /// Server/relay appliance; control plane and relay, no desktop UI.
    HeadlessRelay,
    /// E0 constrained-site relay; no plugin runtime at all.
    FieldRelay,
    /// Fixed-function managed node.
    Appliance,
    /// Ephemeral test node.
    Ci,
}

/// Plugin runtime role/envelope guard.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PluginRuntimeGuard;

impl PluginRuntimeGuard {
    /// Ensures a node role and envelope may start plugin workloads.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::RoleDenied`] for `FieldRelay` or E0.
    pub fn ensure_allowed(role: NodeRole, envelope: Envelope) -> Result<(), PluginError> {
        if role == NodeRole::FieldRelay {
            return Err(PluginError::RoleDenied(
                "FieldRelay role exposes no plugin runtime",
            ));
        }
        enforce_cutoff(envelope, HardCutoff::PluginRuntime)
            .map_err(|_| PluginError::RoleDenied("plugin runtime requires E1 or above"))
    }

    /// Returns whether a role/envelope combination allows plugin starts.
    #[must_use]
    pub fn is_allowed(role: NodeRole, envelope: Envelope) -> bool {
        Self::ensure_allowed(role, envelope).is_ok()
    }
}

/// Deny-by-default sandbox capability policy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SandboxConfig {
    /// Filesystem access is denied.
    filesystem: bool,
    /// Environment variables are denied.
    environment: bool,
    /// Raw network access is denied.
    network: bool,
    /// DNS/name lookup is denied.
    ip_name_lookup: bool,
}

impl SandboxConfig {
    /// Creates a deny-all sandbox policy (the only supported default).
    #[must_use]
    pub const fn deny_all() -> Self {
        Self {
            filesystem: false,
            environment: false,
            network: false,
            ip_name_lookup: false,
        }
    }

    /// Returns whether host filesystem access is allowed (always false by default).
    #[must_use]
    pub const fn filesystem_allowed(&self) -> bool {
        self.filesystem
    }

    /// Returns whether host environment access is allowed.
    #[must_use]
    pub const fn environment_allowed(&self) -> bool {
        self.environment
    }

    /// Returns whether host network access is allowed.
    #[must_use]
    pub const fn network_allowed(&self) -> bool {
        self.network
    }

    /// Returns whether name lookup is allowed.
    #[must_use]
    pub const fn ip_name_lookup_allowed(&self) -> bool {
        self.ip_name_lookup
    }

    /// Rejects policies that grant ambient access; plugin sandboxes are deny-by-default.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::InvalidConfig`] if any ambient capability is enabled.
    pub const fn validate(&self) -> Result<(), PluginError> {
        if self.filesystem || self.environment || self.network || self.ip_name_lookup {
            return Err(PluginError::InvalidConfig(
                "plugin sandbox cannot grant ambient filesystem/environment/network access",
            ));
        }
        Ok(())
    }

    /// Returns a snapshot of the WASI access policy exposed to the guest.
    #[must_use]
    pub const fn wasi_policy(&self) -> WasiAccessPolicy {
        WasiAccessPolicy {
            preopened_dirs: if self.filesystem { 1 } else { 0 },
            env_vars: if self.environment { 1 } else { 0 },
            args: 0,
            tcp: self.network,
            udp: self.network,
            ip_name_lookup: self.ip_name_lookup,
        }
    }

    /// Builds an empty WASI context with no preopens, env, args, or network.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::InvalidConfig`] if ambient capabilities are enabled.
    pub fn build_wasi_ctx(&self) -> Result<WasiCtx, PluginError> {
        self.validate()?;
        let mut builder = WasiCtxBuilder::new();
        let _builder = builder
            .allow_tcp(false)
            .allow_udp(false)
            .allow_ip_name_lookup(false);
        Ok(builder.build())
    }
}

/// Effective WASI capability snapshot for tests and control-plane reporting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WasiAccessPolicy {
    /// Number of preopened host directories.
    pub preopened_dirs: usize,
    /// Number of inherited environment variables.
    pub env_vars: usize,
    /// Number of inherited arguments.
    pub args: usize,
    /// Whether TCP sockets are enabled.
    pub tcp: bool,
    /// Whether UDP sockets are enabled.
    pub udp: bool,
    /// Whether name lookup is enabled.
    pub ip_name_lookup: bool,
}

impl WasiAccessPolicy {
    /// Returns whether the policy grants no ambient fs/env/net access.
    #[must_use]
    pub const fn is_deny_all(&self) -> bool {
        self.preopened_dirs == 0
            && self.env_vars == 0
            && self.args == 0
            && !self.tcp
            && !self.udp
            && !self.ip_name_lookup
    }
}

/// Host resource stored in Wasmtime's opaque `ResourceTable`.
#[non_exhaustive]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostResource {
    /// Verified blob range handle.
    Blob {
        /// SHA-384 Merkle root.
        root_hash: Hash,
        /// Total blob size.
        size: u64,
        /// Requested start offset.
        offset: u64,
        /// Optional requested length.
        length: Option<u64>,
    },
    /// Chat channel handle.
    ChatChannel {
        /// Room identifier.
        room: String,
    },
    /// Opaque reference to host key material; raw key bytes are never stored.
    KeyReference {
        /// Opaque host-side handle identifier.
        handle: u64,
        /// Non-secret purpose label.
        label: String,
    },
}

/// Opaque guest-visible resource handle; never carries key material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OpaqueResourceHandle(u32);

impl OpaqueResourceHandle {
    /// Returns the numeric table representation for lowering to WIT resources.
    #[must_use]
    pub const fn rep(self) -> u32 {
        self.0
    }
}

impl OpaqueResourceHandle {
    /// Reconstructs an opaque handle from a WIT resource representation.
    #[must_use]
    pub const fn from_rep(rep: u32) -> Self {
        Self(rep)
    }
}

/// Opaque resource table wrapping Wasmtime's `ResourceTable`.
pub struct HostResourceTable {
    /// Underlying Wasmtime resource table.
    table: ResourceTable,
    /// Resource kind audit map used for control-plane accounting.
    kinds: BTreeMap<u32, &'static str>,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug intentionally redacts resource table contents"
)]
impl core::fmt::Debug for HostResourceTable {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HostResourceTable")
            .field("entries", &self.kinds.len())
            .finish()
    }
}

impl Default for HostResourceTable {
    fn default() -> Self {
        Self::new()
    }
}

impl HostResourceTable {
    /// Creates an empty opaque resource table.
    #[must_use]
    pub fn new() -> Self {
        let mut table = ResourceTable::new();
        table.set_max_capacity(1_024);
        Self {
            table,
            kinds: BTreeMap::new(),
        }
    }

    /// Inserts a blob handle and returns an opaque guest handle.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ResourceTable`] when the table is full.
    pub fn insert_blob(
        &mut self,
        root_hash: Hash,
        size: u64,
        offset: u64,
        length: Option<u64>,
    ) -> Result<OpaqueResourceHandle, PluginError> {
        self.insert(HostResource::Blob {
            root_hash,
            size,
            offset,
            length,
        })
    }

    /// Inserts a chat channel handle.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ResourceTable`] when the table is full.
    pub fn insert_chat_channel(&mut self, room: &str) -> Result<OpaqueResourceHandle, PluginError> {
        self.insert(HostResource::ChatChannel {
            room: String::from(room),
        })
    }

    /// Inserts an opaque key reference; raw key bytes are never accepted or stored.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ResourceTable`] when the table is full.
    pub fn insert_key_reference(
        &mut self,
        handle: u64,
        label: &str,
    ) -> Result<OpaqueResourceHandle, PluginError> {
        self.insert(HostResource::KeyReference {
            handle,
            label: String::from(label),
        })
    }

    /// Inserts a host resource and returns its opaque handle.
    fn insert(&mut self, resource: HostResource) -> Result<OpaqueResourceHandle, PluginError> {
        let kind = match &resource {
            HostResource::Blob { .. } => "blob",
            HostResource::ChatChannel { .. } => "chat",
            HostResource::KeyReference { .. } => "key-reference",
        };
        let handle = self
            .table
            .push(resource)
            .map_err(|_| PluginError::ResourceTable("resource table full"))?;
        let rep = handle.rep();
        let _previous = self.kinds.insert(rep, kind);
        Ok(OpaqueResourceHandle(rep))
    }

    /// Returns a cloned resource for an opaque handle.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ResourceTable`] when the handle is absent or wrong type.
    pub fn get(&self, handle: OpaqueResourceHandle) -> Result<HostResource, PluginError> {
        let resource = Resource::<HostResource>::new_own(handle.0);
        self.table
            .get(&resource)
            .cloned()
            .map_err(|_| PluginError::ResourceTable("resource handle not present"))
    }

    /// Removes and returns a resource for an opaque handle.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::ResourceTable`] when the handle is absent.
    pub fn remove(&mut self, handle: OpaqueResourceHandle) -> Result<HostResource, PluginError> {
        let resource = Resource::<HostResource>::new_own(handle.0);
        let value = self
            .table
            .delete(resource)
            .map_err(|_| PluginError::ResourceTable("resource handle not present"))?;
        let _previous = self.kinds.remove(&handle.0);
        Ok(value)
    }

    /// Returns the number of live resource handles.
    #[must_use]
    pub fn len(&self) -> usize {
        self.kinds.len()
    }

    /// Returns whether the table is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    /// Returns the underlying Wasmtime table for WASI host state.
    pub(crate) const fn table_mut(&mut self) -> &mut ResourceTable {
        &mut self.table
    }

    /// Returns all live handle ids (for accounting and tests).
    #[must_use]
    pub fn handles(&self) -> Vec<OpaqueResourceHandle> {
        self.kinds
            .keys()
            .map(|id| OpaqueResourceHandle(*id))
            .collect()
    }
}
