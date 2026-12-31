// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Tauri v2 desktop shell for the shared, unprivileged quantlinks frontend.
//!
//! The renderer holds no identity keys and receives no session token. The
//! shell's only data command is `net_api_call`, which maps the narrow JSON
//! request onto the `netctl` thin client over the local socket/Named Pipe and
//! injects the user's session file server-side. Tray state, `p2p://` deep-link
//! registration, and system notifications are wired into the native shell.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod deep_links;

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigPlanResponse, DeleteProfileResponse,
    DiagnosticsSnapshot, DoctorResponse, EmergencyStopResponse, ExplainConfigResponse,
    GetDnsPolicyResponse, GetWorkspaceResponse, IngestMessageFramesResponse, InstallPluginResponse,
    LeakTestResponse, ListDelegationsResponse, ListMessagesResponse, ListSupportBundlesResponse,
    ListWorkloadsResponse, LogTailResponse, MarkMessagesReadResponse, MessageFrame,
    MutateContactResponse, MutateWorkspaceExtrasResponse, NodeStatus, OperationHandle,
    ReadShareLinkResponse, RevokeDelegationResponse, SaveProfileResponse, SendMessageResponse,
    SetConnectivityPausedResponse, StartResourceTransferResponse, SupportAgentBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, TelemetryConsentInfo,
    TransmitMessagesResponse, UpdateDnsBlocklistResponse, UpdatePlanResponse,
    WriteSupportBundleResponse,
};
use net_local_ipc::LocalEndpoint;
use net_ui::{DiagnosticProbe, ShutdownResponse, WebApiBackend, dispatch_backend_call};
use netctl::client::DaemonClient;
use netctl::{CliErrorKind, LocalApiClient, SessionCredentials};
use tauri::Manager;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri_plugin_notification::NotificationExt;

/// Session/endpoint configuration resolved at shell launch.
#[derive(Debug, Clone)]
struct ShellConfig {
    /// Daemon state directory.
    state_dir: PathBuf,
    /// Advertised role used to derive the default local endpoint name.
    role: String,
    /// Optional explicit session credential file.
    session_file: Option<PathBuf>,
    /// Optional local service diagnostics probe URLs (`name=url`).
    diagnostic_urls: Vec<(String, String)>,
    /// Start a bundled personal node when no endpoint overrides were passed.
    auto_start: bool,
}

/// Resolves the per-user desktop state directory from platform environment values.
fn desktop_state_dir_from_env(env: impl Fn(&str) -> Option<std::ffi::OsString>) -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        if let Some(base) = env("LOCALAPPDATA").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(base).join("quantlinks"));
        }
        if let Some(base) = env("USERPROFILE").filter(|value| !value.is_empty()) {
            return Some(
                PathBuf::from(base)
                    .join("AppData")
                    .join("Local")
                    .join("quantlinks"),
            );
        }
        None
    }
    #[cfg(target_os = "macos")]
    {
        env("HOME").filter(|value| !value.is_empty()).map(|home| {
            PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("quantlinks")
        })
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(base) = env("XDG_DATA_HOME").filter(|value| !value.is_empty()) {
            return Some(PathBuf::from(base).join("quantlinks"));
        }
        env("HOME").filter(|value| !value.is_empty()).map(|home| {
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("quantlinks")
        })
    }
    #[cfg(not(any(unix, windows)))]
    {
        drop(env);
        None
    }
}

/// Returns the per-user state directory for the desktop personal node.
#[allow(
    clippy::disallowed_methods,
    reason = "the desktop shell needs the platform per-user data directory; this is app state placement, not layered node configuration"
)]
fn default_desktop_state_dir() -> PathBuf {
    desktop_state_dir_from_env(|key| std::env::var_os(key))
        .unwrap_or_else(|| PathBuf::from("quantlinks-state"))
}

/// Owns a bundled `netd` child started by the desktop shell.
#[derive(Debug)]
struct PersonalNode {
    /// Child process handle when this shell started the node.
    child: Option<Child>,
}

impl PersonalNode {
    /// Creates a handle for a pre-existing or explicitly configured node.
    const fn existing() -> Self {
        Self { child: None }
    }

    /// Terminates only the child process that this shell started.
    fn terminate(&mut self) {
        if let Some(mut child) = self.child.take() {
            if let Err(error) = child.kill() {
                eprintln!("quantlinks-desktop: could not stop personal node: {error}");
            }
            if let Err(error) = child.wait() {
                eprintln!("quantlinks-desktop: could not reap personal node: {error}");
            }
        }
    }
}

impl Drop for PersonalNode {
    fn drop(&mut self) {
        self.terminate();
    }
}

impl ShellConfig {
    fn from_process_args() -> Self {
        let mut state_dir = None;
        let mut role = None;
        let mut session_file = None;
        let mut diagnostic_urls = Vec::new();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--state-dir" => {
                    if let Some(value) = args.next() {
                        state_dir = Some(PathBuf::from(value));
                    }
                }
                "--role" => {
                    if let Some(value) = args.next() {
                        role = Some(value);
                    }
                }
                "--session-file" => {
                    if let Some(value) = args.next() {
                        session_file = Some(PathBuf::from(value));
                    }
                }
                "--diagnostics-url" => {
                    if let Some(value) = args.next()
                        && let Some((name, url)) = value.split_once('=')
                        && !name.is_empty()
                        && !url.is_empty()
                    {
                        diagnostic_urls.push((String::from(name), String::from(url)));
                    }
                }
                _ => {}
            }
        }
        let auto_start = state_dir.is_none() && role.is_none() && session_file.is_none();
        Self {
            state_dir: state_dir.unwrap_or_else(default_desktop_state_dir),
            role: role.unwrap_or_else(|| String::from("desktop")),
            session_file,
            diagnostic_urls,
            auto_start,
        }
    }

    fn credentials_path(&self) -> PathBuf {
        self.session_file
            .clone()
            .unwrap_or_else(|| self.state_dir.join("netd-session.json"))
    }
}

/// Returns the sibling `netd` binary path when packaged next to the shell.
fn sibling_netd_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let parent = exe.parent()?;
    let candidate = parent.join(format!("netd{}", std::env::consts::EXE_SUFFIX));
    candidate.is_file().then_some(candidate)
}

/// Returns true when an existing node at the configured endpoint answers.
fn existing_node_is_live(config: &ShellConfig) -> bool {
    let Ok(credentials) = netctl::SessionCredentials::load(&config.credentials_path()) else {
        return false;
    };
    let endpoint = LocalEndpoint::for_state_dir(&config.state_dir, &config.role);
    let client = LocalApiClient::new(endpoint, credentials);
    match client.get_node_status() {
        Ok(_) => true,
        Err(error) if error.kind == CliErrorKind::Connection => false,
        Err(error) if error.kind == CliErrorKind::Credentials => false,
        // A live node that rejected this session must not be replaced by a
        // second node in the same state directory.
        Err(_) => true,
    }
}

