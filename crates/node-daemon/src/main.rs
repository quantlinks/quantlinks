// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `netd` command-line entry point for headless daemon start, local smoke,
//! doctor repair, and web-mode hardening configuration.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::struct_excessive_bools,
    clippy::too_many_lines,
    clippy::std_instead_of_alloc,
    reason = "CLI option fields are grouped by feature, boolean flags mirror CLI switches, and daemon startup wiring groups update-config validation"
)]

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

use net_config::ConfigLayerPaths;
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, FileJournal, IdentityBackend, InstanceLock, LocalCall,
    LocalClient, LocalEndpoint, LocalRequest, NodeRole, PlatformHostNetwork, TimeConfig,
    TimeSample, TimeSourceKind, UpdateControlConfig, load_signed_policy_bundle,
    load_trust_root_json, parse_update_channel,
};

/// Parsed CLI options.
struct Options {
    /// Node role.
    role: NodeRole,
    /// Persistent state directory.
    state_dir: PathBuf,
    /// Optional explicit local socket/pipe endpoint.
    socket: Option<String>,
    /// Optional session credential file path.
    session_file: Option<PathBuf>,
    /// Exit after one authenticated local status smoke request.
    once: bool,
    /// Enable loopback web mode.
    web: bool,
    /// Loopback web port.
    web_port: u16,
    /// Run doctor diagnostics.
    doctor: bool,
    /// Apply doctor repairs.
    repair: bool,
    /// Keep host networking in memory instead of programming the real host.
    no_host_network: bool,
    /// Optional opt-in OTLP endpoint.
    otlp_endpoint: Option<String>,
    /// Open platform gates in development builds.
    dev_gates: bool,
    /// Service manager that started this process.
    managed_by: Option<String>,
    /// Optional injected Unix time seconds.
    time_unix: Option<u64>,
    /// Optional update trust-root JSON document path.
    update_trust_root: Option<PathBuf>,
    /// Update policy-allowed release channel.
    update_channel: String,
    /// Optional allowlisted HTTP update-source base URL.
    update_source: Option<String>,
    /// Repeatable signed deployment policy bundle files.
    policy_bundles: Vec<PathBuf>,
    /// Print usage.
    help: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            role: NodeRole::HeadlessRelay,
            state_dir: PathBuf::from("quantlinks-state"),
            socket: None,
            session_file: None,
            once: false,
            web: false,
            web_port: 9_443,
            doctor: false,
            repair: false,
            no_host_network: false,
            otlp_endpoint: None,
            dev_gates: false,
            managed_by: None,
            time_unix: None,
            update_trust_root: None,
            update_channel: String::from("stable"),
            update_source: None,
            policy_bundles: Vec::new(),
            help: false,
        }
    }
}

/// Parses command-line arguments without ambient environment reads.
fn parse_args() -> Result<Options, DaemonError> {
    let mut options = Options::default();
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--headless" => {}
            "--dev-gates" => options.dev_gates = true,
            "--managed-by" => {
                let value = next_value(&mut args, "--managed-by")?;
                if !matches!(
                    value.as_str(),
                    "launchd" | "systemd" | "task_scheduler" | "detached"
                ) {
                    return Err(DaemonError::InvalidConfig(format!(
                        "unknown --managed-by value {value}"
                    )));
                }
                options.managed_by = Some(value);
            }
            "--web" => options.web = true,
            "--once" => options.once = true,
            "--doctor" => options.doctor = true,
            "--repair" => options.repair = true,
            "--no-host-network" => options.no_host_network = true,
            "--help" | "-h" => options.help = true,
            "--role" => {
                let value = next_value(&mut args, "--role")?;
                options.role = NodeRole::parse(&value)?;
            }
            "--state-dir" => {
                let value = next_value(&mut args, "--state-dir")?;
                options.state_dir = PathBuf::from(value);
            }
            "--socket" => {
                options.socket = Some(next_value(&mut args, "--socket")?);
            }
            "--session-file" => {
                let value = next_value(&mut args, "--session-file")?;
                options.session_file = Some(PathBuf::from(value));
            }
            "--web-port" => {
                let value = next_value(&mut args, "--web-port")?;
                options.web_port = value
                    .parse::<u16>()
                    .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
            }
            "--otlp-endpoint" => {
                options.otlp_endpoint = Some(next_value(&mut args, "--otlp-endpoint")?);
            }
            "--time-unix" => {
                let value = next_value(&mut args, "--time-unix")?;
                options.time_unix = Some(
                    value
                        .parse::<u64>()
                        .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?,
                );
            }
            "--update-trust-root" => {
                let value = next_value(&mut args, "--update-trust-root")?;
                options.update_trust_root = Some(PathBuf::from(value));
            }
            "--update-channel" => {
                options.update_channel = next_value(&mut args, "--update-channel")?;
            }
            "--update-source" => {
                options.update_source = Some(next_value(&mut args, "--update-source")?);
            }
            "--policy-bundle" => {
                options
                    .policy_bundles
                    .push(PathBuf::from(next_value(&mut args, "--policy-bundle")?));
            }
            other => {
                return Err(DaemonError::InvalidConfig(format!(
                    "unknown argument {other}"
                )));
            }
        }
    }
    Ok(options)
}

