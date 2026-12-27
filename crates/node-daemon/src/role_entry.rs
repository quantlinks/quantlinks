// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Runnable self-hostable role entrypoints sharing daemon startup, role matrix,
//! gateway binding, local authority, and opt-in observability wiring.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::too_many_lines,
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::used_underscore_binding,
    reason = "role CLI entrypoints write status/errors to terminal streams and group daemon startup flags"
)]

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt;
use core::sync::atomic::{AtomicU64, Ordering};
use core::time::Duration;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use net_config::ConfigLayerPaths;
use serde_json::json;

use crate::daemon::{Daemon, DaemonConfig};
use crate::error::DaemonError;
use crate::host_platform::PlatformHostNetwork;
use crate::identity::{IdentityBackend, IdentityCustody};
use crate::journal::{FileJournal, JournalStore, MemoryJournal};
use crate::local::LocalEndpoint;
use crate::policy::load_signed_policy_bundle;
use crate::role::{NodeRole, Surface};
use crate::service::DaemonState;
use crate::time_source::{TimeConfig, TimeSample, TimeSourceKind};
use crate::update::{UpdateControlConfig, load_trust_root_json, parse_update_channel};
use crate::workloads::{WorkloadServices, workload_ids_for_role};

/// Self-hostable reference role exposed as a dedicated binary entrypoint.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfHostRole {
    /// Transport peer endpoint.
    Transport,
    /// NAT traversal and forwarding relay.
    Relay,
    /// Local HTTP/3 gateway and loopback administration host.
    Gateway,
    /// Bootstrap / DHT node.
    Bootstrap,
    /// E0 propagation / custody store-and-forward node.
    Propagation,
    /// Identity and key-recovery one-shot tooling.
    Identity,
    /// Signed update artifact server.
    UpdateServer,
    /// Opt-in OTLP telemetry collector.
    TelemetryCollector,
}

impl SelfHostRole {
    /// Returns all self-hostable roles in documentation order.
    #[must_use]
    pub const fn all() -> [Self; 8] {
        [
            Self::Transport,
            Self::Relay,
            Self::Gateway,
            Self::Bootstrap,
            Self::Propagation,
            Self::Identity,
            Self::UpdateServer,
            Self::TelemetryCollector,
        ]
    }

    /// Returns the stable role name.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Transport => "transport",
            Self::Relay => "relay",
            Self::Gateway => "gateway",
            Self::Bootstrap => "bootstrap",
            Self::Propagation => "propagation",
            Self::Identity => "identity",
            Self::UpdateServer => "update-server",
            Self::TelemetryCollector => "telemetry-collector",
        }
    }

    /// Parses a self-hostable role name.
    ///
    /// # Errors
    ///
    /// Returns [`DaemonError::InvalidConfig`] for unknown role names.
    pub fn parse(value: &str) -> Result<Self, DaemonError> {
        match value {
            "transport" => Ok(Self::Transport),
            "relay" => Ok(Self::Relay),
            "gateway" => Ok(Self::Gateway),
            "bootstrap" | "dht" => Ok(Self::Bootstrap),
            "propagation" | "custody" => Ok(Self::Propagation),
            "identity" | "recovery" => Ok(Self::Identity),
            "update-server" => Ok(Self::UpdateServer),
            "telemetry-collector" => Ok(Self::TelemetryCollector),
            other => Err(DaemonError::InvalidConfig(format!(
                "unknown self-hostable role {other}"
            ))),
        }
    }

    /// Maps the role to the daemon node role it runs under.
    #[must_use]
    pub const fn node_role(self) -> Option<NodeRole> {
        match self {
            Self::Transport | Self::Relay | Self::Bootstrap => Some(NodeRole::HeadlessRelay),
            Self::Gateway => Some(NodeRole::Desktop),
            Self::Propagation => Some(NodeRole::FieldRelay),
            Self::Identity | Self::UpdateServer | Self::TelemetryCollector => None,
        }
    }

    /// Returns the binary/service entrypoint name for this role.
    #[must_use]
    pub const fn entrypoint(self) -> &'static str {
        match self {
            Self::Transport => "quantlinks-transport",
            Self::Relay => "quantlinks-relay",
            Self::Gateway => "quantlinks-gateway",
            Self::Bootstrap => "quantlinks-bootstrap",
            Self::Propagation => "quantlinks-propagation",
            Self::Identity => "quantlinks-identity",
            Self::UpdateServer => "quantlinks-update-server",
            Self::TelemetryCollector => "quantlinks-telemetry-collector",
        }
    }

    /// Returns the service asset path shipped for this role.
    #[must_use]
    pub const fn service_asset(self) -> &'static str {
        match self {
            Self::Transport => "packaging/systemd/quantlinks-transport.service",
            Self::Relay => "packaging/systemd/quantlinks-relay.service",
            Self::Gateway => "packaging/systemd/quantlinks-gateway.service",
            Self::Bootstrap => "packaging/systemd/quantlinks-bootstrap.service",
            Self::Propagation => "packaging/systemd/quantlinks-propagation.service",
            Self::Identity => "packaging/identity/quantlinks-identity.sh",
            Self::UpdateServer => "packaging/systemd/quantlinks-update-server.service",
            Self::TelemetryCollector => "packaging/systemd/quantlinks-telemetry-collector.service",
        }
    }

    /// Returns the advertised surfaces/workloads for a daemon-backed role.
    #[must_use]
    pub fn surfaces(self) -> Vec<Surface> {
        self.node_role()
            .map_or_else(Vec::new, |role| role.profile().surfaces().to_vec())
    }
}

