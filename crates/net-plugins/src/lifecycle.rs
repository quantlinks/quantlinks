// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Plugin lifecycle management, supervisor hooks, health, and failure containment.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

use net_auth::{RevocationState, TimeConfidence};
use net_envelope::Envelope;
use wasmtime::component::Val;

use crate::error::PluginError;
use crate::limits::{PluginLimits, ResourceAccounting};
use crate::manifest::{PluginWorld, SignedPluginManifest, VerifiedPluginManifest};
use crate::runtime::{SandboxedInstance, WasmPluginRuntime};
use crate::sandbox::{NodeRole, PluginRuntimeGuard, SandboxConfig};
use crate::token::{BoundPluginToken, VerifiedPluginAuthorization};

/// Plugin lifecycle state.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginStatus {
    /// Manifest/token loaded and validated.
    Loaded,
    /// Instance is running.
    Running,
    /// Instance stopped cleanly.
    Stopped,
    /// Instance failed and is contained.
    Failed,
}

/// Supervisor lifecycle hooks for the control plane.
pub trait SupervisorHooks: Send {
    /// Called when a plugin instance starts.
    fn on_start(&mut self, plugin_id: &str);
    /// Called when a plugin instance stops.
    fn on_stop(&mut self, plugin_id: &str);
    /// Called when a plugin fails and is contained.
    fn on_failure(&mut self, plugin_id: &str, error: &str);
}

/// No-op supervisor hooks.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopHooks;

impl SupervisorHooks for NoopHooks {
    fn on_start(&mut self, _plugin_id: &str) {}
    fn on_stop(&mut self, _plugin_id: &str) {}
    fn on_failure(&mut self, _plugin_id: &str, _error: &str) {}
}

/// Plugin health and resource accounting snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PluginHealth {
    /// Plugin identifier.
    pub plugin_id: String,
    /// Current lifecycle state.
    pub status: PluginStatus,
    /// Resource accounting snapshot.
    pub accounting: ResourceAccounting,
    /// Number of restart attempts.
    pub restart_count: u32,
    /// Last failure cause, if any.
    pub last_error: Option<String>,
}

/// Managed plugin entry.
struct ManagedPlugin {
    /// Verified signed manifest with cached publisher key and digest.
    manifest: VerifiedPluginManifest,
    /// Bound attenuated token.
    token: BoundPluginToken,
    /// Stored component bytes for restarts.
    wasm: Vec<u8>,
    /// Current status.
    status: PluginStatus,
    /// Running sandboxed instance.
    instance: Option<SandboxedInstance>,
    /// Accounting retained after stop/failure.
    accounting: ResourceAccounting,
    /// Known verified blob sizes registered for Blobs-world host authorization.
    blob_sizes: BTreeMap<[u8; 48], u64>,
    /// Restart attempts.
    restart_count: u32,
    /// Last failure message.
    last_error: Option<String>,
}

/// Plugin supervisor managing lifecycle and containment.
pub struct PluginSupervisor {
    /// Supervisor hooks.
    hooks: Box<dyn SupervisorHooks>,
    /// Plugins keyed by plugin id.
    plugins: BTreeMap<String, ManagedPlugin>,
}

#[allow(
    clippy::missing_fields_in_debug,
    reason = "manual Debug redacts hooks and plugin internals"
)]
impl core::fmt::Debug for PluginSupervisor {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PluginSupervisor")
            .field("plugins", &self.plugins.len())
            .finish()
    }
}

impl PluginSupervisor {
    /// Creates a supervisor with lifecycle hooks.
    #[must_use]
    pub fn new(hooks: Box<dyn SupervisorHooks>) -> Self {
        Self {
            hooks,
            plugins: BTreeMap::new(),
        }
    }

    /// Loads and validates a plugin manifest/token for a role and envelope.
    ///
    /// # Errors
    ///
    /// Returns role/envelope denial, manifest signature, token binding, or duplicate-id errors.
    pub fn load(
        &mut self,
        manifest: SignedPluginManifest,
        token: BoundPluginToken,
        wasm: &[u8],
        role: NodeRole,
        envelope: Envelope,
    ) -> Result<(), PluginError> {
        self.load_owned(manifest, token, wasm.to_vec(), role, envelope)
    }

