//! Tauri v2 desktop shell for the shared, unprivileged quantlinks frontend.
//!
//! The renderer holds no identity keys and receives no session token. The
//! shell's only data command is `net_api_call`, which maps the narrow JSON
//! request onto the `netctl` thin client over the local socket/Named Pipe and
//! injects the user's session file server-side. Tray state, `p2p://` deep-link
//! registration, and system notifications are wired into the native shell.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigPlanResponse, DoctorResponse,
    EmergencyStopResponse, ExplainConfigResponse, ListWorkloadsResponse, LogTailResponse,
    ExportSupportBundleResponse, LeakTestResponse, ListDelegationsResponse, NodeStatus,
    OperationHandle, RevokeDelegationResponse, UpdatePlanResponse,
};
use net_local_ipc::LocalEndpoint;
use net_ui::{WebApiBackend, dispatch_backend_call};
use netctl::client::DaemonClient;
use netctl::{LocalApiClient, SessionCredentials};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Listener, Manager};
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
}

impl ShellConfig {
    fn from_process_args() -> Self {
        let mut state_dir = PathBuf::from("quantlinks-state");
        let mut role = String::from("desktop");
        let mut session_file = None;
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--state-dir" => {
                    if let Some(value) = args.next() {
                        state_dir = PathBuf::from(value);
                    }
                }
                "--role" => {
                    if let Some(value) = args.next() {
                        role = value;
                    }
                }
                "--session-file" => {
                    if let Some(value) = args.next() {
                        session_file = Some(PathBuf::from(value));
                    }
                }
                _ => {}
            }
        }
        Self {
            state_dir,
            role,
            session_file,
        }
    }

    fn credentials_path(&self) -> PathBuf {
        self.session_file
            .clone()
            .unwrap_or_else(|| self.state_dir.join("netd-session.json"))
    }
}

/// Adapter exposing the thin `netctl` local API client to the shared dispatcher.
#[derive(Debug)]
struct ShellBackend {
    config: ShellConfig,
}

impl ShellBackend {
    fn client(&self) -> Result<LocalApiClient, String> {
        let credentials = SessionCredentials::load(&self.config.credentials_path())
            .map_err(|error| error.to_string())?;
        let endpoint = LocalEndpoint::for_state_dir(&self.config.state_dir, &self.config.role);
        Ok(LocalApiClient::new(endpoint, credentials))
    }
}