impl fmt::Display for SelfHostRole {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.key())
    }
}

/// CLI options shared by role binaries.
#[derive(Debug, Default)]
struct RoleOptions {
    /// State directory.
    state_dir: PathBuf,
    /// Optional explicit local endpoint name.
    socket: Option<String>,
    /// Optional session credential output path.
    session_file: Option<PathBuf>,
    /// Optional loopback web port.
    web_port: Option<u16>,
    /// Gateway HTTP/3 UDP port.
    gateway_port: u16,
    /// Repeatable signed policy bundle JSON files.
    policy_bundles: Vec<PathBuf>,
    /// Optional opt-in OTLP endpoint.
    otlp_endpoint: Option<String>,
    /// Optional injected virtual time seconds.
    time_unix: Option<u64>,
    /// Optional update trust-root JSON document path.
    update_trust_root: Option<PathBuf>,
    /// Update policy-allowed release channel.
    update_channel: String,
    /// Optional allowlisted HTTP update-source base URL.
    update_source: Option<String>,
    /// Run a bounded zero-account smoke test and exit.
    smoke: bool,
    /// Print usage and exit.
    help: bool,
}

impl RoleOptions {
    /// Default options for a fresh process.
    fn new() -> Self {
        Self {
            state_dir: PathBuf::from("quantlinks-role-state"),
            gateway_port: 9_443,
            update_channel: String::from("stable"),
            ..Self::default()
        }
    }
}

impl fmt::Display for RoleOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "state_dir={} gateway_port={} smoke={}",
            self.state_dir.display(),
            self.gateway_port,
            self.smoke
        )
    }
}