    /// Loads a plugin while taking ownership of wasm bytes without cloning.
    fn load_owned(
        &mut self,
        manifest: SignedPluginManifest,
        token: BoundPluginToken,
        wasm: Vec<u8>,
        role: NodeRole,
        envelope: Envelope,
    ) -> Result<(), PluginError> {
        PluginRuntimeGuard::ensure_allowed(role, envelope)?;
        let verified_manifest = VerifiedPluginManifest::verify(manifest)?;
        if token.manifest_digest() != verified_manifest.digest() {
            return Err(PluginError::TokenInvalid("token manifest digest mismatch"));
        }
        if token.chain().is_empty() {
            return Err(PluginError::TokenInvalid("empty plugin token chain"));
        }
        if wasm.is_empty() {
            return Err(PluginError::InvalidConfig(
                "plugin wasm bytes must be non-empty",
            ));
        }
        let plugin_id = String::from(verified_manifest.plugin_id());
        if self.plugins.contains_key(&plugin_id) {
            return Err(PluginError::Lifecycle("plugin id already loaded"));
        }
        let _previous = self.plugins.insert(
            plugin_id,
            ManagedPlugin {
                manifest: verified_manifest,
                token,
                wasm,
                status: PluginStatus::Loaded,
                instance: None,
                accounting: ResourceAccounting::new(),
                blob_sizes: BTreeMap::new(),
                restart_count: 0,
                last_error: None,
            },
        );
        Ok(())
    }

    /// Loads a signed manifest and component bytes from files, verifies the
    /// manifest, and registers the plugin under role/envelope policy.
    ///
    /// # Errors
    ///
    /// Returns file, verification, role, token, duplicate, or size errors.
    pub fn load_files(
        &mut self,
        manifest_path: &std::path::Path,
        wasm_path: &std::path::Path,
        token: BoundPluginToken,
        role: NodeRole,
        envelope: Envelope,
    ) -> Result<String, PluginError> {
        PluginRuntimeGuard::ensure_allowed(role, envelope)?;
        let manifest = SignedPluginManifest::load_file(manifest_path)?;
        let wasm = std::fs::read(wasm_path)
            .map_err(|_| PluginError::InvalidEncoding("cannot read plugin wasm file"))?;
        if wasm.len() > 32 * 1024 * 1024 {
            return Err(PluginError::InvalidConfig(
                "plugin wasm file exceeds 32 MiB limit",
            ));
        }
        let plugin_id = manifest.manifest.plugin_id.clone();
        self.load_owned(manifest, token, wasm, role, envelope)?;
        Ok(plugin_id)
    }

    /// Starts a loaded plugin instance.
    ///
    /// # Errors
    ///
    /// Returns role/envelope denial, token authorization, compilation, or instantiation errors.
    pub fn start(
        &mut self,
        plugin_id: &str,
        role: NodeRole,
        envelope: Envelope,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        PluginRuntimeGuard::ensure_allowed(role, envelope)?;
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or(PluginError::Lifecycle("unknown plugin id"))?;
        if entry.status == PluginStatus::Running {
            return Err(PluginError::Lifecycle("plugin already running"));
        }
        let verified = VerifiedPluginAuthorization::verify_verified_manifest(
            &entry.manifest,
            &entry.token,
            time,
            revocations,
        )?;
        let runtime =
            match WasmPluginRuntime::new(entry.manifest.limits(), SandboxConfig::deny_all()) {
                Ok(runtime) => runtime,
                Err(error) => {
                    entry.status = PluginStatus::Failed;
                    entry.last_error = Some(error.to_string());
                    self.hooks.on_failure(plugin_id, &error.to_string());
                    return Err(error);
                }
            };
        let result = runtime.compile(&entry.wasm).and_then(|component| {
            runtime.instantiate_verified(&component, verified, *time, revocations)
        });
        match result {
            Ok(mut instance) => {
                for (root_hash, size) in &entry.blob_sizes {
                    instance.register_blob_size(*root_hash, *size);
                }
                entry.instance = Some(instance);
                entry.status = PluginStatus::Running;
                entry.last_error = None;
                self.hooks.on_start(plugin_id);
                Ok(())
            }
            Err(error) => {
                entry.instance = None;
                entry.status = PluginStatus::Failed;
                entry.last_error = Some(error.to_string());
                self.hooks.on_failure(plugin_id, &error.to_string());
                Err(error)
            }
        }
    }