/// Reads the value following a flag.
fn next_value(args: &mut impl Iterator<Item = String>, flag: &str) -> Result<String, DaemonError> {
    args.next()
        .ok_or_else(|| DaemonError::InvalidConfig(format!("{flag} requires a value")))
}

/// Stable FNV-1a hash used to isolate per-state-dir keystore namespaces.
fn state_dir_hash(path: &std::path::Path) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Runs selected command mode and returns output to write to stdout.
fn run(options: &Options) -> Result<String, DaemonError> {
    if options.help {
        return Ok(String::from(
            "Usage: netd [--headless] [--web --web-port N] [--role ROLE] [--state-dir DIR] [--socket NAME] [--session-file PATH] [--once] [--doctor --repair] [--no-host-network] [--dev-gates] [--managed-by MANAGER] [--time-unix SECS] [--otlp-endpoint URL] [--policy-bundle PATH]... [--update-trust-root PATH --update-channel stable|beta|nightly] [--update-source URL]\n       netd service <ensure|install|uninstall|start|stop|restart|status|render> --state-dir DIR [options]\n",
        ));
    }
    std::fs::create_dir_all(&options.state_dir)
        .map_err(|error| DaemonError::Io(error.to_string()))?;
    let journal_path = options.state_dir.join("network-journal.json");
    if options.doctor {
        let _repair_lock = if options.repair {
            Some(InstanceLock::acquire(options.state_dir.join("netd.lock"))?)
        } else {
            None
        };
        let mut host = PlatformHostNetwork::new();
        let journal = FileJournal::new(&journal_path);
        let report = if options.repair {
            node_daemon::Doctor::repair(&mut host, &journal)?
        } else {
            node_daemon::Doctor::inspect(&host, &journal)?
        };
        return serde_json::to_string_pretty(&report)
            .map_err(|error| DaemonError::Journal(error.to_string()));
    }

    let state_hash = state_dir_hash(&options.state_dir);
    let keystore_service = format!("org.quantlinks.netd-{state_hash:016x}");
    let keystore_fallback = options.state_dir.join("keystore-fallback");
    let host: Box<dyn node_daemon::HostNetwork> = if options.no_host_network {
        Box::new(node_daemon::MockHostNetwork::new())
    } else {
        Box::new(PlatformHostNetwork::new())
    };
    let mut config = DaemonConfig::new(
        options.role,
        host,
        Box::new(FileJournal::new(&journal_path)),
    )
    .with_identity_backend(IdentityBackend::platform(
        &keystore_service,
        keystore_fallback,
    )?)
    .with_config_layers(ConfigLayerPaths::under(&options.state_dir))
    .with_state_dir(options.state_dir.clone())
    .with_instance_lock(options.state_dir.join("netd.lock"));
    if options.web {
        config = config.with_web_port(options.web_port);
    }
    if !options.policy_bundles.is_empty() {
        let mut bundles = Vec::with_capacity(options.policy_bundles.len());
        for path in &options.policy_bundles {
            bundles.push(load_signed_policy_bundle(path)?);
        }
        config = config.with_policy_bundles(bundles);
    }
    let observability_config = match &options.otlp_endpoint {
        Some(endpoint) => node_daemon::observability_config_otlp(endpoint)?,
        None => node_daemon::observability_config_disabled(),
    };
    let pipeline = node_daemon::default_observability_pipeline(observability_config)
        .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
    let bridge = if options.otlp_endpoint.is_some() {
        let transport = net_obs::HttpOtlpTransport::new(2_000)
            .map_err(|error| DaemonError::InvalidConfig(error.to_string()))?;
        node_daemon::ObservabilityBridge::with_transport(pipeline, Box::new(transport))
    } else {
        node_daemon::ObservabilityBridge::new(pipeline)
    };
    config = config.with_observability(Box::new(bridge));
    config = config.with_development_gates(options.dev_gates);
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
        config = config
            .with_time(TimeConfig::Samples {
                local_unix_ms,
                samples: vec![TimeSample::new(TimeSourceKind::Nts, 0, 250)],
            })
            .with_live_clock();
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
    let _access_services = node_daemon::access_transport::AccessServices::serve(
        &daemon,
        &options.state_dir,
        !options.once,
        emit_stderr_best_effort,
    )?;
    let session_path = options
        .session_file
        .clone()
        .unwrap_or_else(|| options.state_dir.join("netd-session.json"));
    daemon.write_session_file(&session_path)?;
    let endpoint = options.socket.as_ref().map_or_else(
        || LocalEndpoint::for_state_dir(&options.state_dir, options.role.key()),
        LocalEndpoint::new,
    );
    if !options.once {
        let server = daemon.local_server(endpoint)?;
        if options.web {
            let web = daemon.web_server()?;
            let _web_thread = std::thread::spawn(move || {
                let _result = web.serve_forever();
            });
        }
        node_daemon::serve_foreground(&daemon, server, options.managed_by.as_deref())?;
        return Ok(String::new());
    }
    let server = daemon.local_server(endpoint.clone())?;
    let handle = std::thread::spawn(move || server.accept_one());
    let request = LocalRequest::new(
        daemon.credentials().bearer_token.expose(),
        LocalCall::GetNodeStatus {
            session_chain: daemon.credentials().admin_chain.clone(),
        },
    );
    let response = LocalClient::call(&endpoint, &request)?;
    let server_result = handle
        .join()
        .map_err(|_| DaemonError::Operation(String::from("local server thread panicked")))?;
    server_result?;
    if response.ok {
        Ok(response.result_json)
    } else {
        Err(DaemonError::LocalIpc(response.error.unwrap_or_else(|| {
            String::from("local status smoke failed")
        })))
    }
}