/// Runs a role binary from process arguments and returns an exit code.
pub fn run_cli(role: SelfHostRole) -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run_with_args(role, &args) {
        Ok(output) => {
            if !output.is_empty() {
                let mut stdout = std::io::stdout().lock();
                let _ignored = writeln!(stdout, "{output}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            let mut stderr = std::io::stderr().lock();
            let _ignored = writeln!(stderr, "{}: {error}", role.entrypoint());
            ExitCode::from(if matches!(error, DaemonError::InvalidConfig(_)) {
                2
            } else {
                1
            })
        }
    }
}

/// Runs a role with explicit arguments (used by tests and wrappers).
///
/// # Errors
///
/// Returns configuration, identity, daemon, or I/O errors.
pub fn run_with_args(role: SelfHostRole, args: &[String]) -> Result<String, DaemonError> {
    let options = parse_options(args)?;
    if options.help {
        return Ok(usage(role));
    }
    if options.smoke {
        return smoke_role(role, &options);
    }
    match role {
        SelfHostRole::Identity => identity_status(&options),
        SelfHostRole::UpdateServer | SelfHostRole::TelemetryCollector => {
            Err(DaemonError::InvalidConfig(format!(
                "{} is provided by its dedicated role binary; run --help for usage",
                role.entrypoint()
            )))
        }
        SelfHostRole::Propagation
        | SelfHostRole::Transport
        | SelfHostRole::Relay
        | SelfHostRole::Gateway
        | SelfHostRole::Bootstrap => run_daemon_role(role, &options),
    }
}

fn usage(role: SelfHostRole) -> String {
    format!(
        "Usage: {} [--state-dir DIR] [--socket NAME] [--session-file PATH] [--web-port N] [--gateway-port N] [--policy-bundle PATH]... [--otlp-endpoint URL] [--time-unix SECS] [--update-trust-root PATH] [--update-channel stable|beta|nightly] [--update-source URL] [--smoke] [--help]\nrole: {}\nnode_role: {}\nservice_asset: {}\n",
        role.entrypoint(),
        role.key(),
        role.node_role().map_or("utility", NodeRole::key),
        role.service_asset()
    )
}

fn parse_options(args: &[String]) -> Result<RoleOptions, DaemonError> {
    let mut options = RoleOptions::new();
    let mut index = 0usize;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--help" | "-h" => options.help = true,
            "--smoke" | "--check" => options.smoke = true,
            "--state-dir" => {
                options.state_dir = PathBuf::from(next_value(args, &mut index, "--state-dir")?);
            }
            "--socket" => options.socket = Some(next_value(args, &mut index, "--socket")?),
            "--session-file" => {
                options.session_file = Some(PathBuf::from(next_value(
                    args,
                    &mut index,
                    "--session-file",
                )?));
            }
            "--web-port" => {
                let value = next_value(args, &mut index, "--web-port")?;
                options.web_port = Some(value.parse::<u16>().map_err(|error| {
                    DaemonError::InvalidConfig(format!("invalid --web-port: {error}"))
                })?);
            }
            "--gateway-port" => {
                let value = next_value(args, &mut index, "--gateway-port")?;
                options.gateway_port = value.parse::<u16>().map_err(|error| {
                    DaemonError::InvalidConfig(format!("invalid --gateway-port: {error}"))
                })?;
            }
            "--policy-bundle" => {
                options.policy_bundles.push(PathBuf::from(next_value(
                    args,
                    &mut index,
                    "--policy-bundle",
                )?));
            }
            "--otlp-endpoint" => {
                options.otlp_endpoint = Some(next_value(args, &mut index, "--otlp-endpoint")?);
            }
            "--time-unix" => {
                let value = next_value(args, &mut index, "--time-unix")?;
                options.time_unix = Some(value.parse::<u64>().map_err(|error| {
                    DaemonError::InvalidConfig(format!("invalid --time-unix: {error}"))
                })?);
            }
            "--update-trust-root" => {
                options.update_trust_root = Some(PathBuf::from(next_value(
                    args,
                    &mut index,
                    "--update-trust-root",
                )?));
            }
            "--update-channel" => {
                options.update_channel = next_value(args, &mut index, "--update-channel")?;
            }
            "--update-source" => {
                options.update_source = Some(next_value(args, &mut index, "--update-source")?);
            }
            other => {
                return Err(DaemonError::InvalidConfig(format!(
                    "unknown argument {other}"
                )));
            }
        }
        index += 1;
    }
    Ok(options)
}

fn next_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, DaemonError> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| DaemonError::InvalidConfig(format!("{flag} requires a value")))
}

/// Runs a bounded zero-account smoke check for any self-hostable role.
fn smoke_role(role: SelfHostRole, options: &RoleOptions) -> Result<String, DaemonError> {
    static NEXT_SMOKE_DIR: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT_SMOKE_DIR.fetch_add(1, Ordering::Relaxed);
    let default_dir = std::env::temp_dir().join(format!(
        "quantlinks-role-{}-{}-{unique}",
        role.key(),
        std::process::id()
    ));
    let state_dir = if options.state_dir == Path::new("quantlinks-role-state") {
        default_dir.clone()
    } else {
        options.state_dir.clone()
    };
    fs::create_dir_all(&state_dir).map_err(|error| DaemonError::Io(error.to_string()))?;
    let result = match role {
        SelfHostRole::Propagation => smoke_propagation(&state_dir),
        SelfHostRole::Identity => {
            let custody = IdentityCustody::bootstrap_with_backend(
                NodeRole::Desktop,
                net_keystore::UnlockPolicy::default(),
                1_000_000,
                None,
                IdentityBackend::Memory,
            )?;
            Ok(json!({
                "role": role.key(),
                "entrypoint": role.entrypoint(),
                "status": "ready",
                "ephemeral_identity": custody.has_persistent_identity(),
                "user_key_present": custody.user_metadata().is_some(),
                "service_asset": role.service_asset(),
            }))
        }
        SelfHostRole::Gateway => smoke_gateway(role, &state_dir),
        SelfHostRole::Transport | SelfHostRole::Relay | SelfHostRole::Bootstrap => {
            smoke_daemon_role(role, NodeRole::HeadlessRelay, &state_dir)
        }
        SelfHostRole::UpdateServer | SelfHostRole::TelemetryCollector => {
            Err(DaemonError::InvalidConfig(String::from(
                "dedicated server role binaries provide their own --smoke entrypoint",
            )))
        }
    };
    if state_dir == default_dir {
        let _ignored = fs::remove_dir_all(&default_dir);
    }
    result.map(|value| {
        let mut text = serde_json::to_string_pretty(&value)
            .unwrap_or_else(|_| String::from("{\"status\":\"ready\"}"));
        text.push('\n');
        text
    })
}

