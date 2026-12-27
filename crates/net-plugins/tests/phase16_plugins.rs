// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 16 plugin sandbox tests: signed manifests, manifest-bound tokens,
//! deny-by-default WASI policy, opaque resources, fuel/memory/disk limits,
//! lifecycle containment, role guards, and UDS/Named Pipe gRPC IPC.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::cloned_ref_to_slice_refs,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic plugin sandbox/token/IPC fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use net_auth::{AuthError, DidKey, Lease, RevocationBundle, RevocationState, TimeConfidence};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_envelope::Envelope;
use net_plugins::{
    BoundPluginToken, HealthRequest, HealthResponse, HostResource, HostResourceTable, IpcRequest,
    IpcResponse, LocalIpcEndpoint, LocalIpcListener, NodeRole, PluginError, PluginIpcClient,
    PluginIpcService, PluginLimits, PluginManifest, PluginRuntimeGuard, PluginStatus,
    PluginSupervisor, PluginWorld, ResourceAccounting, SandboxConfig, SignedPluginManifest,
    SupervisorHooks, WasmPluginRuntime, resource_covers,
};
use wasmtime::component::Val;

static IPC_COUNTER: AtomicU64 = AtomicU64::new(0);

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn time() -> TimeConfidence {
    TimeConfidence::new(1_000, 10).unwrap()
}

fn lease() -> Lease {
    Lease::new(Some(100), 10_000).unwrap()
}

fn manifest_with(
    plugin_id: &str,
    world: PluginWorld,
    resources: Vec<&str>,
    limits: PluginLimits,
    publisher: &SignatureKeyPair,
) -> SignedPluginManifest {
    let manifest = PluginManifest::new(
        plugin_id,
        "1.2.3",
        world,
        &did(publisher),
        "handle-chat",
        resources.into_iter().map(String::from).collect(),
        limits,
    )
    .unwrap();
    SignedPluginManifest::sign(manifest, publisher).unwrap()
}

fn chat_fixture() -> (
    SignedPluginManifest,
    BoundPluginToken,
    SignatureKeyPair,
    SignatureKeyPair,
) {
    let publisher = key(1);
    let issuer = key(2);
    let plugin_key = key(3);
    let manifest = manifest_with(
        "chat-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        PluginLimits::default(),
        &publisher,
    );
    let token =
        BoundPluginToken::issue(&issuer, &manifest, did(&plugin_key), "chat/*", lease()).unwrap();
    (manifest, token, plugin_key, issuer)
}

