// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Daemon assembly: identity custody, launch credentials, web/local authority,
//! session authority, and local server helpers.

use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use net_api::{NodeApi, SCOPE_READ, SessionAuthority};
use net_auth::{
    Capability, Lease, RevocationState, TimeConfidence, encode_e1_session_chain,
    mint_session_admin_token,
};
use net_config::{
    ConfigDocument, ConfigLayerPaths, PresetName, RoutingProfileName, load_layered_config,
};
use net_keystore::{SecretBytes, UnlockPolicy};
use net_policy::SignedPolicyBundle;

use crate::error::DaemonError;
use crate::host::HostNetwork;
use crate::identity::{IdentityBackend, IdentityCustody};
use crate::journal::{InstanceLock, JournalStore};
use crate::local::{LocalEndpoint, LocalServer};
use crate::local_auth::{PeerValidator, SessionToken};
use crate::obs::{NoopObservability, ObservabilityHook};
use crate::policy::PolicyEnforcer;
use crate::role::NodeRole;
use crate::service::DaemonState;
use crate::time_source::{TimeConfig, TimeSample, TimeSourceKind};
use crate::update::{UpdateControlConfig, build_update_engine};
use crate::web::{ShutdownController, WebPolicy, WebServer};

/// Per-launch local credentials minted at daemon start.
#[non_exhaustive]
#[derive(Clone, PartialEq, Eq)]
pub struct LaunchCredentials {
    /// Per-launch bearer token for local socket/Named Pipe and web auth.
    pub bearer_token: SessionToken,
    /// Root admin session chain scoped `session:*`.
    pub admin_chain: Vec<u8>,
    /// Attenuated read-only admin session chain scoped `session:read`.
    pub read_only_chain: Vec<u8>,
}

impl fmt::Debug for LaunchCredentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LaunchCredentials")
            .field("bearer_token", &self.bearer_token)
            .field("admin_chain_len", &self.admin_chain.len())
            .field("read_only_chain_len", &self.read_only_chain.len())
            .finish()
    }
}

/// Configuration for starting a privileged daemon process.
pub struct DaemonConfig {
    /// Advertised node role.
    role: NodeRole,
    /// Initial configuration document.
    initial_document: ConfigDocument,
    /// Signed deployment policy bundles.
    policy_bundles: Vec<SignedPolicyBundle>,
    /// Time-confidence source configuration.
    time: TimeConfig,
    /// Host network interface.
    host: Box<dyn HostNetwork>,
    /// Crash journal.
    journal: Box<dyn JournalStore>,
    /// Keystore unlock policy.
    unlock_policy: UnlockPolicy,
    /// Identity keystore backend selection.
    identity_backend: IdentityBackend,
    /// Optional file-backed configuration layers applied before bootstrap.
    config_layers: Option<ConfigLayerPaths>,
    /// Optional user identity passphrase for desktop bootstrap.
    user_passphrase: Option<SecretBytes>,
    /// Optional loopback web port (`None` keeps web mode disabled).
    web_port: Option<u16>,
    /// Optional single-instance lock path.
    instance_lock_path: Option<PathBuf>,
    /// Observability hook sink.
    observability: Box<dyn ObservabilityHook>,
    /// Optional deterministic daemon signing seed for tests.
    signing_seed: Option<[u8; 32]>,
    /// Optional durable workload state directory.
    state_dir: Option<PathBuf>,
    /// Optional live signed-update control plane configuration.
    update_control: Option<UpdateControlConfig>,
    /// Optional owner authority public key enabling integration access.
    access_owner: Option<net_access::PublicKey>,
    /// Whether the daemon clock advances after startup.
    live_clock: bool,
    /// Whether development platform gates are open.
    dev_gates: bool,
}

impl fmt::Debug for DaemonConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DaemonConfig")
            .field("role", &self.role)
            .field("policy_bundles", &self.policy_bundles.len())
            .field("time", &self.time)
            .field("unlock_policy", &self.unlock_policy)
            .field("web_port", &self.web_port)
            .field("instance_lock_path", &self.instance_lock_path)
            .field("state_dir", &self.state_dir)
            .field("update_control", &self.update_control.is_some())
            .finish_non_exhaustive()
    }
}