fn smoke_gateway(role: SelfHostRole, state_dir: &Path) -> Result<serde_json::Value, DaemonError> {
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::Desktop,
            Box::new(crate::host::MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(state_dir)
        .with_signing_seed([28_u8; 32]),
    )?;
    let addr = daemon.bind_http3_gateway(0)?;
    let workloads = daemon
        .state()
        .native_workloads()?
        .into_iter()
        .map(|workload| workload.id)
        .collect::<Vec<_>>();
    Ok(json!({
        "role": role.key(),
        "entrypoint": role.entrypoint(),
        "node_role": NodeRole::Desktop.key(),
        "status": "ready",
        "gateway_addr": addr.to_string(),
        "workloads": workloads,
        "service_asset": role.service_asset(),
    }))
}

fn smoke_daemon_role(
    role: SelfHostRole,
    node_role: NodeRole,
    state_dir: &Path,
) -> Result<serde_json::Value, DaemonError> {
    let daemon = Daemon::start(
        DaemonConfig::new(
            node_role,
            Box::new(crate::host::MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_state_dir(state_dir)
        .with_signing_seed([28_u8; 32]),
    )?;
    let snapshot = daemon.state().service_snapshot()?;
    let workloads = daemon
        .state()
        .native_workloads()?
        .into_iter()
        .map(|workload| workload.id)
        .collect::<Vec<_>>();
    Ok(json!({
        "role": role.key(),
        "entrypoint": role.entrypoint(),
        "node_role": node_role.key(),
        "status": "ready",
        "workloads": workloads,
        "surfaces": daemon.state().role()?.profile().surfaces().iter().map(|surface| surface.key()).collect::<Vec<_>>(),
        "service_asset": role.service_asset(),
        "state_dir": snapshot.state_dir.map(|path| path.display().to_string()),
    }))
}

fn smoke_propagation(state_dir: &Path) -> Result<serde_json::Value, DaemonError> {
    let profile = NodeRole::FieldRelay.profile();
    let services = WorkloadServices::open(profile, Some(state_dir), None)?;
    let allowed = workload_ids_for_role(NodeRole::FieldRelay);
    Ok(json!({
        "role": SelfHostRole::Propagation.key(),
        "entrypoint": SelfHostRole::Propagation.entrypoint(),
        "node_role": NodeRole::FieldRelay.key(),
        "status": "ready",
        "workloads": allowed,
        "surfaces": profile.surfaces().iter().map(|surface| surface.key()).collect::<Vec<_>>(),
        "service_asset": SelfHostRole::Propagation.service_asset(),
        "snapshot": format!("{services:?}"),
        "policy_required_for_transmit": true,
    }))
}

fn identity_status(options: &RoleOptions) -> Result<String, DaemonError> {
    fs::create_dir_all(&options.state_dir).map_err(|error| DaemonError::Io(error.to_string()))?;
    let custody = IdentityCustody::bootstrap_with_backend(
        NodeRole::Desktop,
        net_keystore::UnlockPolicy::default(),
        1_000_000,
        None,
        IdentityBackend::Memory,
    )?;
    let output = json!({
        "role": SelfHostRole::Identity.key(),
        "entrypoint": SelfHostRole::Identity.entrypoint(),
        "status": "ready",
        "surfaces": [Surface::UserIdentity.key(), Surface::PersistentIdentity.key()],
        "node_key_present": custody.has_persistent_identity(),
        "user_key_present": custody.user_metadata().is_some(),
        "note": "identity tooling never prints private key material; use --smoke for zero-account verification",
    });
    Ok(serde_json::to_string_pretty(&output).unwrap_or_else(|_| String::from("{}")))
}

fn run_daemon_role(role: SelfHostRole, options: &RoleOptions) -> Result<String, DaemonError> {
    let node_role = role
        .node_role()
        .ok_or_else(|| DaemonError::InvalidConfig(String::from("role is not daemon-backed")))?;
    fs::create_dir_all(&options.state_dir).map_err(|error| DaemonError::Io(error.to_string()))?;
    let journal_path = options.state_dir.join("network-journal.json");
    let state_hash = state_dir_hash(&options.state_dir);
    let keystore_service = format!("org.quantlinks.{}-{state_hash:016x}", role.key());
    let keystore_fallback = options.state_dir.join("keystore-fallback");
    let mut config = DaemonConfig::new(
        node_role,
        Box::new(PlatformHostNetwork::new()),
        Box::new(FileJournal::new(&journal_path)),
    )
    .with_identity_backend(IdentityBackend::platform(
        &keystore_service,
        keystore_fallback,
    )?)
    .with_config_layers(ConfigLayerPaths::under(&options.state_dir))
    .with_state_dir(options.state_dir.clone())
    .with_instance_lock(options.state_dir.join(format!("{}.lock", role.key())));
    if let Some(port) = options.web_port {
        config = config.with_web_port(port);
    }
    if !options.policy_bundles.is_empty() {
        let mut bundles = Vec::with_capacity(options.policy_bundles.len());
        for policy_path in &options.policy_bundles {
            bundles.push(load_signed_policy_bundle(policy_path)?);
        }
        config = config.with_policy_bundles(bundles);
    }
    let observability_config = match &options.otlp_endpoint {
        Some(endpoint) => crate::obs::observability_config_otlp(endpoint)?,
        None => crate::obs::observability_config_disabled(),
    };
    let pipeline = crate::obs::default_observability_pipeline(observability_config)
        .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
    let bridge = if options.otlp_endpoint.is_some() {
        let transport = net_obs::HttpOtlpTransport::new(2_000)
            .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
        crate::obs::ObservabilityBridge::with_transport(pipeline, Box::new(transport))
    } else {
        crate::obs::ObservabilityBridge::new(pipeline)
    };
    config = config.with_observability(Box::new(bridge));
    if let Some(seconds) = options.time_unix {
        config = config.with_time(TimeConfig::Samples {
            local_unix_ms: seconds.saturating_mul(1_000),
            samples: vec![TimeSample::new(TimeSourceKind::Nts, 0, 100)],
        });
    } else {
        #[allow(
            clippy::disallowed_methods,
            reason = "production entrypoint seeds injected time confidence from wall clock when --time-unix is absent"
        )]
        let now_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|error| DaemonError::TimeUnavailable(error.to_string()))?
            .as_millis();
        let local_unix_ms = u64::try_from(now_ms)
            .map_err(|_| DaemonError::TimeUnavailable(String::from("system time overflow")))?;
        config = config.with_time(TimeConfig::Samples {
            local_unix_ms,
            samples: vec![TimeSample::new(TimeSourceKind::Nts, 0, 250)],
        });
    }
    let update_channel = parse_update_channel(&options.update_channel)?;
    if let Some(trust_root_path) = &options.update_trust_root {
        let trust_root = load_trust_root_json(trust_root_path)?;
        let mut update_control =
            UpdateControlConfig::under_state_dir(&options.state_dir, trust_root, update_channel);
        if let Some(source) = &options.update_source {
            update_control = update_control.with_source_base_url(source);
        }
        config = config.with_update_control(update_control);
    } else if options.update_channel != "stable" || options.update_source.is_some() {
        return Err(DaemonError::InvalidConfig(String::from(
            "--update-channel/--update-source require --update-trust-root",
        )));
    }
    let daemon = Daemon::start(config)?;
    let session_path = options.session_file.clone().unwrap_or_else(|| {
        options
            .state_dir
            .join(format!("{}-session.json", role.key()))
    });
    daemon.write_session_file(&session_path)?;
    if role == SelfHostRole::Gateway {
        let _addr = daemon.bind_http3_gateway(options.gateway_port)?;
    }
    let shutdown = daemon.shutdown_controller();
    if options.web_port.is_some() {
        let web = daemon.web_server()?;
        let _thread = std::thread::spawn(move || {
            let _ignored = web.serve_forever();
        });
    }
    let endpoint = options.socket.as_ref().map_or_else(
        || LocalEndpoint::for_state_dir(&options.state_dir, node_role.key()),
        LocalEndpoint::new,
    );
    let server = daemon.local_server(endpoint)?;
    if options.web_port.is_some() {
        let _local_thread = std::thread::spawn(move || {
            let _ignored = server.serve_forever();
        });
        wait_for_shutdown(&shutdown);
        return Ok(String::new());
    }
    server.serve_forever()?;
    Ok(String::new())
}