#[test]
fn signed_manifest_validation_and_tamper_fail_closed() {
    let publisher = key(10);
    let manifest = manifest_with(
        "chat-bot",
        PluginWorld::Chat,
        vec!["chat/*", "blobs/read"],
        PluginLimits::default(),
        &publisher,
    );
    manifest.verify().unwrap();
    assert_eq!(manifest.manifest.schema_version, 1);
    assert_eq!(manifest.manifest.world.wit_name(), "p2p:service/chat");
    assert_eq!(manifest.manifest.publisher, did(&publisher).to_did_string());
    assert!(manifest.manifest.allows_resource("chat/read"));
    assert!(manifest.manifest.allows_resource("blobs/read"));
    assert!(!manifest.manifest.allows_resource("blobs/write"));
    assert_eq!(manifest.manifest.limits, PluginLimits::default());
    let encoded = manifest.encode().unwrap();
    let decoded = SignedPluginManifest::decode(&encoded).unwrap();
    assert_eq!(decoded, manifest);
    assert_eq!(decoded.digest().unwrap(), manifest.digest().unwrap());

    let mut bad_sig = manifest.clone();
    bad_sig.signature[0] ^= 0x01;
    assert_eq!(bad_sig.verify(), Err(PluginError::ManifestSignatureInvalid));
    let mut bad_bytes = encoded.clone();
    let last = bad_bytes.len() - 1;
    bad_bytes[last] ^= 0x01;
    assert!(matches!(
        SignedPluginManifest::decode(&bad_bytes),
        Err(PluginError::InvalidEncoding(_) | PluginError::ManifestSignatureInvalid)
    ));
    assert!(SignedPluginManifest::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded.clone();
    trailing.push(b'x');
    assert!(matches!(
        SignedPluginManifest::decode(&trailing),
        Err(PluginError::InvalidEncoding(_))
    ));
    assert!(matches!(
        SignedPluginManifest::sign(manifest.manifest.clone(), &key(11)),
        Err(PluginError::ManifestInvalid(_))
    ));

    let mut wrong_version = manifest.manifest.clone();
    wrong_version.schema_version = 2;
    assert!(matches!(
        wrong_version.validate(),
        Err(PluginError::ManifestInvalid(_))
    ));
    let mut bad_publisher = manifest.manifest.clone();
    bad_publisher.publisher = String::from("did:web:example.com");
    assert!(matches!(
        bad_publisher.validate(),
        Err(PluginError::ManifestInvalid(_))
    ));
    let mut bad_entry = manifest.manifest.clone();
    bad_entry.entry = String::from("bad entry!");
    assert!(matches!(
        bad_entry.validate(),
        Err(PluginError::ManifestInvalid(_))
    ));
    let mut dup_resources = manifest.manifest.clone();
    dup_resources.resources = vec![String::from("chat/*"), String::from("chat/*")];
    assert!(matches!(
        dup_resources.validate(),
        Err(PluginError::ManifestInvalid(_))
    ));
    let mut bad_resource = manifest.manifest.clone();
    bad_resource.resources = vec![String::from("chat/*/x")];
    assert!(matches!(
        bad_resource.validate(),
        Err(PluginError::ManifestInvalid(_))
    ));
    assert!(PluginLimits::new(0, 1, 1).is_err());
    assert!(PluginLimits::new(1, 0, 1).is_err());
    assert!(PluginLimits::new(1, 1, 0).is_err());
    assert!(PluginLimits::new(u64::MAX, 1, 1).is_err());
    assert!(resource_covers("chat/*", "chat/read"));
    assert!(resource_covers("chat/read", "chat/read"));
    assert!(!resource_covers("chat/read", "chat/write"));
    assert_eq!(PluginWorld::HttpService.wit_name(), "wasi:http/service");
    assert_eq!(
        PluginWorld::HttpMiddleware.wit_name(),
        "wasi:http/middleware"
    );
    assert_eq!(PluginWorld::Blobs.wit_name(), "p2p:service/blobs");
    let other = manifest_with(
        "chat-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        PluginLimits::default(),
        &publisher,
    );
    assert_ne!(manifest.digest().unwrap(), other.digest().unwrap());
}

#[test]
fn bound_token_attenuation_cannot_widen_and_binding_is_enforced() {
    let (manifest, root_token, plugin_key, _issuer) = chat_fixture();
    let time = time();
    let revocations = RevocationState::new();
    root_token
        .authorize_start(&manifest, &time, &revocations)
        .unwrap();
    root_token
        .authorize_resource(&manifest, &time, &revocations, "chat/read")
        .unwrap();
    assert!(matches!(
        root_token.authorize_resource(&manifest, &time, &revocations, "blobs/read"),
        Err(PluginError::Unauthorized(_))
    ));

    let delegate_key = key(4);
    let child = root_token
        .attenuate(
            &plugin_key,
            &manifest,
            did(&delegate_key),
            "chat/read",
            lease(),
        )
        .unwrap();
    assert_eq!(child.chain().len(), 2);
    child
        .authorize_start(&manifest, &time, &revocations)
        .unwrap();
    child
        .authorize_resource(&manifest, &time, &revocations, "chat/read")
        .unwrap();
    assert!(matches!(
        child.authorize_resource(&manifest, &time, &revocations, "chat/write"),
        Err(PluginError::Unauthorized(_))
    ));
    // Attenuation cannot widen the leaf resource.
    assert!(matches!(
        child.attenuate(&delegate_key, &manifest, did(&key(5)), "chat/*", lease(),),
        Err(PluginError::Auth(AuthError::CapabilityExpansion(_)))
    ));
    // A token bound to a different manifest digest is rejected.
    let mut changed_manifest = manifest.clone();
    changed_manifest.manifest.plugin_version = String::from("2.0.0");
    let signed_changed = SignedPluginManifest::sign(changed_manifest.manifest, &key(1)).unwrap();
    assert!(matches!(
        root_token.authorize_start(&signed_changed, &time, &revocations),
        Err(PluginError::TokenInvalid(_))
    ));
    // Token resources must be covered by manifest resources.
    let narrow_manifest = manifest_with(
        "chat-bot",
        PluginWorld::Chat,
        vec!["chat/read"],
        PluginLimits::default(),
        &key(1),
    );
    let narrow_token =
        BoundPluginToken::issue(&key(2), &narrow_manifest, did(&key(3)), "chat/*", lease())
            .unwrap();
    assert!(matches!(
        narrow_token.authorize_start(&narrow_manifest, &time, &revocations),
        Err(PluginError::Unauthorized(_))
    ));
    // Expired leases and revoked tokens fail closed.
    let expired = TimeConfidence::new(20_000, 10).unwrap();
    assert!(matches!(
        root_token.authorize_start(&manifest, &expired, &revocations),
        Err(PluginError::Auth(AuthError::TokenExpired))
    ));
    let root_id = root_token.chain()[0].id().unwrap();
    let bundle = RevocationBundle::issue(&key(2), 1, 900, vec![root_id]).unwrap();
    let mut revoked = RevocationState::new();
    revoked.apply_bundle(&bundle, &did(&key(2)), &time).unwrap();
    assert!(matches!(
        root_token.authorize_start(&manifest, &time, &revoked),
        Err(PluginError::Auth(AuthError::Revoked))
    ));
}

#[test]
fn deny_by_default_wasi_policy_opaque_resources_and_accounting() {
    let policy = SandboxConfig::deny_all();
    policy.validate().unwrap();
    assert!(!policy.filesystem_allowed());
    assert!(!policy.environment_allowed());
    assert!(!policy.network_allowed());
    assert!(!policy.ip_name_lookup_allowed());
    let snapshot = policy.wasi_policy();
    assert!(snapshot.is_deny_all());
    assert_eq!(snapshot.preopened_dirs, 0);
    assert_eq!(snapshot.env_vars, 0);
    assert_eq!(snapshot.args, 0);
    assert!(!snapshot.tcp && !snapshot.udp && !snapshot.ip_name_lookup);
    drop(policy.build_wasi_ctx().unwrap());

    let runtime_sources = [
        include_str!("../src/runtime.rs"),
        include_str!("../src/sandbox.rs"),
    ];
    for source in runtime_sources {
        for forbidden in [
            "preopened_dir(",
            "inherit_env(",
            "inherit_args(",
            "inherit_network(",
            "std::fs",
            "std::net",
        ] {
            assert!(
                !source.contains(forbidden),
                "ambient host access {forbidden} found in sandbox source"
            );
        }
    }

    let mut table = HostResourceTable::new();
    assert!(table.is_empty());
    let blob = table
        .insert_blob([0x22; 48], 4_096, 0, Some(1_024))
        .unwrap();
    let channel = table.insert_chat_channel("lobby").unwrap();
    let key_ref = table.insert_key_reference(77, "signing-key").unwrap();
    assert_eq!(table.len(), 3);
    assert_eq!(table.handles().len(), 3);
    assert!(matches!(
        table.get(blob).unwrap(),
        HostResource::Blob {
            size: 4_096,
            offset: 0,
            length: Some(1_024),
            ..
        }
    ));
    assert_eq!(
        table.get(channel).unwrap(),
        HostResource::ChatChannel {
            room: String::from("lobby")
        }
    );
    assert_eq!(
        table.get(key_ref).unwrap(),
        HostResource::KeyReference {
            handle: 77,
            label: String::from("signing-key")
        }
    );
    let debug_table = format!("{table:?}");
    let debug_handle = format!("{key_ref:?}");
    assert!(!debug_table.contains("secret"));
    assert!(!debug_handle.contains("secret"));
    assert!(key_ref.rep() < 3);
    assert!(matches!(
        table.remove(key_ref).unwrap(),
        HostResource::KeyReference { handle: 77, .. }
    ));
    assert!(table.get(key_ref).is_err());
    assert_eq!(table.len(), 2);
    drop(table);

    let mut accounting = ResourceAccounting::new();
    accounting.record_fuel(100, 1_000).unwrap();
    assert_eq!(accounting.fuel_used, 100);
    assert_eq!(
        accounting.record_fuel(900, 1_000),
        Err(PluginError::FuelExhausted)
    );
    accounting.record_memory(4_096, 8_192).unwrap();
    accounting.record_memory(2_048, 8_192).unwrap();
    assert_eq!(accounting.peak_memory_bytes, 4_096);
    assert_eq!(
        accounting.record_memory(16_384, 8_192),
        Err(PluginError::MemoryLimitExceeded)
    );
    accounting.charge_disk(500, 1_000).unwrap();
    assert_eq!(accounting.remaining_disk(1_000), 500);
    assert_eq!(
        accounting.charge_disk(501, 1_000),
        Err(PluginError::DiskQuotaExceeded)
    );
    accounting.release_disk(200);
    assert_eq!(accounting.disk_bytes, 300);
}

#[test]
fn wasmtime_fuel_and_memory_limits_enforced() {
    let publisher = key(20);
    let issuer = key(21);
    let plugin_key = key(22);
    let limits = PluginLimits::new(64 * 1024, 5_000, 1_024).unwrap();
    let manifest = manifest_with(
        "fuel-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        limits,
        &publisher,
    );
    let token =
        BoundPluginToken::issue(&issuer, &manifest, did(&plugin_key), "chat/*", lease()).unwrap();
    let time = time();
    let revocations = RevocationState::new();
    let runtime = WasmPluginRuntime::new(limits, SandboxConfig::deny_all()).unwrap();
    assert_eq!(runtime.limits(), limits);
    assert!(runtime.policy().wasi_policy().is_deny_all());

    let simple = runtime
        .compile(
            br#"(component
                (core module $m
                    (func (export "run") (result i32) i32.const 42))
                (core instance $i (instantiate $m))
                (func (export "run") (result u32)
                    (canon lift (core func $i "run"))))"#,
        )
        .unwrap();
    let mut instance = runtime
        .instantiate(&simple, &manifest, &token, &time, &revocations)
        .unwrap();
    let mut results = [Val::U32(0)];
    instance.call_export("run", &[], &mut results).unwrap();
    assert_eq!(results[0], Val::U32(42));
    assert!(instance.accounting().fuel_used > 0);
    assert!(instance.remaining_fuel().unwrap() < limits.max_fuel);
    instance.charge_disk(512).unwrap();
    assert_eq!(instance.accounting().disk_bytes, 512);
    assert_eq!(
        instance.charge_disk(600),
        Err(PluginError::DiskQuotaExceeded)
    );
    instance.release_disk(512);
    assert_eq!(instance.accounting().disk_bytes, 0);
    let handle = instance
        .resources_mut()
        .insert_key_reference(9, "opaque")
        .unwrap();
    assert!(matches!(
        instance.resources().get(handle).unwrap(),
        HostResource::KeyReference { handle: 9, .. }
    ));
    assert!(instance.call_export("missing", &[], &mut []).is_err());

    let infinite = runtime
        .compile(
            br#"(component
                (core module $m
                    (func (export "run") (result i32)
                        (loop $l
                            br $l)
                        i32.const 0))
                (core instance $i (instantiate $m))
                (func (export "run") (result u32)
                    (canon lift (core func $i "run"))))"#,
        )
        .unwrap();
    let mut looping = runtime
        .instantiate(&infinite, &manifest, &token, &time, &revocations)
        .unwrap();
    let mut result = [Val::U32(0)];
    assert_eq!(
        looping.call_export("run", &[], &mut result),
        Err(PluginError::FuelExhausted)
    );
    assert_eq!(looping.remaining_fuel().unwrap(), 0);

    let memory_grow = runtime
        .compile(
            br#"(component
                (core module $m
                    (memory (export "memory") 1)
                    (func (export "grow") (result i32)
                        i32.const 1
                        memory.grow))
                (core instance $i (instantiate $m))
                (func (export "grow") (result u32)
                    (canon lift (core func $i "grow"))))"#,
        )
        .unwrap();
    let mut memory = runtime
        .instantiate(&memory_grow, &manifest, &token, &time, &revocations)
        .unwrap();
    let mut grow_result = [Val::U32(0)];
    memory.call_export("grow", &[], &mut grow_result).unwrap();
    assert_eq!(grow_result[0], Val::U32(u32::MAX));

    let memory_overflow = runtime
        .compile(
            br#"(component
                (core module $m
                    (memory (export "memory") 2)
                    (func (export "run") (result i32) i32.const 0))
                (core instance $i (instantiate $m))
                (func (export "run") (result u32)
                    (canon lift (core func $i "run"))))"#,
        )
        .unwrap();
    assert!(matches!(
        runtime.instantiate(&memory_overflow, &manifest, &token, &time, &revocations),
        Err(PluginError::MemoryLimitExceeded | PluginError::Wasm(_))
    ));
}