impl DaemonConfig {
    /// Creates a configuration with role-appropriate default document, injected
    /// host interface, and journal.
    #[must_use]
    pub fn new(role: NodeRole, host: Box<dyn HostNetwork>, journal: Box<dyn JournalStore>) -> Self {
        let mut document = ConfigDocument::defaults();
        document.node.role = role.to_config_role();
        if role == NodeRole::FieldRelay {
            document.node.preset = PresetName::Field;
            document.routing.default_profile = RoutingProfileName::ConstrainedParcel;
            document.network.allowed_routing_profiles = vec![RoutingProfileName::ConstrainedParcel];
        }
        Self {
            role,
            initial_document: document,
            policy_bundles: vec![],
            time: TimeConfig::Samples {
                local_unix_ms: 1_000_000,
                samples: vec![TimeSample::new(TimeSourceKind::Nts, 0, 100)],
            },
            host,
            journal,
            unlock_policy: UnlockPolicy::default(),
            identity_backend: IdentityBackend::Memory,
            config_layers: None,
            user_passphrase: None,
            web_port: None,
            instance_lock_path: None,
            observability: Box::new(NoopObservability),
            signing_seed: None,
            state_dir: None,
            update_control: None,
            access_owner: None,
            live_clock: false,
            dev_gates: false,
        }
    }

    /// Replaces the initial configuration document.
    #[must_use]
    pub fn with_document(mut self, document: ConfigDocument) -> Self {
        self.initial_document = document;
        self
    }

    /// Replaces signed policy bundles.
    #[must_use]
    pub fn with_policy_bundles(mut self, bundles: Vec<SignedPolicyBundle>) -> Self {
        self.policy_bundles = bundles;
        self
    }

    /// Replaces the time-confidence source.
    #[must_use]
    pub fn with_time(mut self, time: TimeConfig) -> Self {
        self.time = time;
        self
    }

    /// Replaces the keystore unlock policy.
    #[must_use]
    pub const fn with_unlock_policy(mut self, unlock_policy: UnlockPolicy) -> Self {
        self.unlock_policy = unlock_policy;
        self
    }

    /// Selects the identity keystore backend (production uses
    /// [`IdentityBackend::platform`]).
    #[must_use]
    pub fn with_identity_backend(mut self, backend: IdentityBackend) -> Self {
        self.identity_backend = backend;
        self
    }

    /// Applies optional file-backed system policy/user/session config layers.
    #[must_use]
    pub fn with_config_layers(mut self, paths: ConfigLayerPaths) -> Self {
        self.config_layers = Some(paths);
        self
    }

    /// Supplies a desktop user identity passphrase for bootstrap unlock.
    #[must_use]
    pub fn with_user_passphrase(mut self, passphrase: SecretBytes) -> Self {
        self.user_passphrase = Some(passphrase);
        self
    }

    /// Enables loopback web mode on the provided port.
    #[must_use]
    pub const fn with_web_port(mut self, port: u16) -> Self {
        self.web_port = Some(port);
        self
    }

    /// Enables single-instance locking at the provided path.
    #[must_use]
    pub fn with_instance_lock(mut self, path: impl Into<PathBuf>) -> Self {
        self.instance_lock_path = Some(path.into());
        self
    }

    /// Replaces the observability hook sink.
    #[must_use]
    pub fn with_observability(mut self, observability: Box<dyn ObservabilityHook>) -> Self {
        self.observability = observability;
        self
    }

    /// Supplies a deterministic daemon signing seed (tests only).
    #[must_use]
    pub const fn with_signing_seed(mut self, seed: [u8; 32]) -> Self {
        self.signing_seed = Some(seed);
        self
    }

    /// Enables durable workload services rooted at `state_dir`.
    #[must_use]
    pub fn with_state_dir(mut self, state_dir: impl Into<PathBuf>) -> Self {
        self.state_dir = Some(state_dir.into());
        self
    }