/// Blocks until the web bridge requests coordinated process shutdown and has
/// finished writing its response.
fn wait_for_shutdown(shutdown: &crate::web::ShutdownController) {
    while !shutdown.is_requested() {
        std::thread::sleep(Duration::from_millis(25));
    }
    for _attempt in 0..200 {
        if shutdown.response_flushed() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(50));
}

/// Stable FNV-1a hash used to isolate per-state-dir keystore namespaces.
fn state_dir_hash(path: &Path) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Runs the propagation/custody role using a loaded policy bundle in tests.
///
/// # Errors
///
/// Returns storage or DTN initialization errors.
pub fn open_custody_services(
    state_dir: &Path,
    regulatory: Option<net_air::RegulatoryProfile>,
) -> Result<WorkloadServices, DaemonError> {
    WorkloadServices::open(NodeRole::FieldRelay.profile(), Some(state_dir), regulatory)
}

/// Returns the workspace role table for diagnostics/tests.
#[must_use]
pub fn role_table() -> Vec<(&'static str, &'static str, &'static str)> {
    SelfHostRole::all()
        .into_iter()
        .map(|role| (role.key(), role.entrypoint(), role.service_asset()))
        .collect()
}

/// Ensures a role's daemon profile matches its workload scope.
///
/// # Errors
///
/// Returns [`DaemonError::RoleDenied`] when a role would expose a wrong surface.
pub fn check_role_surfaces(role: SelfHostRole) -> Result<(), DaemonError> {
    match role {
        SelfHostRole::Propagation => {
            let profile = NodeRole::FieldRelay.profile();
            for denied in [
                Surface::Plugins,
                Surface::Media,
                Surface::SiteBackend,
                Surface::TunVpn,
            ] {
                if profile.authorize_surface(denied).is_ok() {
                    return Err(DaemonError::RoleDenied(format!(
                        "field-relay unexpectedly exposes {}",
                        denied.key()
                    )));
                }
            }
            Ok(())
        }
        SelfHostRole::Relay | SelfHostRole::Transport | SelfHostRole::Bootstrap => {
            let profile = NodeRole::HeadlessRelay.profile();
            profile.authorize_surface(Surface::Relay)?;
            for denied in [Surface::Plugins, Surface::Media, Surface::SiteBackend] {
                if profile.authorize_surface(denied).is_ok() {
                    return Err(DaemonError::RoleDenied(format!(
                        "headless-relay unexpectedly exposes {}",
                        denied.key()
                    )));
                }
            }
            Ok(())
        }
        SelfHostRole::Gateway => NodeRole::Desktop
            .profile()
            .authorize_surface(Surface::SiteBackend),
        SelfHostRole::Identity => {
            let profile = NodeRole::Desktop.profile();
            profile.authorize_surface(Surface::UserIdentity)?;
            profile.authorize_surface(Surface::PersistentIdentity)
        }
        SelfHostRole::UpdateServer | SelfHostRole::TelemetryCollector => Ok(()),
    }
}

/// In-memory journal helper for role smoke tests.
#[must_use]
pub fn memory_journal() -> Box<dyn JournalStore> {
    Box::new(MemoryJournal::new())
}

/// Builds a deterministic daemon state for role tests.
///
/// # Errors
///
/// Returns daemon bootstrap errors.
pub fn smoke_state(role: SelfHostRole) -> Result<DaemonState, DaemonError> {
    let node_role = role
        .node_role()
        .ok_or_else(|| DaemonError::InvalidConfig(String::from("role is not daemon-backed")))?;
    let policy = crate::policy::PolicyEnforcer::default();
    DaemonState::bootstrap(
        node_role,
        net_config::ConfigDocument::defaults(),
        policy,
        Box::new(crate::host::MockHostNetwork::new()),
        Box::new(MemoryJournal::new()),
        Box::new(crate::obs::NoopObservability),
        None,
        0,
    )
}