struct RecordingHooks {
    events: Arc<Mutex<Vec<String>>>,
}

impl SupervisorHooks for RecordingHooks {
    fn on_start(&mut self, plugin_id: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("start:{plugin_id}"));
    }

    fn on_stop(&mut self, plugin_id: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("stop:{plugin_id}"));
    }

    fn on_failure(&mut self, plugin_id: &str, error: &str) {
        self.events
            .lock()
            .unwrap()
            .push(format!("failure:{plugin_id}:{error}"));
    }
}

#[test]
fn role_guards_lifecycle_hooks_restart_and_failure_containment() {
    assert!(PluginRuntimeGuard::is_allowed(
        NodeRole::Desktop,
        Envelope::E2
    ));
    assert!(PluginRuntimeGuard::is_allowed(
        NodeRole::HeadlessRelay,
        Envelope::E1
    ));
    assert!(PluginRuntimeGuard::is_allowed(NodeRole::Ci, Envelope::E2));
    assert!(!PluginRuntimeGuard::is_allowed(
        NodeRole::Desktop,
        Envelope::E0
    ));
    assert!(!PluginRuntimeGuard::is_allowed(
        NodeRole::FieldRelay,
        Envelope::E0
    ));
    assert!(!PluginRuntimeGuard::is_allowed(
        NodeRole::FieldRelay,
        Envelope::E2
    ));
    assert!(matches!(
        PluginRuntimeGuard::ensure_allowed(NodeRole::FieldRelay, Envelope::E2),
        Err(PluginError::RoleDenied(_))
    ));
    assert!(matches!(
        PluginRuntimeGuard::ensure_allowed(NodeRole::Desktop, Envelope::E0),
        Err(PluginError::RoleDenied(_))
    ));

    let publisher = key(30);
    let issuer = key(31);
    let plugin_key = key(32);
    let limits = PluginLimits::new(64 * 1024, 5_000, 4_096).unwrap();
    let manifest = manifest_with(
        "chat-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        limits,
        &publisher,
    );
    let token =
        BoundPluginToken::issue(&issuer, &manifest, did(&plugin_key), "chat/*", lease()).unwrap();
    let simple_wat = br#"(component
        (core module $m
            (func (export "run") (result i32) i32.const 7))
        (core instance $i (instantiate $m))
        (func (export "run") (result u32)
            (canon lift (core func $i "run"))))"#;
    let infinite_wat = br#"(component
        (core module $m
            (func (export "run") (result i32)
                (loop $l
                    br $l)
                i32.const 0))
        (core instance $i (instantiate $m))
        (func (export "run") (result u32)
            (canon lift (core func $i "run"))))"#;

    let events = Arc::new(Mutex::new(Vec::new()));
    let mut supervisor = PluginSupervisor::new(Box::new(RecordingHooks {
        events: Arc::clone(&events),
    }));
    assert!(supervisor.is_empty());
    // E0 and FieldRelay reject plugin load/start before any runtime is created.
    assert!(matches!(
        supervisor.load(
            manifest.clone(),
            token.clone(),
            simple_wat,
            NodeRole::FieldRelay,
            Envelope::E2,
        ),
        Err(PluginError::RoleDenied(_))
    ));
    assert!(matches!(
        supervisor.load(
            manifest.clone(),
            token.clone(),
            simple_wat,
            NodeRole::Desktop,
            Envelope::E0,
        ),
        Err(PluginError::RoleDenied(_))
    ));
    assert!(supervisor.is_empty());
    supervisor
        .load(
            manifest.clone(),
            token.clone(),
            simple_wat,
            NodeRole::Desktop,
            Envelope::E2,
        )
        .unwrap();
    assert_eq!(supervisor.len(), 1);
    assert!(matches!(
        supervisor.load(
            manifest.clone(),
            token.clone(),
            simple_wat,
            NodeRole::Desktop,
            Envelope::E2,
        ),
        Err(PluginError::Lifecycle(_))
    ));
    let time = time();
    let revocations = RevocationState::new();
    assert_eq!(
        supervisor.health("chat-bot").unwrap().status,
        PluginStatus::Loaded
    );
    supervisor
        .start(
            "chat-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time,
            &revocations,
        )
        .unwrap();
    assert_eq!(
        supervisor.health("chat-bot").unwrap().status,
        PluginStatus::Running
    );
    assert!(matches!(
        supervisor.start(
            "chat-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time,
            &revocations
        ),
        Err(PluginError::Lifecycle(_))
    ));
    let mut result = [Val::U32(0)];
    supervisor
        .call_export("chat-bot", "run", &[], &mut result, &time, &revocations)
        .unwrap();
    assert_eq!(result[0], Val::U32(7));
    supervisor
        .restart(
            "chat-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time,
            &revocations,
        )
        .unwrap();
    assert_eq!(supervisor.health("chat-bot").unwrap().restart_count, 1);
    assert_eq!(
        supervisor.health("chat-bot").unwrap().status,
        PluginStatus::Running
    );
    supervisor.stop("chat-bot").unwrap();
    assert_eq!(
        supervisor.health("chat-bot").unwrap().status,
        PluginStatus::Stopped
    );
    assert!(matches!(
        supervisor.stop("chat-bot"),
        Err(PluginError::Lifecycle(_))
    ));
    assert_eq!(
        *events.lock().unwrap(),
        vec![
            String::from("start:chat-bot"),
            String::from("stop:chat-bot"),
            String::from("start:chat-bot"),
            String::from("stop:chat-bot"),
        ]
    );

    // Fuel exhaustion is contained and marks the plugin failed.
    let failing_manifest = manifest_with(
        "loop-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        PluginLimits::new(64 * 1024, 1_000, 4_096).unwrap(),
        &publisher,
    );
    let failing_token = BoundPluginToken::issue(
        &issuer,
        &failing_manifest,
        did(&plugin_key),
        "chat/*",
        lease(),
    )
    .unwrap();
    supervisor
        .load(
            failing_manifest,
            failing_token,
            infinite_wat,
            NodeRole::Desktop,
            Envelope::E2,
        )
        .unwrap();
    supervisor
        .start(
            "loop-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time,
            &revocations,
        )
        .unwrap();
    let mut loop_result = [Val::U32(0)];
    assert_eq!(
        supervisor.call_export(
            "loop-bot",
            "run",
            &[],
            &mut loop_result,
            &time,
            &revocations
        ),
        Err(PluginError::FuelExhausted)
    );
    let health = supervisor.health("loop-bot").unwrap();
    assert_eq!(health.status, PluginStatus::Failed);
    assert!(health.last_error.is_some());
    assert!(health.accounting.fuel_used > 0);
    assert!(
        events
            .lock()
            .unwrap()
            .iter()
            .any(|event| event.starts_with("failure:loop-bot:"))
    );
    assert_eq!(supervisor.limits("loop-bot").unwrap().max_disk_bytes, 4_096);
    assert!(supervisor.health("unknown").is_none());

    // Invalid wasm is contained on start and reported through hooks.
    let broken = manifest_with(
        "broken-bot",
        PluginWorld::Chat,
        vec!["chat/*"],
        PluginLimits::default(),
        &publisher,
    );
    let broken_token =
        BoundPluginToken::issue(&issuer, &broken, did(&plugin_key), "chat/*", lease()).unwrap();
    supervisor
        .load(
            broken,
            broken_token,
            b"not a component",
            NodeRole::Desktop,
            Envelope::E2,
        )
        .unwrap();
    assert!(matches!(
        supervisor.start(
            "broken-bot",
            NodeRole::Desktop,
            Envelope::E2,
            &time,
            &revocations
        ),
        Err(PluginError::Wasm(_))
    ));
    assert_eq!(
        supervisor.health("broken-bot").unwrap().status,
        PluginStatus::Failed
    );
    assert!(
        supervisor
            .health("broken-bot")
            .unwrap()
            .last_error
            .unwrap()
            .contains("wasm")
    );
}