/// Opens the personal-node log file under the state directory.
fn open_personal_node_log(state_dir: &Path) -> Option<std::fs::File> {
    let log_path = state_dir.join("netd.log");
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(log_path).ok()
}

/// Starts a bundled desktop-role `netd` when no live personal node exists.
fn ensure_personal_node(config: &ShellConfig) -> (PersonalNode, Option<String>) {
    if !config.auto_start || existing_node_is_live(config) {
        return (PersonalNode::existing(), None);
    }
    let Some(netd) = sibling_netd_path() else {
        return (
            PersonalNode::existing(),
            Some(String::from(
                "no running node was found and the bundled netd binary is missing; start netd manually or reinstall the app",
            )),
        );
    };
    if let Err(error) = std::fs::create_dir_all(&config.state_dir) {
        return (
            PersonalNode::existing(),
            Some(format!(
                "cannot create personal node state directory {}: {error}",
                config.state_dir.display()
            )),
        );
    }
    let log = open_personal_node_log(&config.state_dir);
    let mut command = Command::new(&netd);
    command
        .arg("--role")
        .arg(&config.role)
        .arg("--state-dir")
        .arg(&config.state_dir)
        .stdin(Stdio::null());
    match log.as_ref().and_then(|file| file.try_clone().ok()) {
        Some(stderr) => {
            if let Some(stdout) = log {
                command.stdout(Stdio::from(stdout));
            }
            command.stderr(Stdio::from(stderr));
        }
        None => {
            command.stdout(Stdio::null()).stderr(Stdio::null());
        }
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return (
                PersonalNode::existing(),
                Some(format!(
                    "could not start personal node {}: {error}",
                    netd.display()
                )),
            );
        }
    };
    let endpoint = LocalEndpoint::for_state_dir(&config.state_dir, &config.role);
    for _attempt in 0..120_u16 {
        if let Ok(Some(status)) = child.try_wait() {
            return (
                PersonalNode::existing(),
                Some(format!(
                    "personal node exited during startup ({status}); see {}/netd.log",
                    config.state_dir.display()
                )),
            );
        }
        if let Ok(credentials) = netctl::SessionCredentials::load(&config.credentials_path()) {
            let client = LocalApiClient::new(endpoint.clone(), credentials);
            if client.get_node_status().is_ok() {
                return (PersonalNode { child: Some(child) }, None);
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if let Err(error) = child.kill() {
        eprintln!("quantlinks-desktop: could not stop slow personal node: {error}");
    }
    if let Err(error) = child.wait() {
        eprintln!("quantlinks-desktop: could not reap slow personal node: {error}");
    }
    (
        PersonalNode::existing(),
        Some(format!(
            "personal node did not become ready within 12 seconds; see {}/netd.log",
            config.state_dir.display()
        )),
    )
}

/// Cached local API client with the credential file modification time.
#[derive(Debug)]
struct CachedSession {
    /// Credential file mtime observed when this client was built.
    modified: Option<SystemTime>,
    /// Shared local API client holding loaded session credentials.
    client: Arc<LocalApiClient>,
}

/// Adapter exposing the thin `netctl` local API client to the shared dispatcher.
#[derive(Debug)]
struct ShellBackend {
    config: ShellConfig,
    session: Mutex<Option<CachedSession>>,
    startup_note: Option<String>,
    personal_node: Arc<Mutex<PersonalNode>>,
}

impl ShellBackend {
    fn new(config: ShellConfig) -> Self {
        Self {
            config,
            session: Mutex::new(None),
            startup_note: None,
            personal_node: Arc::new(Mutex::new(PersonalNode::existing())),
        }
    }

    fn with_startup_note(mut self, startup_note: Option<String>) -> Self {
        self.startup_note = startup_note;
        self
    }

    fn with_personal_node(mut self, personal_node: Arc<Mutex<PersonalNode>>) -> Self {
        self.personal_node = personal_node;
        self
    }

    fn session_mtime(&self) -> Option<SystemTime> {
        std::fs::metadata(self.config.credentials_path())
            .ok()
            .and_then(|metadata| metadata.modified().ok())
    }

    fn load_client(&self, observed: Option<SystemTime>) -> Result<Arc<LocalApiClient>, String> {
        let credentials = SessionCredentials::load(&self.config.credentials_path())
            .map_err(|error| error.to_string())?;
        let endpoint = LocalEndpoint::for_state_dir(&self.config.state_dir, &self.config.role);
        let client = Arc::new(LocalApiClient::new(endpoint, credentials));
        let modified = self.session_mtime().or(observed);
        if let Ok(mut guard) = self.session.lock() {
            *guard = Some(CachedSession {
                modified,
                client: Arc::clone(&client),
            });
        }
        Ok(client)
    }

    fn client(&self) -> Result<Arc<LocalApiClient>, String> {
        let observed = self.session_mtime();
        if let Ok(guard) = self.session.lock()
            && let Some(cached) = guard.as_ref()
            && observed.is_some()
            && cached.modified == observed
        {
            return Ok(Arc::clone(&cached.client));
        }
        self.load_client(observed)
    }

    fn invalidate_session(&self) {
        if let Ok(mut guard) = self.session.lock() {
            *guard = None;
        }
    }

    fn call<T>(
        &self,
        operation: impl Fn(&LocalApiClient) -> Result<T, netctl::CliError>,
    ) -> Result<T, String> {
        let client = self.client()?;
        match operation(client.as_ref()) {
            Ok(value) => Ok(value),
            Err(first) if first.kind == CliErrorKind::Unauthorized => {
                // Only a rejected cached session is safe to refresh and retry;
                // transport/API errors after a committed non-idempotent
                // mutation must not be replayed.
                self.invalidate_session();
                match self.client() {
                    Ok(refreshed) => {
                        operation(refreshed.as_ref()).map_err(|error| error.to_string())
                    }
                    Err(_) => Err(first.to_string()),
                }
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

impl WebApiBackend for ShellBackend {
    fn get_node_status(&self) -> Result<NodeStatus, String> {
        self.call(|client| client.get_node_status())
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, String> {
        self.call(|client| client.explain_config())
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, String> {
        self.call(|client| client.plan_config(expected_generation, desired_toml))
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, String> {
        self.call(|client| client.apply_config(expected_generation, desired_toml, idempotency_key))
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, String> {
        self.call(|client| client.plan_update(signed_manifest_json, manifest_url))
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: &str,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, String> {
        self.call(|client| {
            client.apply_update(
                signed_manifest_json,
                manifest_url,
                if artifact_path.is_empty() {
                    None
                } else {
                    Some(artifact_path)
                },
                artifact_url,
                idempotency_key,
            )
        })
    }

    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, String> {
        self.call(|client| client.diagnostics())
    }

    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, String> {
        self.call(|client| client.prepare_support_bundle())
    }

    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, String> {
        self.call(|client| {
            client.write_support_bundle(reviewer, expected_digest_hex, idempotency_key)
        })
    }

    fn grant_telemetry_consent(
        &self,
        private_export: bool,
        public_publish: bool,
        public_fields: &[String],
        expires_at_ms: u64,
        owner_step_up: bool,
        authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, String> {
        self.call(|client| {
            client.grant_telemetry_consent(
                private_export,
                public_publish,
                public_fields,
                expires_at_ms,
                owner_step_up,
                authorization_expires_at_ms,
            )
        })
    }

    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, String> {
        self.call(|client| client.revoke_telemetry_consent())
    }

    fn list_support_bundles(&self, reader_hex: &str) -> Result<ListSupportBundlesResponse, String> {
        self.call(|client| client.list_support_bundles(reader_hex))
    }

    fn read_support_bundle_as_agent(
        &self,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, String> {
        self.call(|client| client.read_support_bundle_as_agent(reader_hex, bundle_id_hex))
    }

    fn create_support_invite(
        &self,
        recipient_hex: &str,
        verification_code: u32,
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        self.call(|client| {
            client.create_support_invite(recipient_hex, verification_code, ttl_seconds)
        })
    }

    fn authorize_support_reader(
        &self,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        self.call(|client| client.authorize_support_reader(reader_hex, scopes, ttl_seconds))
    }

    fn revoke_support_reader(
        &self,
        reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, String> {
        self.call(|client| client.revoke_support_reader(reader_hex))
    }

    fn diagnostic_probes(&self) -> Result<Vec<DiagnosticProbe>, String> {
        let mut probes = Vec::new();
        for (name, url) in &self.config.diagnostic_urls {
            probes.push(probe_url(name, url));
        }
        Ok(probes)
    }

    fn get_workspace(&self) -> Result<GetWorkspaceResponse, String> {
        self.call(|client| client.get_workspace())
    }

    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        endpoint: &str,
        idempotency_key: &str,
    ) -> Result<MutateContactResponse, String> {
        self.call(|client| {
            client.mutate_contact(
                action,
                peer,
                petname,
                claimed_name,
                endpoint,
                idempotency_key,
            )
        })
    }

    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        idempotency_key: &str,
    ) -> Result<SaveProfileResponse, String> {
        self.call(|client| client.save_profile(name, description, toml, idempotency_key))
    }

    fn delete_profile(
        &self,
        name: &str,
        idempotency_key: &str,
    ) -> Result<DeleteProfileResponse, String> {
        self.call(|client| client.delete_profile(name, idempotency_key))
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<SetConnectivityPausedResponse, String> {
        self.call(|client| client.set_connectivity_paused(paused, reason, idempotency_key))
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "bridge method mirrors request fields for workspace extras"
    )]
    fn read_share_link(&self, id: &str, max_bytes: u64) -> Result<ReadShareLinkResponse, String> {
        self.call(|client| client.read_share_link(id, max_bytes))
    }

    fn start_resource_transfer(
        &self,
        destination_hex: &str,
        content: &[u8],
    ) -> Result<StartResourceTransferResponse, String> {
        self.call(|client| client.start_resource_transfer(destination_hex, content))
    }

    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
        idempotency_key: &str,
    ) -> Result<net_api::WorkflowCallResponse, String> {
        self.call(|client| client.workflow_call(operation, args_json, payload, idempotency_key))
    }

    fn install_plugin(
        &self,
        manifest_path: &str,
        wasm_path: &str,
        token_chain_hex: &[String],
        idempotency_key: &str,
    ) -> Result<InstallPluginResponse, String> {
        self.call(|client| {
            client.install_plugin(manifest_path, wasm_path, token_chain_hex, idempotency_key)
        })
    }

    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, String> {
        self.call(|client| client.get_dns_policy())
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        idempotency_key: &str,
    ) -> Result<UpdateDnsBlocklistResponse, String> {
        self.call(|client| {
            client.update_dns_blocklist(blocklist_text, allowlist_text, idempotency_key)
        })
    }

    fn mutate_workspace_extras(
        &self,
        action: &str,
        id: &str,
        kind: &str,
        target: &str,
        label: &str,
        name: &str,
        conflict_policy: &str,
        expires_at_ms: u64,
        resolution: &str,
        idempotency_key: &str,
    ) -> Result<MutateWorkspaceExtrasResponse, String> {
        self.call(|client| {
            client.mutate_workspace_extras(
                action,
                id,
                kind,
                target,
                label,
                name,
                conflict_policy,
                expires_at_ms,
                resolution,
                idempotency_key,
            )
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, String> {
        self.call(|client| client.list_workloads())
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<OperationHandle, String> {
        self.call(|client| client.workload_action(workload_id, action, idempotency_key))
    }

    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, String> {
        self.call(|client| client.get_operation(operation_id))
    }

    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, String> {
        self.call(|client| client.emergency_stop(reason, idempotency_key))
    }

    fn shutdown(&self) -> Result<ShutdownResponse, String> {
        let mut steps = Vec::new();
        match self
            .call(|client| client.emergency_stop("shutdown from desktop UI", "desktop-shutdown"))
        {
            Ok(response) => steps.extend(response.steps),
            Err(error) => steps.push(format!("emergency_stop={error}")),
        }
        let Ok(mut node) = self.personal_node.lock() else {
            return Err(String::from("personal node lock is poisoned"));
        };
        let owned_child = node.child.is_some();
        node.terminate();
        steps.push(if owned_child {
            String::from("personal_node")
        } else {
            String::from("external_node_stopped")
        });
        Ok(ShutdownResponse {
            completed: true,
            steps,
        })
    }

    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, String> {
        self.call(|client| client.log_tail(max_lines))
    }

    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, String> {
        self.call(|client| client.subscribe(after_sequence))
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, String> {
        self.call(|client| client.doctor(repair))
    }

    fn list_delegations(&self) -> Result<ListDelegationsResponse, String> {
        self.call(|client| client.list_delegations())
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, String> {
        self.call(|client| client.revoke_delegation(delegation_id, idempotency_key))
    }

    fn leak_test(&self) -> Result<LeakTestResponse, String> {
        self.call(|client| client.leak_test())
    }

    fn send_message(
        &self,
        destination: &str,
        body: &str,
        expires_in_secs: u64,
    ) -> Result<SendMessageResponse, String> {
        self.call(|client| client.send_message(destination, body, expires_in_secs))
    }

    fn list_messages(&self) -> Result<ListMessagesResponse, String> {
        self.call(|client| client.list_messages())
    }

    fn mark_messages_read(
        &self,
        message_ids: &[String],
    ) -> Result<MarkMessagesReadResponse, String> {
        self.call(|client| client.mark_messages_read(message_ids))
    }

    fn transmit_messages(
        &self,
        now_ms: u64,
        max_frames: u32,
    ) -> Result<TransmitMessagesResponse, String> {
        self.call(|client| client.transmit_messages(now_ms, max_frames))
    }

    fn ingest_message_frames(
        &self,
        frames: &[MessageFrame],
        now_ms: u64,
    ) -> Result<IngestMessageFramesResponse, String> {
        self.call(|client| client.ingest_message_frames(frames, now_ms))
    }
}

fn probe_connect_host(authority: &str) -> String {
    if let Some(rest) = authority.strip_prefix('[') {
        if let Some((addr, port)) = rest.split_once("]:") {
            return format!("[{addr}]:{port}");
        }
        if let Some(addr) = rest.strip_suffix(']') {
            return format!("[{addr}]:80");
        }
    }
    if authority
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()))
    {
        String::from(authority)
    } else {
        format!("{authority}:80")
    }
}

/// Probes one bounded local HTTP diagnostics endpoint.
fn probe_url(name: &str, url: &str) -> DiagnosticProbe {
    let Some(rest) = url.strip_prefix("http://") else {
        return DiagnosticProbe::new(name, url, false, 0, "", "probe URL must use http://");
    };
    let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
    if authority.is_empty() {
        return DiagnosticProbe::new(name, url, false, 0, "", "missing probe host");
    }
    let host = probe_connect_host(authority);
    let request_path = if path.is_empty() {
        String::from("/")
    } else {
        format!("/{path}")
    };
    let timeout = Duration::from_millis(2_000);
    let Ok(addrs) = host.to_socket_addrs() else {
        return DiagnosticProbe::new(name, url, false, 0, "", &format!("connect {host} failed"));
    };
    let mut stream = None;
    for addr in addrs {
        if let Ok(connected) = TcpStream::connect_timeout(&addr, timeout) {
            stream = Some(connected);
            break;
        }
    }
    let Some(mut stream) = stream else {
        return DiagnosticProbe::new(name, url, false, 0, "", &format!("connect {host} failed"));
    };
    let _read_timeout = stream.set_read_timeout(Some(timeout));
    let _write_timeout = stream.set_write_timeout(Some(timeout));
    let request = format!(
        "GET {request_path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n\r\n"
    );
    if stream.write_all(request.as_bytes()).is_err() {
        return DiagnosticProbe::new(name, url, false, 0, "", "probe request write failed");
    }
    let mut response = Vec::new();
    let mut chunk = [0_u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => {
                let bytes = chunk.get(..read).unwrap_or(&[]);
                response.extend_from_slice(bytes);
                if response.len() >= 131_072 {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    let text = String::from_utf8_lossy(&response);
    let Some((head, body)) = text.split_once("\r\n\r\n") else {
        return DiagnosticProbe::new(name, url, false, 0, "", "malformed probe response");
    };
    let status = head
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|value| value.parse::<u16>().ok())
        .unwrap_or(0);
    let ok = (200..300).contains(&status);
    let bounded_body: String = body.chars().take(65_536).collect();
    DiagnosticProbe::new(name, url, ok, status, &bounded_body, "")
}

/// Returns shell/application metadata for the diagnostics panel.
fn shell_info(backend: &ShellBackend) -> serde_json::Value {
    serde_json::json!({
        "name": "quantlinks-desktop",
        "version": env!("CARGO_PKG_VERSION"),
        "target": format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH),
        "state_dir": backend.config.state_dir.display().to_string(),
        "role": backend.config.role,
        "session_file": backend.config.credentials_path().display().to_string(),
        "diagnostic_probe_count": backend.config.diagnostic_urls.len(),
        "startup_note": backend.startup_note,
    })
}

/// Read-only Tauri command returning shell application metadata.
#[tauri::command]
fn shell_diagnostics(
    state: tauri::State<'_, Arc<ShellBackend>>,
) -> Result<serde_json::Value, String> {
    Ok(shell_info(state.inner()))
}

/// Derives connection state for the tray/menu-bar icon from node status.
fn connection_state_from_status(status: &serde_json::Value, has_live_path: bool) -> &'static str {
    let compliant = status
        .get("duty_cycle_compliant")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(true);
    let peers = status
        .get("active_peers")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    if !compliant {
        "degraded"
    } else if peers == 0 {
        "blocked"
    } else if has_live_path {
        "direct"
    } else {
        "relay"
    }
}

fn apply_peer_path_events(
    live: &mut std::collections::BTreeSet<String>,
    events: &serde_json::Value,
) {
    let Some(items) = events.as_array() else {
        return;
    };
    for event in items {
        let Some(peer_path) = event.get("peer_path") else {
            continue;
        };
        let peer = peer_path
            .get("peer_id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let path = peer_path
            .get("path_id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let kind = peer_path
            .get("kind")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let key = format!("{peer}:{path}");
        match kind {
            "removed" => {
                live.remove(&key);
            }
            "added" | "migrated" => {
                live.insert(key);
            }
            _ => {}
        }
    }
}

/// Updates the tray connection-state icon and tooltip after status calls.
fn update_tray_connection(app: &tauri::AppHandle, state: &str) {
    if let Some(tray) = app.tray_by_id("connection") {
        if let Some(image) = tray_image(state) {
            let _icon_set = tray.set_icon(Some(image));
        }
        let _tooltip = tray.set_tooltip(Some(format!("quantlinks: {state}")));
    }
}

/// Updates tray tooltip with compact host CPU/memory diagnostics.
fn update_tray_diagnostics(app: &tauri::AppHandle, snapshot: &serde_json::Value) {
    let Some(tray) = app.tray_by_id("connection") else {
        return;
    };
    let metrics = snapshot
        .get("metrics")
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();
    let metric = |name: &str| -> Option<u64> {
        metrics
            .iter()
            .find(|item| item.get("name").and_then(serde_json::Value::as_str) == Some(name))
            .and_then(|item| item.get("value"))
            .and_then(serde_json::Value::as_str)
            .and_then(|value| value.parse::<u64>().ok())
    };
    let cpu = metric("host_cpu_usage_permille").map(|value| value / 10);
    let used = metric("host_memory_used_bytes");
    let total = metric("host_memory_total_bytes");
    let summary = match (cpu, used, total) {
        (Some(cpu), Some(used), Some(total)) => {
            format!("quantlinks: cpu {cpu}% · memory {used}/{total} bytes")
        }
        (Some(cpu), _, _) => format!("quantlinks: cpu {cpu}%"),
        _ => String::from("quantlinks: diagnostics ready"),
    };
    let _tooltip = tray.set_tooltip(Some(summary));
}

/// Narrow IPC command: the renderer speaks only `net-api` methods through the
/// shell bridge and never receives the bearer token or session chain.
#[derive(Debug)]
struct TrayConnection {
    state: String,
    status: Option<serde_json::Value>,
    live_paths: std::collections::BTreeSet<String>,
}

fn refresh_tray_connection(app: &tauri::AppHandle, tray_state: &Mutex<TrayConnection>) {
    let next = {
        let Ok(current) = tray_state.lock() else {
            return;
        };
        let Some(status) = current.status.as_ref() else {
            return;
        };
        String::from(connection_state_from_status(
            status,
            !current.live_paths.is_empty(),
        ))
    };
    let changed = match tray_state.lock() {
        Ok(mut current) => {
            let changed = current.state != next;
            current.state = next.clone();
            changed
        }
        Err(_poisoned) => false,
    };
    update_tray_connection(app, &next);
    if changed && (next == "degraded" || next == "blocked") {
        let _shown = app
            .notification()
            .builder()
            .title("quantlinks")
            .body(format!("Connection state changed: {next}"))
            .show();
    }
}

/// Runs an owner command in process. Passphrases never touch the disk.
fn run_owner_cli(
    state_dir: &Path,
    args: &[String],
    passphrase: Option<&str>,
    save_to: Option<&Path>,
) -> Result<String, String> {
    let embedded = net_accessctl::Embedded {
        passphrase,
        ..net_accessctl::Embedded::default()
    };
    match save_to {
        Some(dir) => net_accessctl::run_saving(state_dir, args, &embedded, dir)
            .map(|path| serde_json::json!({ "saved": path.to_string_lossy() }).to_string()),
        None => net_accessctl::run_embedded(state_dir, args, &embedded),
    }
    .map_err(|error| error.to_string())
}

/// Owner-device directory for personal keys, beside the daemon state.
fn identity_home(state_dir: &Path) -> PathBuf {
    let mut name = state_dir.file_name().unwrap_or_default().to_os_string();
    name.push("-identity");
    state_dir.with_file_name(name)
}

/// One allowlisted owner command prepared for execution.
#[derive(Debug, Default)]
struct OwnerCall {
    args: Vec<String>,
    passphrase: Option<String>,
    owner_passphrase: Option<String>,
    input: Option<String>,
}

impl OwnerCall {
    fn option(&mut self, name: &str, value: &str) {
        self.args.push(format!("--{name}"));
        self.args.push(value.to_owned());
    }
}

/// Reads a required text parameter that cannot be mistaken for an option.
fn owner_text(params: &serde_json::Value, key: &str) -> Result<String, String> {
    match params.get(key).and_then(serde_json::Value::as_str) {
        Some(value) if !value.is_empty() && value.len() <= 256 && !value.starts_with('-') => {
            Ok(value.to_owned())
        }
        _ => Err(format!("missing or invalid owner access parameter {key}")),
    }
}

fn owner_secret(params: &serde_json::Value, key: &str) -> Option<String> {
    params
        .get(key)
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn owner_flag(params: &serde_json::Value, key: &str) -> bool {
    params.get(key).and_then(serde_json::Value::as_bool) == Some(true)
}

fn owner_input(params: &serde_json::Value) -> Result<String, String> {
    match params.get("request").and_then(serde_json::Value::as_str) {
        Some(value) if value.len() <= 64 * 1024 => Ok(value.to_owned()),
        _ => Err(String::from("missing or oversized device request")),
    }
}

/// Maps the identity and review methods. Paths are fixed by the shell.
fn owner_call(
    state_dir: &Path,
    method: &str,
    params: &serde_json::Value,
) -> Result<Option<OwnerCall>, String> {
    let mut call = OwnerCall {
        args: vec![method.to_owned()],
        ..OwnerCall::default()
    };
    let mut signs = true;
    match method {
        "approve-operation" | "deny-operation" => {
            call.args.push(owner_text(params, "id")?);
            call.option("digest", &owner_text(params, "digest")?);
            call.passphrase = Some(
                owner_secret(params, "passphrase")
                    .ok_or_else(|| String::from("missing owner access parameter passphrase"))?,
            );
            return Ok(Some(call));
        }
        "telemetry-approve" => {
            call.args.push(owner_text(params, "challenge")?);
            if owner_flag(params, "enroll") {
                call.args.push(String::from("--enroll"));
            }
            if owner_flag(params, "privateExport") {
                call.args.push(String::from("--private-export"));
            }
            if owner_flag(params, "publicPublish") {
                call.args.push(String::from("--public-publish"));
            }
            if let Some(fields) = params.get("fields").and_then(serde_json::Value::as_array) {
                let fields = fields
                    .iter()
                    .map(|field| {
                        field
                            .as_str()
                            .filter(|f| f.chars().all(|c| c.is_ascii_lowercase() || c == '_'))
                            .ok_or_else(|| String::from("invalid telemetry field"))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                call.option("fields", &fields.join(","));
            }
            if let Some(seconds) = params.get("seconds").and_then(serde_json::Value::as_u64) {
                call.option("seconds", &seconds.to_string());
            }
            call.passphrase = Some(
                owner_secret(params, "passphrase")
                    .ok_or_else(|| String::from("missing owner access parameter passphrase"))?,
            );
            return Ok(Some(call));
        }
        "directories" | "pending-operations" | "grants" | "settings" | "delivery" => {
            return Ok(Some(call));
        }
        "presence-set" => {
            call.args.push(String::from("-"));
            call.input = Some(
                serde_json::json!({
                    "enrollment": owner_flag(params, "enrollment"),
                    "grant_requests": owner_flag(params, "grant_requests"),
                    "invitation_requests": owner_flag(params, "invitation_requests"),
                })
                .to_string(),
            );
            call.passphrase = Some(
                owner_secret(params, "passphrase")
                    .ok_or_else(|| String::from("missing owner access parameter passphrase"))?,
            );
            return Ok(Some(call));
        }
        "device-inspect" => {
            call.args.push(String::from("-"));
            call.input = Some(owner_input(params)?);
            return Ok(Some(call));
        }
        "identity-show" => signs = false,
        "identity-init" | "device-request" | "device-remove" => {
            call.args.push(owner_text(params, "deviceId")?);
        }
        "device-enroll" | "device-recover" => {
            if method == "device-recover" {
                if !owner_flag(params, "acknowledged") {
                    return Err(String::from("recovery must be acknowledged"));
                }
                call.args.push(String::from("--acknowledge-prior-content"));
            }
            if method == "device-enroll" || owner_secret(params, "request").is_some() {
                call.args.push(String::from("-"));
                call.input = Some(owner_input(params)?);
                call.option("fingerprint", &owner_text(params, "fingerprint")?);
                if owner_flag(params, "allowNode") {
                    call.args.push(String::from("--allow-node"));
                }
            }
        }
        "identity-publish" => {
            call.args.push(String::from("--attach"));
            call.owner_passphrase = owner_secret(params, "ownerPassphrase");
        }
        _ => return Ok(None),
    }
    call.option("home", &identity_home(state_dir).to_string_lossy());
    if signs {
        call.passphrase = Some(
            owner_secret(params, "passphrase")
                .ok_or_else(|| String::from("missing owner access parameter passphrase"))?,
        );
    }
    Ok(Some(call))
}

fn run_owner_call(state_dir: &Path, call: &OwnerCall) -> Result<String, String> {
    let embedded = net_accessctl::Embedded {
        passphrase: call.passphrase.as_deref(),
        owner_passphrase: call.owner_passphrase.as_deref(),
        input: call.input.as_deref(),
    };
    net_accessctl::run_embedded(state_dir, &call.args, &embedded).map_err(|error| error.to_string())
}

#[tauri::command]
async fn owner_access_call(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<ShellBackend>>,
    method: String,
    params: serde_json::Value,
) -> Result<String, String> {
    let backend = Arc::clone(state.inner());
    // Key derivation is slow, so keep it off the interface thread.
    tauri::async_runtime::spawn_blocking(move || {
        let state_dir = backend.config.state_dir.as_path();
        match method.as_str() {
            "overview" => {
                let reply = backend.workflow_call("owner.get", "{}", &[], "")?;
                owner_overview(state_dir, &reply.result_json)
            }
            "invite" | "enroll-service" => {
                let dir = app
                    .path()
                    .download_dir()
                    .ok()
                    .filter(|dir| dir.is_dir())
                    .unwrap_or_else(|| identity_home(state_dir));
                owner_access_run(state_dir, &method, &params, Some(&dir))
            }
            _ => owner_access_run(state_dir, &method, &params, None),
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Shapes the daemon's owner overview for the pairing panel.
fn owner_overview(state_dir: &Path, reply: &str) -> Result<String, String> {
    let mut daemon: serde_json::Value =
        serde_json::from_str(reply).map_err(|error| error.to_string())?;
    let mut view = serde_json::json!({ "stateDir": state_dir.to_string_lossy(), "ready": false });
    if daemon["ready"] != true {
        if daemon["configured"] == true {
            return Err(String::from(
                "cannot reach access on this node; check that netd is running",
            ));
        }
        return Ok(view.to_string());
    }
    view["ready"] = true.into();
    view["listen"] = daemon["listen"].as_str().unwrap_or_default().into();
    for key in ["owner", "pending", "grants", "presence", "endpoint"] {
        view[key] = daemon[key].take();
    }
    Ok(view.to_string())
}

fn owner_access_run(
    state_dir: &Path,
    method: &str,
    params: &serde_json::Value,
    save_to: Option<&Path>,
) -> Result<String, String> {
    static SERIAL: Mutex<()> = Mutex::new(());
    let _serial = SERIAL
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(call) = owner_call(state_dir, method, params)? {
        return run_owner_call(state_dir, &call);
    }
    let text = |key: &str| -> Result<&str, String> {
        params
            .get(key)
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| format!("missing owner access parameter {key}"))
    };
    let mut args: Vec<String> = Vec::new();
    let mut passphrase: Option<&str> = None;
    match method {
        "status" => args.push(String::from("status")),
        "init" => {
            args.push(String::from("init"));
            passphrase = Some(text("passphrase")?);
        }
        "pending" => args.push(String::from("pending")),
        "services" => args.push(String::from("services")),
        "invitations" => args.push(String::from("invitations")),
        "deny" => {
            args.push(String::from("deny"));
            args.push(text("pendingId")?.to_owned());
        }
        "remote-status" => args.push(String::from("remote-status")),
        "remote-disable" => {
            args.push(String::from("remote-disable"));
            passphrase = Some(text("passphrase")?);
        }
        "remote-enable" => {
            args.push(String::from("remote-enable"));
            args.push(text("listen")?.to_owned());
            passphrase = Some(text("passphrase")?);
        }
        "approve" => {
            args.push(String::from("approve"));
            args.push(text("pendingId")?.to_owned());
            let grants = params
                .get("grants")
                .and_then(serde_json::Value::as_array)
                .ok_or_else(|| String::from("missing owner access grants"))?
                .iter()
                .map(|value| {
                    value
                        .as_str()
                        .map(str::to_owned)
                        .ok_or_else(|| String::from("invalid grant specification"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            for grant in grants {
                args.push(String::from("--grant"));
                args.push(grant);
            }
            if let Some(days) = params.get("days").and_then(serde_json::Value::as_u64) {
                args.push(String::from("--days"));
                args.push(days.to_string());
            }
            passphrase = Some(text("passphrase")?);
        }
        "revoke" => {
            args.push(String::from("revoke"));
            args.push(text("grantId")?.to_owned());
            passphrase = Some(text("passphrase")?);
        }
        "invite" => {
            args.push(String::from("invite"));
            args.push(text("endpoint")?.to_owned());
            if let Some(seconds) = params.get("seconds").and_then(serde_json::Value::as_u64) {
                args.push(String::from("--seconds"));
                args.push(seconds.to_string());
            }
            passphrase = Some(text("passphrase")?);
        }
        "enroll-service" => {
            args.push(String::from("enroll-service"));
            args.push(text("mailbox")?.to_owned());
            passphrase = Some(text("passphrase")?);
        }
        _ => return Err(String::from("unknown owner access method")),
    }
    run_owner_cli(state_dir, &args, passphrase, save_to)
}

#[tauri::command]
async fn net_api_call(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<ShellBackend>>,
    tray_state: tauri::State<'_, Arc<Mutex<TrayConnection>>>,
    method: String,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let subscribe_after = params
        .get("after_sequence")
        .and_then(serde_json::Value::as_u64)
        .unwrap_or(0);
    let backend = Arc::clone(state.inner());
    let method_for_call = method.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        dispatch_backend_call(backend.as_ref(), &method_for_call, &params)
    })
    .await
    .map_err(|error| error.to_string())??;
    if method == "status" {
        if let Ok(mut current) = tray_state.lock() {
            current.status = Some(result.clone());
        }
        refresh_tray_connection(&app, tray_state.inner());
    }
    if method == "subscribe" {
        if let Ok(mut current) = tray_state.lock() {
            if subscribe_after == 0 {
                current.live_paths.clear();
            }
            apply_peer_path_events(&mut current.live_paths, &result);
        }
        refresh_tray_connection(&app, tray_state.inner());
    }
    if method == "diagnostics" {
        update_tray_diagnostics(&app, &result);
    }
    if method == "emergency_stop" {
        let completed = result
            .get("completed")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let identity_preserved = result
            .get("identity_preserved")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let ledger_preserved = result
            .get("ledger_preserved")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        let body = if completed && identity_preserved && ledger_preserved {
            String::from("Emergency stop completed; identity and regulatory ledger preserved.")
        } else if completed {
            format!(
                "Emergency stop completed; identity preserved: {identity_preserved}, regulatory ledger preserved: {ledger_preserved}."
            )
        } else {
            String::from("Emergency stop incomplete; check diagnostics before retrying.")
        };
        let _shown = app
            .notification()
            .builder()
            .title("quantlinks")
            .body(body)
            .show();
    }
    if method == "shutdown" {
        let exit_app = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(250));
            exit_app.exit(0);
        });
    }
    Ok(result)
}

fn tray_image(state: &str) -> Option<tauri::image::Image<'static>> {
    let bytes: &'static [u8] = match state {
        "direct" => include_bytes!("../icons/tray-direct.png"),
        "degraded" => include_bytes!("../icons/tray-degraded.png"),
        "blocked" => include_bytes!("../icons/tray-blocked.png"),
        _ => include_bytes!("../icons/tray-relay.png"),
    };
    tauri::image::Image::from_bytes(bytes).ok()
}

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _shown = window.show();
        let _focused = window.set_focus();
    }
}

/// Shows the main window and queues one `p2p://` link for the renderer.
fn deliver_deep_link(app: &tauri::AppHandle, url: &str) {
    deep_links::deliver(app, url);
}

#[cfg(target_os = "macos")]
fn register_launch_daemon() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let Some(macos_dir) = exe.parent() else {
        return;
    };
    let helper = macos_dir.join("../Helpers/quantlinks-daemon-registrar");
    if helper.is_file() {
        let _status = std::process::Command::new(helper).arg("register").status();
    }
}

fn main() {
    if std::env::args().any(|arg| arg == "--help" || arg == "-h") {
        println!(
            "Usage: quantlinks-desktop [--state-dir DIR] [--role ROLE] [--session-file PATH] [--diagnostics-url NAME=URL] [--diagnostics-smoke]\nRuns the quantlinks desktop control-plane shell over the local netctl socket/Named Pipe."
        );
        return;
    }
    if std::env::args().any(|arg| arg == "--version") {
        println!("quantlinks-desktop {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let config = ShellConfig::from_process_args();
    #[cfg(target_os = "macos")]
    register_launch_daemon();
    if std::env::args().any(|arg| arg == "--diagnostics-smoke") {
        let backend = Arc::new(ShellBackend::new(config));
        let daemon = dispatch_backend_call(backend.as_ref(), "diagnostics", &serde_json::json!({}));
        let probes = dispatch_backend_call(
            backend.as_ref(),
            "diagnostic_probes",
            &serde_json::json!({}),
        )
        .unwrap_or_else(|_| serde_json::json!([]));
        let ok = daemon.is_ok();
        let output = serde_json::json!({
            "ok": ok,
            "shell": shell_info(&backend),
            "daemon": match daemon {
                Ok(value) => value,
                Err(error) => serde_json::json!({"error": error}),
            },
            "probes": probes,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&output)
                .unwrap_or_else(|_| String::from("{\"ok\":false}"))
        );
        if !ok {
            std::process::exit(1);
        }
        return;
    }

    let (personal_node, startup_note) = ensure_personal_node(&config);
    if let Some(note) = &startup_note {
        eprintln!("quantlinks-desktop: {note}");
    }
    let personal_node = Arc::new(Mutex::new(personal_node));
    let backend = Arc::new(
        ShellBackend::new(config)
            .with_startup_note(startup_note)
            .with_personal_node(Arc::clone(&personal_node)),
    );

    let app = tauri::Builder::default()
        .manage(Arc::clone(&backend))
        .manage(Arc::new(Mutex::new(TrayConnection {
            state: String::from("relay"),
            status: None,
            live_paths: std::collections::BTreeSet::new(),
        })))
        .plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            show_main_window(app);
            for argument in argv {
                if argument.starts_with("p2p://") {
                    deliver_deep_link(app, &argument);
                }
            }
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(deep_links::plugin())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![
            net_api_call,
            shell_diagnostics,
            owner_access_call,
            install_app_menu
        ])
        .on_menu_event(|app, event| {
            let id = event.id().as_ref();
            if let Some(command) = id.strip_prefix("cmd:")
                && let Some(window) = app.get_webview_window("main")
                && let Ok(payload) = serde_json::to_string(command)
            {
                if let Err(error) =
                    window.eval(&format!("window.quantlinksMenuCommand?.({payload})"))
                {
                    eprintln!("native menu command could not reach the renderer: {error}");
                }
            }
        })
        .setup(|app| {
            let show = MenuItem::with_id(app, "show", "Show quantlinks", true, None::<&str>)?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &quit])?;
            let icon = tray_image("relay").ok_or("tray icon could not be decoded")?;
            let _tray = TrayIconBuilder::with_id("connection")
                .icon(icon)
                .menu(&menu)
                .tooltip("quantlinks: relay")
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main_window(app),
                    "quit" => app.exit(0),
                    _other => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        show_main_window(tray.app_handle());
                    }
                })
                .build(app)?;
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("failed to build quantlinks desktop shell");
    app.run(move |_app_handle, event| {
        if matches!(event, tauri::RunEvent::Exit)
            && let Ok(mut node) = personal_node.lock()
        {
            node.terminate();
        }
    });
}

/// Installs a native menu bar from the renderer command-registry model.
///
/// The renderer owns command labels, placement, and accelerators. Native
/// predefined items (editing, window, and quit) remain OS-provided. Application
/// commands are forwarded back to the renderer by their registry id so there
/// is a single command implementation.
#[tauri::command]
fn install_app_menu(app: tauri::AppHandle, model: serde_json::Value) -> Result<(), String> {
    let specs = model
        .get("menus")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "menu model is missing menus".to_owned())?;
    let menu = Menu::new(&app).map_err(|error| error.to_string())?;
    for spec in specs {
        let label = spec
            .get("label")
            .and_then(serde_json::Value::as_str)
            .ok_or_else(|| "menu is missing a label".to_owned())?;
        let submenu = Submenu::new(&app, label, true).map_err(|error| error.to_string())?;
        let items = spec
            .get("items")
            .and_then(serde_json::Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[]);
        for item in items {
            let kind = item
                .get("kind")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            let item_label = item
                .get("label")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("");
            match kind {
                "separator" => {
                    let native =
                        PredefinedMenuItem::separator(&app).map_err(|error| error.to_string())?;
                    submenu.append(&native).map_err(|error| error.to_string())?;
                }
                "native" => {
                    let id = item
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    let native = match id {
                        "undo" => PredefinedMenuItem::undo(&app, Some(item_label)),
                        "redo" => PredefinedMenuItem::redo(&app, Some(item_label)),
                        "cut" => PredefinedMenuItem::cut(&app, Some(item_label)),
                        "copy" => PredefinedMenuItem::copy(&app, Some(item_label)),
                        "paste" => PredefinedMenuItem::paste(&app, Some(item_label)),
                        "select_all" => PredefinedMenuItem::select_all(&app, Some(item_label)),
                        "minimize" => PredefinedMenuItem::minimize(&app, Some(item_label)),
                        "zoom" => PredefinedMenuItem::maximize(&app, Some(item_label)),
                        "close_window" => PredefinedMenuItem::close_window(&app, Some(item_label)),
                        "quit" => PredefinedMenuItem::quit(&app, Some(item_label)),
                        _ => continue,
                    }
                    .map_err(|error| error.to_string())?;
                    submenu.append(&native).map_err(|error| error.to_string())?;
                }
                "command" => {
                    let id = item
                        .get("id")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("");
                    if id.is_empty() {
                        continue;
                    }
                    let accelerator = item.get("accelerator").and_then(serde_json::Value::as_str);
                    let native =
                        MenuItem::with_id(&app, format!("cmd:{id}"), item_label, true, accelerator)
                            .map_err(|error| error.to_string())?;
                    submenu.append(&native).map_err(|error| error.to_string())?;
                }
                _ => {}
            }
        }
        menu.append(&submenu).map_err(|error| error.to_string())?;
    }
    app.set_menu(menu).map_err(|error| error.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{apply_peer_path_events, desktop_state_dir_from_env, owner_call, probe_url};

    #[test]
    fn approval_calls_carry_the_reviewed_digest_and_a_passphrase() {
        use serde_json::json;
        let state = std::path::Path::new("/data/quantlinks");
        let call = owner_call(
            state,
            "approve-operation",
            &json!({"id": "ab", "digest": "cd", "passphrase": "secret-pass"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(call.args, ["approve-operation", "ab", "--digest", "cd"]);
        assert_eq!(call.passphrase.as_deref(), Some("secret-pass"));
        assert!(
            owner_call(
                state,
                "deny-operation",
                &json!({"id": "ab", "passphrase": "x"})
            )
            .is_err()
        );
        assert!(
            owner_call(
                state,
                "approve-operation",
                &json!({"id": "ab", "digest": "cd"})
            )
            .is_err()
        );
        assert!(run_missing(state));
    }

    #[test]
    fn onboarding_calls_are_mapped_and_documents_saved() {
        use serde_json::json;
        let dir = std::env::temp_dir().join(format!("ql-shell-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let view: serde_json::Value =
            serde_json::from_str(&super::owner_overview(&dir, r#"{"ready":false}"#).unwrap())
                .unwrap();
        assert_eq!(view["ready"], false);
        assert!(
            owner_access_dispatch(&dir, "init", &json!({}))
                .is_err_and(|error| error.contains("passphrase"))
        );
        let call = owner_call(
            &dir,
            "presence-set",
            &json!({"grant_requests": true, "passphrase": "x"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(call.args, ["presence-set", "-"]);
        let policy: serde_json::Value = serde_json::from_str(&call.input.unwrap()).unwrap();
        assert_eq!(
            policy,
            json!({"enrollment": false, "grant_requests": true, "invitation_requests": false})
        );
        let reply = json!({"ready": true, "owner": "o", "listen": null, "pending": [],
            "grants": [], "presence": {}, "endpoint": "e"});
        let view: serde_json::Value =
            serde_json::from_str(&super::owner_overview(&dir, &reply.to_string()).unwrap())
                .unwrap();
        assert_eq!(view["listen"], "");
        assert_eq!(view["endpoint"], "e");
        let refused = super::owner_access_run(
            &dir,
            "enroll-service",
            &json!({"mailbox": "m", "passphrase": "short"}),
            Some(&dir),
        );
        assert!(refused.is_err_and(|error| error.contains("passphrase")));
        let call = owner_call(
            &dir,
            "telemetry-approve",
            &json!({"challenge": "ab", "publicPublish": true, "fields": ["uptime_bucket"],
                "seconds": 600, "passphrase": "x"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(
            call.args,
            [
                "telemetry-approve",
                "ab",
                "--public-publish",
                "--fields",
                "uptime_bucket",
                "--seconds",
                "600"
            ]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    fn owner_access_dispatch(
        state: &std::path::Path,
        method: &str,
        params: &serde_json::Value,
    ) -> Result<String, String> {
        super::owner_access_run(state, method, params, None)
    }

    fn run_missing(state: &std::path::Path) -> bool {
        owner_access_dispatch(state, "remote-disable", &serde_json::json!({}))
            .is_err_and(|error| error.contains("passphrase"))
    }

    #[test]
    fn identity_calls_are_allowlisted_and_keep_keys_outside_state() {
        use serde_json::json;
        let state = std::path::Path::new("/data/quantlinks");
        let call = owner_call(
            state,
            "device-enroll",
            &json!({"request": "{}", "fingerprint": "ab-cd", "passphrase": "secret-pass", "home": "/etc"}),
        )
        .unwrap()
        .unwrap();
        assert_eq!(call.input.as_deref(), Some("{}"));
        assert_eq!(call.args.last().unwrap(), "/data/quantlinks-identity");
        assert!(!call.args.iter().any(|arg| arg.contains("secret-pass")));
        assert!(
            owner_call(
                state,
                "device-request",
                &json!({"deviceId": "--out", "passphrase": "x"})
            )
            .is_err()
        );
        assert!(owner_call(state, "device-recover", &json!({"passphrase": "x"})).is_err());
        assert!(
            owner_call(state, "offline-sign", &json!({}))
                .unwrap()
                .is_none()
        );
    }
    use std::collections::BTreeSet;
    use std::ffi::OsString;
    use std::path::PathBuf;

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn desktop_state_dir_prefers_xdg_then_home() {
        let xdg = desktop_state_dir_from_env(|key| match key {
            "XDG_DATA_HOME" => Some(OsString::from("/tmp/xdg")),
            "HOME" => Some(OsString::from("/home/user")),
            _ => None,
        });
        assert_eq!(xdg, Some(PathBuf::from("/tmp/xdg/quantlinks")));
        let home = desktop_state_dir_from_env(|key| match key {
            "HOME" => Some(OsString::from("/home/user")),
            _ => None,
        });
        assert_eq!(
            home,
            Some(PathBuf::from("/home/user/.local/share/quantlinks"))
        );
        assert_eq!(desktop_state_dir_from_env(|_| None), None);
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn desktop_state_dir_uses_application_support() {
        let dir = desktop_state_dir_from_env(|key| match key {
            "HOME" => Some(OsString::from("/Users/user")),
            _ => None,
        });
        assert_eq!(
            dir,
            Some(PathBuf::from(
                "/Users/user/Library/Application Support/quantlinks"
            ))
        );
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn desktop_state_dir_prefers_local_app_data() {
        let dir = desktop_state_dir_from_env(|key| match key {
            "LOCALAPPDATA" => Some(OsString::from(r"C:\Users\user\AppData\Local")),
            _ => None,
        });
        assert_eq!(
            dir,
            Some(PathBuf::from(r"C:\Users\user\AppData\Local").join("quantlinks"))
        );
    }

    #[test]
    fn incremental_subscribe_batches_keep_live_paths() {
        let mut live = BTreeSet::new();
        apply_peer_path_events(
            &mut live,
            &serde_json::json!([{
                "peer_path": {
                    "peer_id": "peer-north",
                    "path_id": "path-direct",
                    "kind": "added"
                }
            }]),
        );
        assert_eq!(live.len(), 1);
        apply_peer_path_events(
            &mut live,
            &serde_json::json!([{
                "transfer": { "transfer_id": "transfer-001" }
            }]),
        );
        assert_eq!(live.len(), 1);
        apply_peer_path_events(
            &mut live,
            &serde_json::json!([{
                "peer_path": {
                    "peer_id": "peer-north",
                    "path_id": "path-direct",
                    "kind": "removed"
                }
            }]),
        );
        assert!(live.is_empty());
    }

    #[test]
    fn probe_url_connect_uses_bounded_timeout() {
        let probe = probe_url("blackhole", "http://192.0.2.1:9/health");
        assert!(!probe.ok);
        assert!(probe.error.contains("connect") || probe.error.contains("failed"));
    }
}