impl WebApiBackend for ShellBackend {
    fn get_node_status(&self) -> Result<NodeStatus, String> {
        self.client()?
            .get_node_status()
            .map_err(|error| error.to_string())
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, String> {
        self.client()?
            .explain_config()
            .map_err(|error| error.to_string())
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, String> {
        self.client()?
            .plan_config(expected_generation, desired_toml)
            .map_err(|error| error.to_string())
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, String> {
        self.client()?
            .apply_config(expected_generation, desired_toml, idempotency_key)
            .map_err(|error| error.to_string())
    }

    fn plan_update(&self, signed_manifest_json: &str) -> Result<UpdatePlanResponse, String> {
        self.client()?
            .plan_update(signed_manifest_json)
            .map_err(|error| error.to_string())
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        artifact_path: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, String> {
        self.client()?
            .apply_update(signed_manifest_json, artifact_path, idempotency_key)
            .map_err(|error| error.to_string())
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, String> {
        self.client()?
            .list_workloads()
            .map_err(|error| error.to_string())
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        idempotency_key: &str,
    ) -> Result<OperationHandle, String> {
        self.client()?
            .workload_action(workload_id, action, idempotency_key)
            .map_err(|error| error.to_string())
    }

    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, String> {
        self.client()?
            .get_operation(operation_id)
            .map_err(|error| error.to_string())
    }

    fn emergency_stop(
        &self,
        reason: &str,
        idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, String> {
        self.client()?
            .emergency_stop(reason, idempotency_key)
            .map_err(|error| error.to_string())
    }

    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, String> {
        self.client()?
            .log_tail(max_lines)
            .map_err(|error| error.to_string())
    }

    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, String> {
        self.client()?
            .subscribe(after_sequence)
            .map_err(|error| error.to_string())
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, String> {
        self.client()?
            .doctor(repair)
            .map_err(|error| error.to_string())
    }

    fn list_delegations(&self) -> Result<ListDelegationsResponse, String> {
        self.client()?
            .list_delegations()
            .map_err(|error| error.to_string())
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, String> {
        self.client()?
            .revoke_delegation(delegation_id, idempotency_key)
            .map_err(|error| error.to_string())
    }

    fn leak_test(&self) -> Result<LeakTestResponse, String> {
        self.client()?
            .leak_test()
            .map_err(|error| error.to_string())
    }

    fn export_support_bundle(&self, reviewed: bool) -> Result<ExportSupportBundleResponse, String> {
        self.client()?
            .export_support_bundle(reviewed)
            .map_err(|error| error.to_string())
    }
}

/// Derives connection state for the tray/menu-bar icon from node status.
fn connection_state_from_status(status: &serde_json::Value) -> &'static str {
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
    } else {
        "relay"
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

/// Narrow IPC command: the renderer speaks only `net-api` methods through the
/// shell bridge and never receives the bearer token or session chain.
#[tauri::command]
fn net_api_call(
    app: tauri::AppHandle,
    state: tauri::State<'_, Arc<ShellBackend>>,
    tray_state: tauri::State<'_, Arc<Mutex<String>>>,
    method: String,
    params: serde_json::Value,
) -> Result<serde_json::Value, String> {
    let result = dispatch_backend_call(state.inner().as_ref(), &method, &params)?;
    if method == "status" {
        let next = connection_state_from_status(&result);
        let changed = match tray_state.lock() {
            Ok(mut current) => {
                let changed = current.as_str() != next;
                *current = String::from(next);
                changed
            }
            Err(_poisoned) => false,
        };
        update_tray_connection(&app, next);
        if changed && (next == "degraded" || next == "blocked") {
            let _shown = app
                .notification()
                .builder()
                .title("quantlinks")
                .body(format!("Connection state changed: {next}"))
                .show();
        }
    }
    if method == "emergency_stop" {
        let _shown = app
            .notification()
            .builder()
            .title("quantlinks")
            .body("Emergency stop completed; identity and regulatory ledger preserved.")
            .show();
    }
    Ok(result)
}

/// System notification bridge for connection drops, failed workloads, and
/// completed destructive operations.
#[tauri::command]
fn notify_user(app: tauri::AppHandle, title: String, body: String) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|error| error.to_string())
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
            "Usage: quantlinks-desktop [--state-dir DIR] [--role ROLE] [--session-file PATH]\nRuns the quantlinks desktop control-plane shell over the local netctl socket/Named Pipe."
        );
        return;
    }
    if std::env::args().any(|arg| arg == "--version") {
        println!("quantlinks-desktop {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    let config = ShellConfig::from_process_args();
    let backend = Arc::new(ShellBackend { config });
    #[cfg(target_os = "macos")]
    register_launch_daemon();

    tauri::Builder::default()
        .manage(Arc::clone(&backend))
        .manage(Arc::new(Mutex::new(String::from("relay"))))
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            show_main_window(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_notification::init())
        .invoke_handler(tauri::generate_handler![net_api_call, notify_user])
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

            // Registered p2p:// links are forwarded to the renderer as data;
            // the frontend never receives ambient OS capabilities.
            let handle = app.handle().clone();
            app.listen("deep-link://new-url", move |event| {
                if let Some(window) = handle.get_webview_window("main") {
                    let _emitted = window.emit("p2p-url", event.payload());
                    let _shown = window.show();
                    let _focused = window.set_focus();
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("failed to run quantlinks desktop shell");
}
