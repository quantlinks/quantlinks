// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon-owned workflows: incoming requests, identity policy, and the
//! authenticated channel that carries them between nodes.
//!
//! Each feature owns its own state. Lock order is feature state, then the
//! shared core, then other daemon locks. The core never calls a feature while
//! holding its own lock.

#![allow(
    dead_code,
    clippy::pedantic,
    clippy::nursery,
    clippy::as_conversions,
    clippy::float_arithmetic,
    clippy::shadow_same,
    clippy::let_underscore_untyped,
    unused_qualifications,
    clippy::match_wildcard_for_single_variants,
    clippy::redundant_pub_crate,
    clippy::doc_markdown,
    clippy::similar_names,
    clippy::single_match_else,
    clippy::single_match,
    clippy::match_same_arms,
    clippy::manual_let_else,
    clippy::let_underscore_must_use,
    clippy::too_long_first_doc_paragraph,
    clippy::wildcard_imports,
    clippy::unused_self,
    clippy::needless_pass_by_ref_mut,
    clippy::struct_field_names,
    clippy::module_name_repetitions,
    clippy::items_after_statements,
    clippy::ref_option,
    clippy::trivially_copy_pass_by_ref,
    clippy::collapsible_if,
    clippy::derivable_impls,
    clippy::needless_borrow,
    clippy::bool_comparison,
    clippy::redundant_pattern_matching,
    clippy::unnecessary_get_then_check,
    clippy::disallowed_methods,
    clippy::clone_on_ref_ptr,
    clippy::type_complexity,
    clippy::manual_is_multiple_of,
    clippy::filter_map_next,
    clippy::map_identity,
    clippy::unnecessary_map_or,
    reason = "internal workflow plumbing shares crate-visible helpers across feature modules"
)]

mod authz;
mod browser;
mod channel;
mod chat;
mod contacts;
mod controls;
mod core_state;
mod features;
mod gates;
pub(crate) mod lifecycle;
mod media;
mod peers;
mod policy;
mod settings;
mod sites;
mod status;
mod sync;
mod transfers;
mod util;
mod vpn;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Instant;

use net_api::ApiError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

pub(crate) use self::core_state::*;
pub(crate) use self::settings::{check_transition, deferring, desired_document};
pub(crate) use self::util::*;
use super::DaemonState;
use crate::error::DaemonError;
use crate::mesh_link::AccessPort;

/// Version of the workflow channel protocol.
pub(crate) const PROTOCOL_VERSION: u32 = 1;
const MAX_DOC_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_BLOB_BYTES: usize = 16 * 1024 * 1024;

/// Result of a local operation.
#[derive(Debug, Default)]
pub(crate) struct Reply {
    pub(crate) value: Value,
    pub(crate) payload: Vec<u8>,
}

impl From<Value> for Reply {
    fn from(value: Value) -> Self {
        Self {
            value,
            payload: Vec::new(),
        }
    }
}

impl Reply {
    pub(crate) fn of<T: Serialize>(value: &T) -> WfResult<Self> {
        Ok(to_value(value)?.into())
    }

    pub(crate) fn with_payload(value: Value, payload: Vec<u8>) -> Self {
        Self { value, payload }
    }
}

/// One authenticated message from a peer.
#[derive(Debug, Clone)]
pub(crate) struct Inbound {
    /// Authenticated sender endpoint.
    pub(crate) from: String,
    /// Operation within the feature.
    pub(crate) op: String,
    pub(crate) body: Value,
    pub(crate) payload: Vec<u8>,
}

impl Inbound {
    pub(crate) fn parse<T: DeserializeOwned>(&self) -> WfResult<T> {
        parse(self.body.clone())
    }
}

/// One area of daemon-owned workflow behavior.
pub(crate) trait Feature: Send + Sync {
    /// Namespace for local operations and peer messages.
    fn name(&self) -> &'static str;

    /// Handles a local operation. `op` excludes the namespace.
    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply>;

    /// Contribution to `system.snapshot`.
    fn snapshot(&self, _ctx: &Ctx) -> Value {
        Value::Null
    }

    /// Handles a reliable peer message. Must be idempotent. An `Io` or
    /// `Journal` error asks the sender to retry; other errors drop it.
    fn receive(&self, _ctx: &Ctx, _message: Inbound) -> WfResult<()> {
        Err(invalid("unexpected peer message"))
    }

    /// Handles one unreliable datagram.
    fn datagram(&self, _ctx: &Ctx, _from: &str, _bytes: &[u8]) {}

