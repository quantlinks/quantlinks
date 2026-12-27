// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Wasmtime Component Model host with WASI 0.3 deny-by-default sandbox.

use alloc::collections::BTreeMap;
use alloc::string::ToString;
use std::sync::{Mutex, OnceLock};

use net_auth::{RevocationState, TimeConfidence};
use net_crypto::hash::sha384;
use wasmtime::component::{Component, HasSelf, Instance, Linker, Val};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::error::PluginError;
use crate::host::{HostAuthorization, HostChatState};
use crate::limits::{PluginLimits, ResourceAccounting};
use crate::manifest::PluginWorld;
use crate::manifest::SignedPluginManifest;
use crate::sandbox::{HostResourceTable, SandboxConfig};
use crate::token::{BoundPluginToken, VerifiedPluginAuthorization};

/// Maximum compiled components retained in the process cache.
const COMPONENT_CACHE_CAPACITY: usize = 32;
/// Shared Wasmtime engine with fuel and component-model features configured.
static SHARED_ENGINE: OnceLock<Result<Engine, String>> = OnceLock::new();
/// Compiled components keyed by SHA-384 of the wasm/module input bytes.
static COMPONENT_CACHE: OnceLock<Mutex<BTreeMap<[u8; 48], Component>>> = OnceLock::new();

/// Returns the process-wide Wasmtime engine, creating it once.
fn shared_engine() -> Result<Engine, PluginError> {
    let configured = SHARED_ENGINE.get_or_init(|| {
        let mut config = Config::new();
        config.consume_fuel(true);
        config.wasm_component_model(true);
        config.wasm_component_model_async(true);
        Engine::new(&config).map_err(|error| error.to_string())
    });
    match configured {
        Ok(engine) => Ok(engine.clone()),
        Err(message) => Err(PluginError::Wasm(message.clone())),
    }
}

/// Compiles or returns a cached component keyed by wasm content hash.
fn compile_component(engine: &Engine, wasm: &[u8]) -> Result<Component, PluginError> {
    let Ok(digest) = sha384(wasm) else {
        return Component::new(engine, wasm).map_err(|error| wasm_error(&error));
    };
    if let Some(cache) = COMPONENT_CACHE.get()
        && let Ok(guard) = cache.lock()
        && let Some(component) = guard.get(&digest)
    {
        return Ok(component.clone());
    }
    let component = Component::new(engine, wasm).map_err(|error| wasm_error(&error))?;
    let cache = COMPONENT_CACHE.get_or_init(|| Mutex::new(BTreeMap::new()));
    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= COMPONENT_CACHE_CAPACITY {
            guard.clear();
        }
        let _previous = guard.insert(digest, component.clone());
    }
    Ok(component)
}

