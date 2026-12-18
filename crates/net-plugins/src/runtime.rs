//! Wasmtime Component Model host with WASI 0.3 deny-by-default sandbox.

use alloc::string::ToString;

use net_auth::{RevocationState, TimeConfidence};
use wasmtime::component::{Component, Instance, Linker, Val};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::error::PluginError;
use crate::limits::{PluginLimits, ResourceAccounting};
use crate::manifest::SignedPluginManifest;
use crate::sandbox::{HostResourceTable, SandboxConfig};
use crate::token::BoundPluginToken;

/// Per-store WASI, resource table, limits, and accounting state.
pub struct PluginStoreState {
    /// Deny-by-default WASI context.
    wasi: WasiCtx,
    /// Opaque host resource table shared with WASI resource handles.
    resources: HostResourceTable,
    /// Wasmtime memory/table/instance limits.
    store_limits: StoreLimits,
    /// Configured plugin limits.
    limits: PluginLimits,
    /// Runtime resource accounting.
    accounting: ResourceAccounting,
    /// Sandbox capability policy snapshot.
    policy: SandboxConfig,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts WASI and resource table internals"
)]
impl core::fmt::Debug for PluginStoreState {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PluginStoreState")
            .field("limits", &self.limits)
            .field("accounting", &self.accounting)
            .field("policy", &self.policy)
            .finish()
    }
}

impl WasiView for PluginStoreState {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView {
            ctx: &mut self.wasi,
            table: self.resources.table_mut(),
        }
    }
}

/// Wasmtime engine and linker configured for sandboxed plugins.
pub struct WasmPluginRuntime {
    /// Wasmtime engine with fuel and component-model features.
    engine: Engine,
    /// Configured limits applied to each store.
    limits: PluginLimits,
    /// Deny-by-default sandbox policy.
    policy: SandboxConfig,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts engine internals"
)]
impl core::fmt::Debug for WasmPluginRuntime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WasmPluginRuntime")
            .field("limits", &self.limits)
            .field("policy", &self.policy)
            .finish()
    }
}

impl WasmPluginRuntime {
    /// Creates a runtime with fuel metering, component-model async support,
    /// and deny-by-default WASI configuration.
    ///
    /// # Errors
    ///
    /// Returns configuration or engine errors.
    pub fn new(limits: PluginLimits, policy: SandboxConfig) -> Result<Self, PluginError> {
        limits.validate()?;
        policy.validate()?;
        let mut config = Config::new();
        config.consume_fuel(true);
        config.wasm_component_model(true);
        config.wasm_component_model_async(true);
        let engine = Engine::new(&config).map_err(|error| wasm_error(&error))?;
        Ok(Self {
            engine,
            limits,
            policy,
        })
    }

    /// Returns the configured plugin limits.
    #[must_use]
    pub const fn limits(&self) -> PluginLimits {
        self.limits
    }

    /// Returns the deny-by-default sandbox policy.
    #[must_use]
    pub const fn policy(&self) -> SandboxConfig {
        self.policy
    }

    /// Compiles a component from wasm bytes or WAT text.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Wasm`] for compilation failures.
    pub fn compile(&self, wasm: &[u8]) -> Result<Component, PluginError> {
        Component::new(&self.engine, wasm).map_err(|error| wasm_error(&error))
    }