    /// Applies the user's decision on a request this feature created.
    fn decide(&self, _ctx: &Ctx, _request: &Request, _accept: bool) -> WfResult<()> {
        Err(invalid("this request cannot be decided"))
    }

    /// A pending request expired.
    fn expired(&self, _ctx: &Ctx, _request: &Request) {}

    /// A compatible peer became reachable.
    fn linked(&self, _ctx: &Ctx, _peer: &str) {}

    /// A peer is no longer reachable.
    fn unlinked(&self, _ctx: &Ctx, _peer: &str) {}

    /// The user blocked a peer.
    fn blocked(&self, _ctx: &Ctx, _peer: &str) {}

    /// Periodic maintenance, about four times a second.
    fn tick(&self, _ctx: &Ctx) {}

    /// Fast maintenance for live traffic. Return true to keep polling fast.
    fn pump(&self, _ctx: &Ctx) -> bool {
        false
    }

    /// Networking stopped through pause, emergency stop, or shutdown.
    fn suspend(&self, _ctx: &Ctx) {}

    /// Whether a large body is expected from a peer that is not a contact.
    fn expects_bulk(&self, _ctx: &Ctx, _peer: &str, _total: u64) -> bool {
        false
    }

    /// Whether mutations are allowed while emergency stop is latched.
    fn allowed_when_stopped(&self, _op: &str) -> bool {
        false
    }
}

/// Shared services handed to every feature.
pub(crate) struct Ctx {
    pub(crate) daemon: DaemonState,
    dir: Option<PathBuf>,
    core: Mutex<Core>,
    memory: Mutex<BTreeMap<String, Vec<u8>>>,
    port: Arc<AccessPort>,
    started: Instant,
    revision: AtomicU64,
    stopped: AtomicBool,
    dev_gates: AtomicBool,
    /// Process lifecycle coordination shared with entrypoints.
    lifecycle: Arc<lifecycle::Control>,
    /// Workload stop flags used to gate workflow features.
    workload_gates: controls::Gates,
    /// Handle for helper threads that must not keep the runtime alive.
    this: Weak<Ctx>,
    authz: Arc<authz::Shared>,
    features: std::sync::OnceLock<Vec<Arc<dyn Feature>>>,
}

/// Owner held by `DaemonState`. Dropping the last handle stops the worker.
pub(crate) struct Workflows {
    ctx: Arc<Ctx>,
    worker: Mutex<Option<std::thread::JoinHandle<()>>>,
}

impl Workflows {
    fn stop(&self) {
        self.ctx.stopped.store(true, Ordering::Relaxed);
        self.ctx.port.wake();
        let worker = locked(&self.worker).take();
        if let Some(worker) = worker
            && worker.thread().id() != std::thread::current().id()
        {
            drop(worker.join());
        }
    }
}

impl Drop for Workflows {
    fn drop(&mut self) {
        self.stop();
    }
}

pub(crate) fn unknown(op: &str) -> DaemonError {
    invalid(format!("unknown operation {op}"))
}

impl Ctx {
    /// Wall-clock milliseconds.
    pub(crate) fn now(&self) -> u64 {
        self.daemon.workflow_now()
    }

    /// Monotonic milliseconds since the runtime started.
    pub(crate) fn mono(&self) -> u64 {
        u64::try_from(
            net_access::channel::monotonic_now()
                .saturating_duration_since(self.started)
                .as_millis(),
        )
        .unwrap_or(u64::MAX)
    }

    pub(crate) fn features(&self) -> &[Arc<dyn Feature>] {
        self.features.get().map_or(&[], Vec::as_slice)
    }

    pub(crate) fn feature(&self, name: &str) -> Option<&Arc<dyn Feature>> {
        self.features()
            .iter()
            .find(|feature| feature.name() == name)
    }

    /// Calls another feature's local operation.
    pub(crate) fn invoke(&self, operation: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        let (name, op) = operation
            .split_once('.')
            .ok_or_else(|| unknown(operation))?;
        self.feature(name)
            .ok_or_else(|| unknown(operation))?
            .call(self, op, args, payload)
    }