/// Per-store WASI, resource table, limits, and accounting state.
pub struct PluginStoreState {
    /// Deny-by-default WASI context.
    wasi: WasiCtx,
    /// Opaque host resource table shared with WASI resource handles.
    pub(crate) resources: HostResourceTable,
    /// Wasmtime memory/table/instance limits.
    store_limits: StoreLimits,
    /// Configured plugin limits.
    limits: PluginLimits,
    /// Runtime resource accounting.
    accounting: ResourceAccounting,
    /// Sandbox capability policy snapshot.
    policy: SandboxConfig,
    /// Manifest/token/time/revocation authority checked on every host resource call.
    pub(crate) authorization: HostAuthorization,
    /// Bounded per-channel chat queues for admitted opaque handles.
    pub(crate) chat: HostChatState,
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
        let engine = shared_engine()?;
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
        compile_component(&self.engine, wasm)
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
        let verified =
            VerifiedPluginAuthorization::verify_signed(manifest, token, time, revocations)?;
        self.instantiate_verified(component, verified, *time, revocations)
    }

    /// Instantiates a component using already verified authorization state.
    pub(crate) fn instantiate_verified(
        &self,
        component: &Component,
        verified: VerifiedPluginAuthorization,
        time: TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<SandboxedInstance, PluginError> {
        let mut linker = Linker::<PluginStoreState>::new(&self.engine);
        wasmtime_wasi::p3::add_to_linker::<PluginStoreState>(&mut linker)
            .map_err(|error| wasm_error(&error))?;
        match verified.world() {
            PluginWorld::Chat => {
                crate::wit::chat::p2p::service::chat_api::add_to_linker::<
                    PluginStoreState,
                    HasSelf<PluginStoreState>,
                >(&mut linker, |state| state)
                .map_err(|error| wasm_error(&error))?;
            }
            PluginWorld::Blobs => {
                crate::wit::blobs::p2p::service::blobs_api::add_to_linker::<
                    PluginStoreState,
                    HasSelf<PluginStoreState>,
                >(&mut linker, |state| state)
                .map_err(|error| wasm_error(&error))?;
            }
            PluginWorld::HttpService | PluginWorld::HttpMiddleware => {}
        }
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
            authorization: HostAuthorization::new(verified, time, revocations.clone()),
            chat: HostChatState::new(),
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

    /// Refreshes the plugin's host authorization with the current time and
    /// revocation state before a guest call.
    ///
    /// # Errors
    ///
    /// Returns manifest, token, lease, or revocation errors when the current
    /// context is no longer valid for this plugin instance.
    pub fn refresh_authorization(
        &mut self,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        self.store
            .data_mut()
            .authorization
            .refresh(time, revocations)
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
        let cumulative = self.initial_fuel.saturating_sub(remaining);
        let limit = self.limits.max_fuel;
        let accounting = &mut self.store.data_mut().accounting;
        let delta = cumulative.saturating_sub(accounting.fuel_used);
        let accounting_result = accounting.record_fuel(delta, limit);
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

    /// Registers a verified host blob size for opaque blob-resource handles.
    ///
    /// Callers must register every blob hash a Blobs-world plugin may open
    /// before invoking guest code that calls `open-blob`.
    pub fn register_blob_size(&mut self, root_hash: [u8; 48], size: u64) {
        self.store
            .data_mut()
            .authorization
            .register_blob_size(root_hash, size);
    }

    /// Returns a registered blob size for tests and supervisor verification.
    #[cfg(test)]
    pub(crate) fn registered_blob_size(&self, root_hash: [u8; 48]) -> Option<u64> {
        self.store.data().authorization.blob_size(&root_hash)
    }

    /// Calls the typed `p2p:service/chat` world export.
    ///
    /// # Errors
    ///
    /// Returns fuel, wasm, or guest-level errors.
    pub fn call_handle_chat(
        &mut self,
        request: &str,
    ) -> Result<Result<String, String>, PluginError> {
        let chat = crate::wit::chat::Chat::new(&mut self.store, &self.instance)
            .map_err(|error| wasm_error(&error))?;
        let result = chat.call_handle_chat(&mut self.store, request);
        self.record_typed_call_result()?;
        result.map_err(|error| wasm_error(&error))
    }

    /// Calls the typed `p2p:service/blobs` world export.
    ///
    /// # Errors
    ///
    /// Returns fuel, wasm, or guest-level errors.
    pub fn call_handle_blobs(
        &mut self,
        request: &str,
    ) -> Result<Result<String, String>, PluginError> {
        let blobs = crate::wit::blobs::Blobs::new(&mut self.store, &self.instance)
            .map_err(|error| wasm_error(&error))?;
        let result = blobs.call_handle_blobs(&mut self.store, request);
        self.record_typed_call_result()?;
        result.map_err(|error| wasm_error(&error))
    }

    /// Calls the typed `wasi:http/service` export.
    ///
    /// # Errors
    ///
    /// Returns fuel, wasm, or guest-level errors.
    pub fn call_handle_request(
        &mut self,
        request: &str,
    ) -> Result<Result<String, String>, PluginError> {
        let service = crate::wit::http_service::Service::new(&mut self.store, &self.instance)
            .map_err(|error| wasm_error(&error))?;
        let result = service.call_handle_request(&mut self.store, request);
        self.record_typed_call_result()?;
        result.map_err(|error| wasm_error(&error))
    }

    /// Calls the typed `wasi:http/middleware` export.
    ///
    /// # Errors
    ///
    /// Returns fuel, wasm, or guest-level errors.
    pub fn call_handle_middleware(
        &mut self,
        request: &str,
        next: &str,
    ) -> Result<Result<String, String>, PluginError> {
        let middleware =
            crate::wit::http_middleware::Middleware::new(&mut self.store, &self.instance)
                .map_err(|error| wasm_error(&error))?;
        let result = middleware.call_handle_request(&mut self.store, request, next);
        self.record_typed_call_result()?;
        result.map_err(|error| wasm_error(&error))
    }

    /// Records fuel/memory accounting after a typed world call.
    fn record_typed_call_result(&mut self) -> Result<(), PluginError> {
        let remaining = self.store.get_fuel().unwrap_or(0);
        let cumulative = self.initial_fuel.saturating_sub(remaining);
        let limit = self.limits.max_fuel;
        let accounting = &mut self.store.data_mut().accounting;
        let delta = cumulative.saturating_sub(accounting.fuel_used);
        let result = accounting.record_fuel(delta, limit);
        if remaining == 0 {
            return Err(PluginError::FuelExhausted);
        }
        result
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

#[cfg(test)]
mod host_tests {
    use super::*;
    use crate::host::{HostAuthorization, HostChatState, MAX_HOST_CHANNEL_QUEUE};
    use crate::manifest::{PluginManifest, PluginWorld};
    use crate::sandbox::HostResource;
    use crate::token::{BoundPluginToken, VerifiedPluginAuthorization};
    use crate::wit::blobs::p2p::service::blobs_api::{Host as BlobsHost, HostBlobHandle};
    use crate::wit::chat::p2p::service::chat_api::{Host as ChatHost, HostChannel};
    use net_auth::{DidKey, Lease};
    use net_crypto::identity_from_seed;
    use wasmtime::component::Resource;

    fn key(seed: u8) -> net_crypto::SignatureKeyPair {
        identity_from_seed(&[seed; 32]).unwrap()
    }

    fn did(key: &net_crypto::SignatureKeyPair) -> DidKey {
        DidKey::from_verifying_key(key.public_key().clone())
    }

    fn time() -> TimeConfidence {
        TimeConfidence::new(1_000, 10).unwrap()
    }

    fn lease() -> Lease {
        Lease::new(Some(100), 10_000).unwrap()
    }

    fn manifest_for(
        world: PluginWorld,
        publisher: &net_crypto::SignatureKeyPair,
        resources: Vec<&str>,
    ) -> SignedPluginManifest {
        let manifest = PluginManifest::new(
            "host-test-plugin",
            "1.0.0",
            world,
            &did(publisher),
            "handle-chat",
            resources.into_iter().map(String::from).collect(),
            PluginLimits::default(),
        )
        .unwrap();
        SignedPluginManifest::sign(manifest, publisher).unwrap()
    }

    #[allow(
        clippy::needless_pass_by_value,
        reason = "test helper takes manifest ownership to mirror supervisor load fixtures"
    )]
    fn test_state(manifest: SignedPluginManifest, resource: &str) -> PluginStoreState {
        let issuer = key(2);
        let plugin_key = key(3);
        let token =
            BoundPluginToken::issue(&issuer, &manifest, did(&plugin_key), resource, lease())
                .unwrap();
        let policy = SandboxConfig::deny_all();
        let wasi = policy.build_wasi_ctx().unwrap();
        PluginStoreState {
            wasi,
            resources: HostResourceTable::new(),
            store_limits: StoreLimitsBuilder::new().memory_size(1_048_576).build(),
            limits: PluginLimits::default(),
            accounting: ResourceAccounting::new(),
            policy,
            authorization: {
                let current_time = time();
                let revocations = RevocationState::new();
                let verified = VerifiedPluginAuthorization::verify_signed(
                    &manifest,
                    &token,
                    &current_time,
                    &revocations,
                )
                .unwrap();
                HostAuthorization::new(verified, current_time, revocations)
            },
            chat: HostChatState::new(),
        }
    }

    #[test]
    fn chat_host_resources_authorize_every_call_and_bound_queue() {
        let publisher = key(1);
        let manifest = manifest_for(PluginWorld::Chat, &publisher, vec!["chat/*"]);
        let mut state = test_state(manifest, "chat/*");
        let channel = ChatHost::open_channel(&mut state, String::from("lobby")).unwrap();
        let send = HostChannel::send(
            &mut state,
            Resource::new_own(channel.rep()),
            String::from("hello"),
        );
        assert!(send.unwrap().starts_with("lobby:"));
        let recv = HostChannel::recv(&mut state, Resource::new_own(channel.rep()));
        assert_eq!(recv.as_deref(), Some("hello"));
        assert_eq!(
            HostChannel::recv(&mut state, Resource::new_own(channel.rep())),
            None
        );
        assert!(matches!(
            state
                .resources
                .get(crate::sandbox::OpaqueResourceHandle::from_rep(
                    channel.rep()
                )),
            Ok(HostResource::ChatChannel { .. })
        ));
        HostChannel::drop(&mut state, Resource::new_own(channel.rep())).unwrap();
        assert!(
            state
                .resources
                .get(crate::sandbox::OpaqueResourceHandle::from_rep(
                    channel.rep()
                ))
                .is_err()
        );

        // Manifest policy denial happens before creating any resource.
        let private_manifest = manifest_for(PluginWorld::Chat, &publisher, vec!["chat/public/*"]);
        let mut private = test_state(private_manifest, "chat/public/*");
        assert!(ChatHost::open_channel(&mut private, String::from("private")).is_err());
        assert!(private.resources.is_empty());

        // Token attenuation is checked independently of manifest breadth.
        let broad_manifest = manifest_for(PluginWorld::Chat, &publisher, vec!["chat/*"]);
        let mut narrow = test_state(broad_manifest, "chat/public/general");
        assert!(ChatHost::open_channel(&mut narrow, String::from("public/other")).is_err());
        let open = ChatHost::open_channel(&mut narrow, String::from("public/general")).unwrap();
        // Backpressure bounds the host queue.
        for index in 0..MAX_HOST_CHANNEL_QUEUE {
            HostChannel::send(
                &mut narrow,
                Resource::new_own(open.rep()),
                format!("msg-{index}"),
            )
            .unwrap();
        }
        assert!(
            HostChannel::send(
                &mut narrow,
                Resource::new_own(open.rep()),
                String::from("overflow")
            )
            .is_err()
        );
    }

    #[test]
    fn blob_host_resources_expose_opaque_handles_and_validate_ranges() {
        let publisher = key(4);
        let manifest = manifest_for(PluginWorld::Blobs, &publisher, vec!["blob/*"]);
        let mut state = test_state(manifest, "blob/*");
        let root = [0x55_u8; 48];
        state.authorization.register_blob_size(root, 4_096);
        let handle = BlobsHost::open_blob(&mut state, root.to_vec(), 16, Some(1_024)).unwrap();
        assert_eq!(
            HostBlobHandle::size(&mut state, Resource::new_own(handle.rep())),
            4_096
        );
        assert_eq!(
            HostBlobHandle::root_hash(&mut state, Resource::new_own(handle.rep())),
            root.to_vec()
        );
        let debug = format!(
            "{:?}",
            crate::sandbox::OpaqueResourceHandle::from_rep(handle.rep())
        );
        assert!(!debug.contains("55"));
        let invalid_digest = sha384(b"invalid-blob-root-hash").unwrap();
        let invalid_root = invalid_digest
            .get(..47)
            .map_or_else(Vec::new, <[u8]>::to_vec);
        assert!(BlobsHost::open_blob(&mut state, invalid_root, 0, None).is_err());
        assert!(BlobsHost::open_blob(&mut state, root.to_vec(), 4_000, Some(200)).is_err());
        let unknown = [0x66_u8; 48];
        assert!(BlobsHost::open_blob(&mut state, unknown.to_vec(), 0, None).is_err());
        HostBlobHandle::drop(&mut state, Resource::new_own(handle.rep())).unwrap();
        assert!(
            state
                .resources
                .get(crate::sandbox::OpaqueResourceHandle::from_rep(handle.rep()))
                .is_err()
        );
        // Denied resource pattern fails closed.
        let restricted_manifest =
            manifest_for(PluginWorld::Blobs, &publisher, vec!["blob/public/*"]);
        let mut restricted = test_state(restricted_manifest, "blob/public/*");
        assert!(BlobsHost::open_blob(&mut restricted, root.to_vec(), 0, None).is_err());
    }
}