    /// Enables the live signed-update plan/apply control plane.
    #[must_use]
    pub fn with_update_control(mut self, update_control: UpdateControlConfig) -> Self {
        self.update_control = Some(update_control);
        self
    }

    /// Advances the daemon clock after startup, as production does.
    #[must_use]
    pub const fn with_live_clock(mut self) -> Self {
        self.live_clock = true;
        self
    }

    /// Opens platform gates in development builds.
    #[must_use]
    pub const fn with_development_gates(mut self, open: bool) -> Self {
        self.dev_gates = open;
        self
    }

    /// Enables third-party integration access pinned to this owner authority
    /// public key. The daemon still never receives the owner private key.
    #[must_use]
    pub fn with_access_owner(mut self, owner: net_access::PublicKey) -> Self {
        self.access_owner = Some(owner);
        self
    }
}

/// Running daemon with assembled authority and API service.
pub struct Daemon {
    /// Advertised role.
    role: NodeRole,
    /// Shared daemon state.
    state: DaemonState,
    /// Shared management API.
    api: Arc<NodeApi<DaemonState>>,
    /// Identity custody state.
    identity: IdentityCustody,
    /// Per-launch credentials.
    credentials: LaunchCredentials,
    /// Loopback web policy.
    web: WebPolicy,
    /// Coordinated shutdown signal shared with the web bridge.
    shutdown: Arc<ShutdownController>,
    /// Held single-instance lock, if configured.
    _instance_lock: Option<InstanceLock>,
    /// Optional third-party integration access runtime.
    access: Option<Arc<crate::access::AccessRuntime>>,
}

impl fmt::Debug for Daemon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Daemon")
            .field("role", &self.role)
            .field("web_enabled", &self.web.is_enabled())
            .field("identity", &self.identity)
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