    /// Marks observable state as changed.
    pub(crate) fn changed(&self) {
        self.revision.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn identity(&self) -> WfResult<Arc<net_crypto::SignatureKeyPair>> {
        locked(&self.daemon.mesh_link_identity)
            .clone()
            .ok_or_else(|| unavailable("this node has no identity key"))
    }

    /// Local endpoint, empty when the node has no identity.
    pub(crate) fn me(&self) -> String {
        self.identity()
            .ok()
            .and_then(|key| endpoint_of(key.public_key().as_bytes()).ok())
            .unwrap_or_default()
    }

    pub(crate) fn config(&self) -> WfResult<net_config::ConfigDocument> {
        Ok(self.daemon.lock()?.config.clone())
    }

    pub(crate) fn supports(&self, surface: crate::role::Surface) -> bool {
        self.daemon
            .lock()
            .is_ok_and(|inner| inner.profile.supports(surface))
    }

    pub(crate) fn paused(&self) -> bool {
        locked(&self.daemon.connectivity).is_paused()
            || self
                .daemon
                .lock()
                .map_or(true, |inner| inner.supervisor.is_emergency_stopped())
    }

    pub(crate) fn log(&self, level: &str, message: &str) {
        if let Ok(mut inner) = self.daemon.lock() {
            super::push_log(&mut inner, level, message);
        }
    }

    // ---- storage ----

    /// Directory for a feature's files, absent for stateless nodes.
    pub(crate) fn dir(&self, name: &str) -> Option<PathBuf> {
        self.dir.as_ref().map(|dir| dir.join(name))
    }

    pub(crate) fn load<T: DeserializeOwned + Default>(&self, name: &str) -> WfResult<T> {
        let Some(dir) = &self.dir else {
            return Ok(T::default());
        };
        match read_file(&dir.join(format!("{name}.json")), MAX_DOC_BYTES)? {
            Some(bytes) => serde_json::from_slice(&bytes)
                .map_err(|_| DaemonError::Journal(format!("workflow state {name} is corrupt"))),
            None => Ok(T::default()),
        }
    }

    pub(crate) fn save<T: Serialize>(&self, name: &str, value: &T) -> WfResult<()> {
        self.changed();
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        let bytes = serde_json::to_vec(value).map_err(|_| storage("cannot encode state"))?;
        if bytes.len() as u64 > MAX_DOC_BYTES {
            return Err(storage("workflow state exceeds its limit"));
        }
        write_file(&dir.join(format!("{name}.json")), &bytes)
    }

    fn blob_path(&self, area: &str, key: &str) -> WfResult<Option<PathBuf>> {
        let safe = |part: &str| {
            !part.is_empty()
                && part.len() <= 128
                && part
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
        };
        if !safe(area) || !safe(key) {
            return Err(invalid("invalid storage key"));
        }
        Ok(self.dir(area).map(|dir| dir.join(key)))
    }

    pub(crate) fn put_blob(&self, area: &str, key: &str, bytes: &[u8]) -> WfResult<()> {
        if bytes.len() > MAX_BLOB_BYTES + 2 * 1024 * 1024 {
            return Err(invalid("content exceeds its size limit"));
        }
        if let Some(path) = self.blob_path(area, key)? {
            write_file(&path, bytes)
        } else {
            locked(&self.memory).insert(format!("{area}/{key}"), bytes.to_vec());
            Ok(())
        }
    }

    pub(crate) fn get_blob(&self, area: &str, key: &str) -> WfResult<Option<Vec<u8>>> {
        if let Some(path) = self.blob_path(area, key)? {
            read_file(&path, (MAX_BLOB_BYTES + 2 * 1024 * 1024) as u64)
        } else {
            Ok(locked(&self.memory).get(&format!("{area}/{key}")).cloned())
        }
    }

    pub(crate) fn blob_len(&self, area: &str, key: &str) -> Option<u64> {
        if let Some(path) = self.blob_path(area, key).ok()? {
            std::fs::metadata(path).ok().map(|meta| meta.len())
        } else {
            locked(&self.memory)
                .get(&format!("{area}/{key}"))
                .map(|bytes| bytes.len() as u64)
        }
    }

    pub(crate) fn drop_blob(&self, area: &str, key: &str) {
        match self.blob_path(area, key) {
            Ok(Some(path)) => remove_file(&path),
            Ok(None) => {
                locked(&self.memory).remove(&format!("{area}/{key}"));
            }
            Err(_) => {}
        }
    }

    // ---- identity policy ----

    pub(crate) fn is_blocked(&self, peer: &str) -> bool {
        locked(&self.daemon.contacts).is_blocked(peer)
    }

    /// Whether `peer` is an unblocked contact bound to that endpoint.
    pub(crate) fn is_contact(&self, peer: &str) -> bool {
        let contacts = locked(&self.daemon.contacts);
        !contacts.is_blocked(peer) && contacts.find_identity(peer).is_some()
    }

    pub(crate) fn contact_endpoints(&self) -> Vec<String> {
        let contacts = locked(&self.daemon.contacts);
        contacts
            .contacts()
            .iter()
            .filter_map(crate::workspace::ContactRecord::identity)
            .filter(|id| !contacts.is_blocked(id))
            .collect()
    }

    /// Resolves a contact, DID, or mesh endpoint to the destination endpoint.
    pub(crate) fn resolve_peer(&self, peer: &str) -> WfResult<String> {
        let raw = peer.trim();
        if let Ok(value) = endpoint(raw) {
            return Ok(value);
        }
        if let Some(value) = did_endpoint(raw) {
            return Ok(value);
        }
        let contacts = locked(&self.daemon.contacts);
        if let Some(contact) = contacts.find(raw) {
            return contact.identity().ok_or_else(|| {
                invalid(
                    "this contact has no mesh endpoint yet; add its pairing link again to bind one",
                )
            });
        }
        Err(invalid(
            "choose a contact with a bound mesh endpoint or enter a 32-character peer endpoint",
        ))
    }

    /// Validates a destination for outbound traffic.
    pub(crate) fn target(&self, peer: &str) -> WfResult<String> {
        let peer = self.resolve_peer(peer)?;
        if peer == self.me() {
            return Err(invalid("that endpoint is this node"));
        }
        if self.is_blocked(&peer) {
            return Err(denied("this identity is blocked"));
        }
        Ok(peer)
    }

    /// Like `target`, and also requires a live, compatible peer.
    pub(crate) fn live_target(&self, peer: &str) -> WfResult<String> {
        let peer = self.target(peer)?;
        match self.peer_support(&peer) {
            Support::Ready => Ok(peer),
            Support::Unsupported => Err(unavailable(
                "this peer runs an older version that does not support this feature",
            )),
            Support::Offline => Err(unavailable("this peer is not connected")),
        }
    }
}

impl DaemonState {
    /// Current time for workflow decisions.
    pub(crate) fn workflow_now(&self) -> u64 {
        self.lock()
            .map_or(0, |inner| inner.clock_ms.max(inner.virtual_ms))
    }