    /// Stops a running plugin instance.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Lifecycle`] for unknown or non-running plugins.
    pub fn stop(&mut self, plugin_id: &str) -> Result<(), PluginError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or(PluginError::Lifecycle("unknown plugin id"))?;
        if entry.status != PluginStatus::Running {
            return Err(PluginError::Lifecycle("plugin is not running"));
        }
        if let Some(instance) = entry.instance.take() {
            entry.accounting = instance.accounting();
        }
        entry.status = PluginStatus::Stopped;
        self.hooks.on_stop(plugin_id);
        Ok(())
    }

    /// Restarts a loaded or running plugin, incrementing the restart counter.
    ///
    /// # Errors
    ///
    /// Returns stop/start errors; failures are recorded and contained.
    pub fn restart(
        &mut self,
        plugin_id: &str,
        role: NodeRole,
        envelope: Envelope,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        if let Some(entry) = self.plugins.get_mut(plugin_id) {
            entry.restart_count = entry.restart_count.saturating_add(1);
            if entry.status == PluginStatus::Running {
                if let Some(instance) = entry.instance.take() {
                    entry.accounting = instance.accounting();
                }
                entry.status = PluginStatus::Stopped;
                self.hooks.on_stop(plugin_id);
            }
        } else {
            return Err(PluginError::Lifecycle("unknown plugin id"));
        }
        self.start(plugin_id, role, envelope, time, revocations)
    }

    /// Registers a verified blob size for a plugin's Blobs-world authorization.
    ///
    /// The size is applied immediately when the plugin is running and retained
    /// so it is re-applied after restarts. Callers must register every blob
    /// hash before invoking guest code that opens that blob.
    ///
    /// # Errors
    ///
    /// Returns [`PluginError::Lifecycle`] for an unknown plugin id.
    pub fn register_blob_size(
        &mut self,
        plugin_id: &str,
        root_hash: [u8; 48],
        size: u64,
    ) -> Result<(), PluginError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or(PluginError::Lifecycle("unknown plugin id"))?;
        let _previous = entry.blob_sizes.insert(root_hash, size);
        if let Some(instance) = entry.instance.as_mut() {
            instance.register_blob_size(root_hash, size);
        }
        Ok(())
    }

    /// Calls an export on a running plugin, containing failures.
    ///
    /// # Errors
    ///
    /// Returns lifecycle or guest execution errors; failures move the plugin to Failed.
    pub fn call_export(
        &mut self,
        plugin_id: &str,
        name: &str,
        params: &[Val],
        results: &mut [Val],
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<(), PluginError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or(PluginError::Lifecycle("unknown plugin id"))?;
        let instance = entry
            .instance
            .as_mut()
            .ok_or(PluginError::Lifecycle("plugin is not running"))?;
        if let Err(error) = instance.refresh_authorization(time, revocations) {
            entry.accounting = instance.accounting();
            entry.instance = None;
            entry.status = PluginStatus::Failed;
            entry.last_error = Some(error.to_string());
            self.hooks.on_failure(plugin_id, &error.to_string());
            return Err(error);
        }
        match instance.call_export(name, params, results) {
            Ok(()) => {
                entry.accounting = instance.accounting();
                Ok(())
            }
            Err(error) => {
                entry.accounting = instance.accounting();
                entry.instance = None;
                entry.status = PluginStatus::Failed;
                entry.last_error = Some(error.to_string());
                self.hooks.on_failure(plugin_id, &error.to_string());
                Err(error)
            }
        }
    }

    /// Calls the typed manifest world entry for a running plugin.
    ///
    /// # Errors
    ///
    /// Returns lifecycle, fuel, wasm, or guest-level errors; failures are
    /// contained exactly like generic export calls.
    pub fn call_entry(
        &mut self,
        plugin_id: &str,
        request: &str,
        time: &TimeConfidence,
        revocations: &RevocationState,
    ) -> Result<Result<String, String>, PluginError> {
        let entry = self
            .plugins
            .get_mut(plugin_id)
            .ok_or(PluginError::Lifecycle("unknown plugin id"))?;
        let world = entry.manifest.world();
        let instance = entry
            .instance
            .as_mut()
            .ok_or(PluginError::Lifecycle("plugin is not running"))?;
        if let Err(error) = instance.refresh_authorization(time, revocations) {
            entry.accounting = instance.accounting();
            entry.instance = None;
            entry.status = PluginStatus::Failed;
            entry.last_error = Some(error.to_string());
            self.hooks.on_failure(plugin_id, &error.to_string());
            return Err(error);
        }
        let outcome = match world {
            PluginWorld::Chat => instance.call_handle_chat(request),
            PluginWorld::Blobs => instance.call_handle_blobs(request),
            PluginWorld::HttpService => instance.call_handle_request(request),
            PluginWorld::HttpMiddleware => instance.call_handle_middleware(request, "next"),
        };
        entry.accounting = instance.accounting();
        match outcome {
            Ok(result) => Ok(result),
            Err(error) => {
                entry.instance = None;
                entry.status = PluginStatus::Failed;
                entry.last_error = Some(error.to_string());
                self.hooks.on_failure(plugin_id, &error.to_string());
                Err(error)
            }
        }
    }

    /// Returns loaded plugin identifiers in deterministic order.
    #[must_use]
    pub fn plugin_ids(&self) -> Vec<String> {
        self.plugins.keys().cloned().collect()
    }

    /// Returns health and accounting for a plugin.
    #[must_use]
    pub fn health(&self, plugin_id: &str) -> Option<PluginHealth> {
        self.plugins.get(plugin_id).map(|entry| PluginHealth {
            plugin_id: String::from(entry.manifest.plugin_id()),
            status: entry.status,
            accounting: entry
                .instance
                .as_ref()
                .map_or(entry.accounting, SandboxedInstance::accounting),
            restart_count: entry.restart_count,
            last_error: entry.last_error.clone(),
        })
    }

    /// Returns configured limits for a plugin.
    #[must_use]
    pub fn limits(&self, plugin_id: &str) -> Option<PluginLimits> {
        self.plugins
            .get(plugin_id)
            .map(|entry| entry.manifest.limits())
    }

    /// Returns the number of managed plugins.
    #[must_use]
    pub fn len(&self) -> usize {
        self.plugins.len()
    }

    /// Returns whether no plugins are managed.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.plugins.is_empty()
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::missing_docs_in_private_items,
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        reason = "supervisor blob-size registration regression uses deterministic manifest and WAT fixture"
    )]

    use net_auth::{DidKey, Lease};
    use net_crypto::{SignatureKeyPair, identity_from_seed};

    use super::*;
    use crate::manifest::PluginManifest;

    fn key(seed: u8) -> SignatureKeyPair {
        identity_from_seed(&[seed; 32]).unwrap()
    }

    fn did(key: &SignatureKeyPair) -> DidKey {
        DidKey::from_verifying_key(key.public_key().clone())
    }

    #[test]
    fn supervisor_registers_blob_sizes_for_running_instances_and_restarts() {
        let publisher = key(1);
        let issuer = key(2);
        let plugin_key = key(3);
        let manifest = PluginManifest::new(
            "blob-bot",
            "1.0.0",
            PluginWorld::Blobs,
            &did(&publisher),
            "handle-blobs",
            vec![String::from("blob/*")],
            PluginLimits::default(),
        )
        .unwrap();
        let signed = SignedPluginManifest::sign(manifest, &publisher).unwrap();
        let token = BoundPluginToken::issue(
            &issuer,
            &signed,
            did(&plugin_key),
            "blob/*",
            Lease::new(Some(100), 10_000).unwrap(),
        )
        .unwrap();
        let simple_wat = br#"(component
            (core module $m
                (func (export "run") (result i32) i32.const 7))
            (core instance $i (instantiate $m))
            (func (export "run") (result u32)
                (canon lift (core func $i "run"))))"#;
        let mut supervisor = PluginSupervisor::new(Box::new(NoopHooks));
        supervisor
            .load(signed, token, simple_wat, NodeRole::Desktop, Envelope::E2)
            .unwrap();
        assert!(
            supervisor
                .register_blob_size("missing", [0x33; 48], 4_096)
                .is_err()
        );
        supervisor
            .register_blob_size("blob-bot", [0x11; 48], 1_024)
            .unwrap();
        let time = TimeConfidence::new(1_000, 10).unwrap();
        let revocations = RevocationState::new();
        supervisor
            .start(
                "blob-bot",
                NodeRole::Desktop,
                Envelope::E2,
                &time,
                &revocations,
            )
            .unwrap();
        {
            let instance = supervisor
                .plugins
                .get("blob-bot")
                .unwrap()
                .instance
                .as_ref()
                .unwrap();
            assert_eq!(instance.registered_blob_size([0x11; 48]), Some(1_024));
        }
        supervisor
            .register_blob_size("blob-bot", [0x22; 48], 4_096)
            .unwrap();
        {
            let instance = supervisor
                .plugins
                .get("blob-bot")
                .unwrap()
                .instance
                .as_ref()
                .unwrap();
            assert_eq!(instance.registered_blob_size([0x22; 48]), Some(4_096));
        }
        supervisor
            .restart(
                "blob-bot",
                NodeRole::Desktop,
                Envelope::E2,
                &time,
                &revocations,
            )
            .unwrap();
        let instance = supervisor
            .plugins
            .get("blob-bot")
            .unwrap()
            .instance
            .as_ref()
            .unwrap();
        assert_eq!(instance.registered_blob_size([0x11; 48]), Some(1_024));
        assert_eq!(instance.registered_blob_size([0x22; 48]), Some(4_096));
    }
}