    /// Instantiates a compiled component after verifying manifest and bound token.
    ///
    /// # Errors
    ///
    /// Returns manifest, token, role, linker, instantiation, or memory-limit errors.
    pub fn instantiate(
        &self,
        component: &Component,
        manifest: &SignedPluginManifest,
        token: &BoundPluginToken,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<SandboxedInstance, PluginError> {
        manifest.verify()?;
        let _verified = token.authorize_start(manifest, time, revocations)?;
        let mut linker = Linker::<PluginStoreState>::new(&self.engine);
        wasmtime_wasi::p3::add_to_linker::<PluginStoreState>(&mut linker)
            .map_err(|error| wasm_error(&error))?;
        let wasi = self.policy.build_wasi_ctx()?;
        let memory_limit = usize::try_from(self.limits.max_memory_bytes)
            .map_err(|_| PluginError::InvalidConfig("memory limit overflow"))?;
        let store_limits = StoreLimitsBuilder::new().memory_size(memory_limit).build();
        let state = PluginStoreState {
            wasi,
            resources: HostResourceTable::new(),
            store_limits,
            limits: self.limits,
            accounting: ResourceAccounting::new(),
            policy: self.policy,
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|data| &mut data.store_limits);
        store
            .set_fuel(self.limits.max_fuel)
            .map_err(|error| wasm_error(&error))?;
        let instance = match linker.instantiate(&mut store, component) {
            Ok(instance) => instance,
            Err(error) => {
                return Err(map_instantiation_error(&error));
            }
        };
        Ok(SandboxedInstance {
            store,
            instance,
            limits: self.limits,
            initial_fuel: self.limits.max_fuel,
        })
    }
}

/// Instantiated sandboxed plugin component.
pub struct SandboxedInstance {
    /// Wasmtime store holding WASI/resource/limit state.
    store: Store<PluginStoreState>,
    /// Component instance exports.
    instance: Instance,
    /// Configured limits.
    limits: PluginLimits,
    /// Fuel granted at instantiation.
    initial_fuel: u64,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts store and instance internals"
)]
impl core::fmt::Debug for SandboxedInstance {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SandboxedInstance")
            .field("limits", &self.limits)
            .field("accounting", &self.accounting())
            .finish()
    }
}

impl SandboxedInstance {
    /// Returns current resource accounting.
    #[must_use]
    pub fn accounting(&self) -> ResourceAccounting {
        self.store.data().accounting
    }

    /// Returns the opaque host resource table.
    #[must_use]
    pub fn resources(&self) -> &HostResourceTable {
        &self.store.data().resources
    }

    /// Returns a mutable opaque host resource table for host capability calls.
    pub fn resources_mut(&mut self) -> &mut HostResourceTable {
        &mut self.store.data_mut().resources
    }

    /// Charges disk bytes against the plugin's disk quota.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::DiskQuotaExceeded`] when the quota would be exceeded.
    pub fn charge_disk(&mut self, bytes: u64) -> Result<(), PluginError> {
        let limit = self.limits.max_disk_bytes;
        self.store.data_mut().accounting.charge_disk(bytes, limit)
    }

    /// Releases previously charged disk bytes.
    pub fn release_disk(&mut self, bytes: u64) {
        self.store.data_mut().accounting.release_disk(bytes);
    }

    /// Calls an exported component function by name, updating fuel accounting.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::FuelExhausted`] on fuel trap or [`PluginError::Wasm`]
    /// on missing exports/traps.
    pub fn call_export(
        &mut self,
        name: &str,
        params: &[Val],
        results: &mut [Val],
    ) -> Result<(), PluginError> {
        let func = self
            .instance
            .get_func(&mut self.store, name)
            .ok_or_else(|| PluginError::Wasm(alloc::format!("missing export {name}")))?;
        let call_result = func.call(&mut self.store, params, results);
        let remaining = self.store.get_fuel().unwrap_or(0);
        let used = self.initial_fuel.saturating_sub(remaining);
        let limit = self.limits.max_fuel;
        let accounting_result = self.store.data_mut().accounting.record_fuel(used, limit);
        match call_result {
            Ok(()) => {
                if remaining == 0 {
                    Err(PluginError::FuelExhausted)
                } else {
                    accounting_result
                }
            }
            Err(error) => {
                if remaining == 0 {
                    Err(PluginError::FuelExhausted)
                } else {
                    Err(wasm_error(&error))
                }
            }
        }
    }

    /// Returns remaining fuel for tests and control-plane accounting.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Wasm`] if fuel metering is unavailable.
    pub fn remaining_fuel(&self) -> Result<u64, PluginError> {
        self.store.get_fuel().map_err(|error| wasm_error(&error))
    }

    /// Returns the configured limits.
    #[must_use]
    pub const fn limits(&self) -> PluginLimits {
        self.limits
    }
}

/// Maps a Wasmtime error to a plugin error string.
fn wasm_error(error: &wasmtime::Error) -> PluginError {
    PluginError::Wasm(error.to_string())
}

/// Maps instantiation failures, distinguishing memory-limit enforcement.
fn map_instantiation_error(error: &wasmtime::Error) -> PluginError {
    let text = error.to_string();
    if text.contains("memory") && text.contains("limit") {
        PluginError::MemoryLimitExceeded
    } else {
        PluginError::Wasm(text)
    }
}