    pub(crate) fn start_workflows(&self) -> WfResult<()> {
        let port = locked(&self.mesh_links).workflow_port();
        // The runtime's handle must not own the runtime itself.
        let mut daemon = self.clone();
        daemon.workflows = Arc::default();
        let ctx = Arc::new_cyclic(|this| Ctx {
            this: Weak::clone(this),
            daemon,
            dir: self.state_dir.as_ref().map(|dir| dir.join("workflows")),
            core: Mutex::new(Core::default()),
            memory: Mutex::new(BTreeMap::new()),
            port,
            started: net_access::channel::monotonic_now(),
            revision: AtomicU64::new(1),
            stopped: AtomicBool::new(false),
            dev_gates: AtomicBool::new(false),
            lifecycle: Arc::new(lifecycle::Control::default()),
            workload_gates: controls::Gates::default(),
            authz: Arc::default(),
            features: std::sync::OnceLock::new(),
        });
        ctx.restore()?;
        policy::migrate_legacy(&ctx)?;
        let mut list = controls::gate_features(features::open(&ctx)?);
        list.push(Arc::new(policy::Policy));
        list.push(Arc::new(System));
        list.push(Arc::new(Requests));
        drop(ctx.features.set(list));
        let worker = channel::spawn(&ctx)?;
        *locked(&self.workflows) = Some(Arc::new(Workflows {
            ctx: Arc::clone(&ctx),
            worker: Mutex::new(Some(worker)),
        }));
        Ok(())
    }

    pub(crate) fn workflow_ctx(&self) -> Option<Arc<Ctx>> {
        locked(&self.workflows)
            .as_ref()
            .map(|owner| Arc::clone(&owner.ctx))
    }

    pub(crate) fn suspend_workflows(&self) {
        if let Some(ctx) = self.workflow_ctx() {
            for feature in ctx.features() {
                feature.suspend(&ctx);
            }
        }
    }

    pub(crate) fn stop_workflows(&self) {
        self.suspend_workflows();
        let owner = locked(&self.workflows).clone();
        if let Some(owner) = owner {
            owner.stop();
        }
    }