struct EchoIpc;

#[tonic::async_trait]
impl PluginIpcService for EchoIpc {
    async fn invoke(&self, request: IpcRequest) -> Result<IpcResponse, tonic::Status> {
        if request.method == "fail" {
            return Err(tonic::Status::invalid_argument("requested failure"));
        }
        let mut payload = request.payload;
        payload.reverse();
        Ok(IpcResponse {
            status: 0,
            payload,
            error: String::new(),
        })
    }

    async fn health(&self, request: HealthRequest) -> Result<HealthResponse, tonic::Status> {
        if request.plugin_id == "missing" {
            return Err(tonic::Status::not_found("plugin missing"));
        }
        Ok(HealthResponse {
            plugin_id: request.plugin_id,
            status: String::from("running"),
            fuel_used: 42,
            disk_bytes: 128,
        })
    }
}

fn ipc_endpoint() -> (LocalIpcEndpoint, Option<std::path::PathBuf>) {
    let id = IPC_COUNTER.fetch_add(1, Ordering::Relaxed);
    let unique = format!("quantlinks-plugins-{}-{id}", std::process::id());
    #[cfg(unix)]
    {
        let path = std::env::temp_dir().join(format!("{unique}.sock"));
        let _removed = std::fs::remove_file(&path);
        let endpoint = LocalIpcEndpoint::new(path.to_str().unwrap()).unwrap();
        (endpoint, Some(path))
    }
    #[cfg(windows)]
    {
        let endpoint = LocalIpcEndpoint::new(&unique).unwrap();
        (endpoint, None)
    }
    #[cfg(not(any(unix, windows)))]
    {
        let endpoint = LocalIpcEndpoint::new(&unique).unwrap();
        (endpoint, None)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_ipc_uds_and_named_pipe_grpc_smoke() {
    assert!(LocalIpcEndpoint::new("").is_err());
    assert!(LocalIpcEndpoint::new("bad\0name").is_err());
    let (endpoint, cleanup) = ipc_endpoint();
    let listener = LocalIpcListener::bind(&endpoint).unwrap();
    assert_eq!(listener.endpoint().name(), endpoint.name());
    let (shutdown_tx, shutdown_rx) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(async move {
        listener
            .serve_grpc(EchoIpc, async move {
                let _shutdown = shutdown_rx.await;
            })
            .await
    });

    let mut client = PluginIpcClient::connect(&endpoint).await.unwrap();
    let invoked = client
        .invoke(IpcRequest {
            method: String::from("echo"),
            payload: b"hello".to_vec(),
            request_id: String::from("req-1"),
        })
        .await
        .unwrap();
    assert_eq!(invoked.status, 0);
    assert_eq!(invoked.payload, b"olleh");
    assert!(invoked.error.is_empty());
    assert!(
        client
            .invoke(IpcRequest {
                method: String::from("fail"),
                payload: Vec::new(),
                request_id: String::from("req-2"),
            })
            .await
            .is_err()
    );
    let health = client
        .health(HealthRequest {
            plugin_id: String::from("chat-bot"),
        })
        .await
        .unwrap();
    assert_eq!(health.plugin_id, "chat-bot");
    assert_eq!(health.status, "running");
    assert_eq!(health.fuel_used, 42);
    assert_eq!(health.disk_bytes, 128);
    assert!(
        client
            .health(HealthRequest {
                plugin_id: String::from("missing"),
            })
            .await
            .is_err()
    );

    let raw = net_plugins::connect_local(&endpoint).await.unwrap();
    drop(raw);

    let _sent = shutdown_tx.send(());
    let server_result = tokio::time::timeout(core::time::Duration::from_secs(5), server)
        .await
        .unwrap()
        .unwrap();
    server_result.unwrap();
    if let Some(path) = cleanup {
        let _removed = std::fs::remove_file(path);
    }
}