impl Daemon {
    /// Starts the daemon: acquires the single-instance lock, bootstraps identity
    /// custody, reconciles the journal, mints the launch bearer token and
    /// attenuated admin UCAN chains, and constructs the API service.
    ///
    /// # Errors
    ///
    /// Returns lock, time, identity, policy, reconciliation, API authority, or
    /// web-policy errors.
    #[allow(
        clippy::too_many_lines,
        reason = "daemon startup bootstraps identity custody, state, mesh bindings, update control, and API authority in order"
    )]
    pub fn start(config: DaemonConfig) -> Result<Self, DaemonError> {
        let pending_update_control = config.update_control;
        let access_state_dir = config.state_dir.clone();
        let access_owner = config.access_owner;
        let lock = match config.instance_lock_path {
            Some(path) => Some(InstanceLock::acquire(path)?),
            None => None,
        };
        apply_startup_memory_protection();
        let time = config.time.resolve()?;
        let lease = admin_lease(&time)?;
        let now_ms = time.earliest().saturating_mul(1_000);
        let mut identity = IdentityCustody::bootstrap_with_backend(
            config.role,
            config.unlock_policy,
            now_ms,
            config.user_passphrase.as_ref(),
            config.identity_backend,
        )?;
        let initial_document = if let Some(paths) = &config.config_layers {
            load_layered_config(config.initial_document, paths)
                .map_err(DaemonError::from)?
                .document()
                .clone()
        } else {
            config.initial_document
        };
        let policy = PolicyEnforcer::new(config.policy_bundles);
        DaemonState::guard_deferred_settings(
            config.role,
            config.journal.as_ref(),
            &policy,
            config.state_dir.as_deref(),
        );
        let mut state = DaemonState::bootstrap(
            config.role,
            initial_document,
            policy,
            config.host,
            config.journal,
            config.observability,
            config.state_dir.as_deref(),
            now_ms,
        )?;
        state.set_clock_ms(now_ms)?;
        if config.live_clock {
            state.enable_live_clock()?;
        }
        if let Some(public_key) = identity.node_public_key_bytes() {
            let endpoint = net_mesh::EndpointId::from_public_key(&public_key)
                .map_err(|error| DaemonError::Identity(error.to_string()))?;
            state.set_mesh_local_endpoint(endpoint)?;
            state.set_messaging_local_endpoint(&endpoint.to_string())?;
            if let Some(keypair) = identity.node_signing_keypair(now_ms)? {
                state.set_mesh_link_identity(keypair)?;
            }
        }
        if let Some(update_control) = pending_update_control {
            let source_base = update_control.source_base_url().map(String::from);
            let engine = build_update_engine(&update_control)?;
            state = state
                .with_update_engine(engine)
                .with_update_source_base(source_base);
        }

        state.start_workflows()?;
        if config.dev_gates {
            state.open_development_gates()?;
        }

        let daemon_key = match config.signing_seed {
            Some(seed) => net_crypto::identity_from_seed(&seed)
                .map_err(|error| DaemonError::Identity(error.to_string()))?,
            None => net_crypto::generate_identity()
                .map_err(|error| DaemonError::Identity(error.to_string()))?,
        };
        let session_key = net_crypto::generate_identity()
            .map_err(|error| DaemonError::Identity(error.to_string()))?;
        let session_did = net_auth::DidKey::from_verifying_key(session_key.public_key().clone());
        let root = mint_session_admin_token(&daemon_key, session_did.clone(), lease)
            .map_err(DaemonError::from)?;
        state.authz_bind_launch(&root);
        let read_child = root
            .attenuate(
                &session_key,
                session_did,
                vec![Capability::AdminSession {
                    scope: String::from(SCOPE_READ),
                }],
                lease,
            )
            .map_err(DaemonError::from)?;
        let admin_chain =
            encode_e1_session_chain(core::slice::from_ref(&root)).map_err(DaemonError::from)?;
        let read_only_chain =
            encode_e1_session_chain(&[root, read_child]).map_err(DaemonError::from)?;
        let bearer_token = SessionToken::generate()?;
        let credentials = LaunchCredentials {
            bearer_token: bearer_token.clone(),
            admin_chain,
            read_only_chain,
        };
        let web = match config.web_port {
            Some(port) => WebPolicy::for_loopback(port, bearer_token)?,
            None => WebPolicy::disabled(bearer_token),
        };
        let authority = SessionAuthority::new(time, RevocationState::new());
        let api = Arc::new(NodeApi::new(state.clone(), authority));
        let access = if let Some(state_dir) = access_state_dir {
            let owner = match access_owner {
                Some(owner) => Some(owner),
                None => crate::access::read_owner_public(&state_dir).ok().flatten(),
            };
            match owner {
                Some(owner) => Some(
                    crate::access::AccessRuntime::open(&state_dir, state.clone(), owner)
                        .map_err(|error| DaemonError::Operation(format!("access: {error}")))?,
                ),
                None => None,
            }
        } else {
            None
        };
        let shutdown = Arc::new(ShutdownController::new());
        state.attach_shutdown(&shutdown);
        Ok(Self {
            role: config.role,
            state,
            api,
            identity,
            credentials,
            web,
            shutdown,
            _instance_lock: lock,
            access,
        })
    }

    /// Returns the daemon role.
    #[must_use]
    pub const fn role(&self) -> NodeRole {
        self.role
    }

    /// Returns shared daemon state.
    #[must_use]
    pub const fn state(&self) -> &DaemonState {
        &self.state
    }

    /// Returns the integration access runtime when owner authority has been
    /// provisioned for this daemon.
    #[must_use]
    pub fn access_runtime(&self) -> Option<&Arc<crate::access::AccessRuntime>> {
        self.access.as_ref()
    }

    /// Binds the loopback HTTP/3 site gateway workload on `port`.
    ///
    /// # Errors
    ///
    /// Returns role, TLS, configuration, or bind errors.
    pub fn bind_http3_gateway(&self, port: u16) -> Result<core::net::SocketAddr, DaemonError> {
        self.state.bind_http3_gateway(port)
    }

    /// Returns the shared management API service.
    #[must_use]
    pub fn api(&self) -> Arc<NodeApi<DaemonState>> {
        Arc::clone(&self.api)
    }

    /// Returns identity custody diagnostics.
    #[must_use]
    pub const fn identity(&self) -> &IdentityCustody {
        &self.identity
    }

    /// Returns per-launch bearer token and admin chains.
    #[must_use]
    pub const fn credentials(&self) -> &LaunchCredentials {
        &self.credentials
    }

    /// Returns loopback web hardening policy.
    #[must_use]
    pub const fn web_policy(&self) -> &WebPolicy {
        &self.web
    }

    /// Returns the coordinated shutdown signal used by the web bridge.
    #[must_use]
    pub fn shutdown_controller(&self) -> Arc<ShutdownController> {
        Arc::clone(&self.shutdown)
    }

    /// Binds the loopback web server for `netd --web` over the live API and
    /// server-held read-only/admin session chains.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::WebDisabled`] when web mode was not enabled or
    /// bind I/O errors.
    pub fn web_server(&self) -> Result<WebServer, DaemonError> {
        WebServer::bind(
            self.web.clone(),
            Arc::clone(&self.api),
            self.credentials.read_only_chain.clone(),
            self.credentials.admin_chain.clone(),
            Arc::clone(&self.shutdown),
        )
    }

    /// Binds a local server over the daemon API with current-user peer checks
    /// and the per-launch bearer token.
    ///
    /// # Errors
    ///
    /// Returns peer-validator or local bind errors.
    pub fn local_server(
        &self,
        endpoint: LocalEndpoint,
    ) -> Result<LocalServer<DaemonState>, DaemonError> {
        let validator = PeerValidator::current_user()?;
        LocalServer::bind(
            endpoint,
            validator,
            self.credentials.bearer_token.clone(),
            Arc::clone(&self.api),
        )
    }

    /// Writes the per-launch session credentials to a user-only file for the
    /// thin CLI client. Token/chain material is never printed or logged.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::Identity`] or [`DaemonError::Io`] on write,
    /// permission, or serialization failures.
    pub fn write_session_file(&self, path: &Path) -> Result<(), DaemonError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|error| DaemonError::Io(error.to_string()))?;
        }
        let mut encoded = serde_json::to_vec(&serde_json::json!({
            "bearer_token": self.credentials.bearer_token.expose(),
            "admin_chain": self.credentials.admin_chain,
            "read_only_chain": self.credentials.read_only_chain,
        }))
        .map_err(|error| DaemonError::Identity(error.to_string()))?;
        encoded.push(b'\n');
        let temp = path.with_extension("json.tmp");
        let mut options = OpenOptions::new();
        let _opts = options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            let _mode = options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        file.write_all(&encoded)
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        file.sync_all()
            .map_err(|error| DaemonError::Io(error.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&temp, fs::Permissions::from_mode(0o600))
                .map_err(|error| DaemonError::Io(error.to_string()))?;
        }
        if let Err(first) = fs::rename(&temp, path) {
            if fs::remove_file(path).is_err() {
                return Err(DaemonError::Io(first.to_string()));
            }
            fs::rename(&temp, path).map_err(|error| DaemonError::Io(error.to_string()))?;
        }
        Ok(())
    }
}

/// Applies Unix memory locking and dump exclusion without failing startup.
#[cfg(unix)]
fn apply_startup_memory_protection() {
    let plan = net_keystore::MemoryProtectionPlan::default();
    if net_keystore::apply_memory_protection(plan).is_err() {
        drop(net_keystore::apply_memory_protection(
            net_keystore::MemoryProtectionPlan {
                lock_memory: false,
                exclude_dumps: true,
            },
        ));
    }
}

/// Non-Unix hosts have no process memory-lock hook at daemon startup.
#[cfg(not(unix))]
const fn apply_startup_memory_protection() {}

/// Builds an admin lease that contains the full time-confidence interval.
fn admin_lease(time: &TimeConfidence) -> Result<Lease, DaemonError> {
    let start = time.earliest().saturating_sub(60);
    let end = time
        .latest()
        .saturating_add(3_600)
        .max(start.saturating_add(1));
    Lease::new(Some(start), end).map_err(DaemonError::from)
}