/// Writes one line to stdout.
fn emit_stdout(text: &str) -> std::io::Result<()> {
    writeln!(std::io::stdout().lock(), "{text}")
}

/// Writes one line to stderr.
fn emit_stderr(text: &str) -> std::io::Result<()> {
    writeln!(std::io::stderr().lock(), "{text}")
}

/// Best-effort stderr line for terminal error paths.
fn emit_stderr_best_effort(text: &str) {
    match emit_stderr(text) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

/// Entry point.
fn main() -> ExitCode {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    if raw.first().map(String::as_str) == Some("service") {
        return match node_daemon::run_service_cli(raw.get(1..).unwrap_or(&[])) {
            Ok(output) => {
                if !output.is_empty() {
                    let _ignored = emit_stdout(&output);
                }
                ExitCode::SUCCESS
            }
            Err(error) => {
                emit_stderr_best_effort(&format!("netd: {error}"));
                ExitCode::from(2)
            }
        };
    }
    let options = match parse_args() {
        Ok(options) => options,
        Err(error) => {
            emit_stderr_best_effort(&format!("netd: {error}"));
            return ExitCode::from(2);
        }
    };
    match run(&options) {
        Ok(output) => {
            if !output.is_empty()
                && let Err(error) = emit_stdout(&output)
            {
                emit_stderr_best_effort(&format!("netd: {error}"));
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            emit_stderr_best_effort(&format!("netd: {error}"));
            ExitCode::FAILURE
        }
    }
}