    /// Runs one workflow operation in process.
    ///
    /// # Errors
    ///
    /// Returns validation, authorization, and storage errors.
    pub fn workflow(
        &self,
        operation: &str,
        args: Value,
        payload: &[u8],
    ) -> Result<(Value, Vec<u8>), DaemonError> {
        let ctx = self
            .workflow_ctx()
            .ok_or_else(|| unavailable("workflows are not running"))?;
        let (name, op) = operation
            .split_once('.')
            .ok_or_else(|| unknown(operation))?;
        let feature = ctx.feature(name).ok_or_else(|| unknown(operation))?;
        let read_only = net_api::workflow_operation_is_read_only(operation);
        if !read_only && !feature.allowed_when_stopped(op) {
            self.require_emergency_stop_cleared()?;
        }
        let args = if args.is_null() { json!({}) } else { args };
        let reply = feature.call(&ctx, op, args, payload)?;
        if !read_only {
            ctx.changed();
        }
        Ok((reply.value, reply.payload))
    }

    pub(super) fn workflow_dispatch(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<net_api::WorkflowCallResponse, ApiError> {
        let args = if args_json.trim().is_empty() {
            json!({})
        } else {
            serde_json::from_str(args_json)
                .map_err(|_| ApiError::InvalidRequest(String::from("args must be JSON")))?
        };
        let (value, payload) = self.workflow(operation, args, payload)?;
        Ok(net_api::WorkflowCallResponse {
            result_json: value.to_string(),
            payload,
        })
    }
}

struct System;

impl Feature for System {
    fn name(&self) -> &'static str {
        "system"
    }

    fn receive(&self, ctx: &Ctx, message: Inbound) -> WfResult<()> {
        let id = text(arg(&message.body, "id")?, 64, "probe id")?;
        match message.op.as_str() {
            "probe" => {
                if ctx.is_contact(&message.from) {
                    ctx.send_full(
                        &message.from,
                        "system",
                        "answer",
                        json!({ "id": id }),
                        &message.payload,
                        "",
                        600_000,
                    )?;
                }
                Ok(())
            }
            "answer" => ctx
                .request(NewRequest {
                    feature: "system",
                    kind: "probe",
                    actor: &message.from,
                    target: &id,
                    summary: "Peer answered a delivery probe",
                    detail: json!({ "bytes": message.payload.len() }),
                    notice: true,
                    ..NewRequest::default()
                })
                .map(drop),
            _ => Err(unknown(&message.op)),
        }
    }

    fn call(&self, ctx: &Ctx, op: &str, args: Value, payload: &[u8]) -> WfResult<Reply> {
        match op {
            "probe" => {
                let peer = ctx.target(arg(&args, "peer")?)?;
                let id = random_id()?;
                ctx.send_full(
                    &peer,
                    "system",
                    "probe",
                    json!({ "id": id }),
                    payload,
                    "",
                    600_000,
                )?;
                Ok(json!({ "id": id }).into())
            }
            "status" => Ok(json!({
                "version": PROTOCOL_VERSION,
                "endpoint": ctx.me(),
                "revision": ctx.revision.load(Ordering::Relaxed),
                "now_ms": ctx.now(),
                "peers": ctx.peers(),
                "gates": ctx.gates(),
                "features": ctx.features().iter().map(|f| f.name()).collect::<Vec<_>>(),
            })
            .into()),
            "poll" => Ok(json!({ "revision": ctx.revision.load(Ordering::Relaxed) }).into()),
            "snapshot" => {
                let mut out = serde_json::Map::new();
                out.insert("endpoint".into(), json!(ctx.me()));
                out.insert(
                    "revision".into(),
                    json!(ctx.revision.load(Ordering::Relaxed)),
                );
                out.insert("now_ms".into(), json!(ctx.now()));
                out.insert("peers".into(), to_value(&ctx.peers())?);
                out.insert("gates".into(), to_value(&ctx.gates())?);
                for feature in ctx.features() {
                    let value = feature.snapshot(ctx);
                    if !value.is_null() {
                        out.insert(feature.name().into(), value);
                    }
                }
                Ok(Value::Object(out).into())
            }
            _ => Err(unknown(op)),
        }
    }
}

/// Keeps the worker from pinning the runtime.
fn alive(weak: &Weak<Ctx>) -> Option<Arc<Ctx>> {
    weak.upgrade()
        .filter(|ctx| !ctx.stopped.load(Ordering::Relaxed))
}

const TICK_MS: u64 = 250;

/// Validates one pending delegation record against the daemon policy.
pub(crate) fn validate_delegation_record(record: &net_api::DelegationRecord) -> WfResult<()> {
    controls::validate_delegation(record)
}
