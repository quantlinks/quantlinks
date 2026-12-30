// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 21 CLI tests: API parity checklist, parser and confirmation gates,
//! credentials/no-secret-printing, human snapshots, completion scripts, and
//! headless integration against a mock node-daemon local API.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::indexing_slicing,
    clippy::items_after_statements,
    clippy::missing_docs_in_private_items,
    clippy::multiple_crate_versions,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic CLI/schema/snapshot fixtures and mock daemon responses"
)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use std::path::{Path, PathBuf};
use std::process::Command as ProcessCommand;
use std::sync::Mutex as StdMutex;
use std::thread::JoinHandle;

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigChange, ConfigExplainEntry,
    ConfigPlanResponse, ContactWindowEvent, DiagnosticsMetric, DiagnosticsService,
    DiagnosticsSnapshot, DoctorResponse, EmergencyStopResponse, EventClass, ExplainConfigResponse,
    ListWorkloadsResponse, LogLine, LogTailResponse, NodeStatus, OperationHandle,
    PolicyProvenanceEvent, REQUIRED_RPCS, SupportBundlePreviewResponse, SupportRedactionSummary,
    UpdateDiffEntry, UpdateInstalledRelease, UpdatePlanResponse, WorkloadStatus,
    WriteSupportBundleResponse, check_proto_schema, proto_text,
};
use netctl::{
    COMMAND_SPECS, CliError, CliErrorKind, Command, DaemonClient, GlobalOptions, LocalApiClient,
    SessionCredentials, Shell, execute, filter_workloads, merge_log_tails, parse_args,
    render_apply, render_config_explain, render_crypto, render_doctor, render_emergency_stop,
    render_events, render_filtered_explain, render_logs, render_network, render_operation,
    render_peers, render_plan, render_policy, render_status, render_workloads, run_with_args,
};
use node_daemon::{
    Daemon, DaemonConfig, DaemonError, DaemonState, LocalEndpoint, LocalServer, MemoryJournal,
    MockHostNetwork, NodeRole,
};

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p21-{}-{seq}-{tag}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => {}
        Err(_error) => {}
    }
}

fn test_endpoint(dir: &Path, tag: &str) -> LocalEndpoint {
    #[cfg(unix)]
    {
        LocalEndpoint::new(dir.join(format!("netd-{tag}.sock")).display().to_string())
    }
    #[cfg(not(unix))]
    {
        let hint = dir
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("default");
        LocalEndpoint::new(format!(
            "quantlinks-p21-{}-{hint}-{tag}",
            std::process::id()
        ))
    }
}

fn serve_n(
    server: &Arc<LocalServer<DaemonState>>,
    count: usize,
) -> JoinHandle<Result<(), DaemonError>> {
    let server = Arc::clone(server);
    std::thread::spawn(move || {
        for _ in 0..count {
            server.accept_one()?;
        }
        Ok(())
    })
}

fn command_args_for_spec(command: &str) -> Vec<String> {
    let mut parts: Vec<String> = command.split_whitespace().map(String::from).collect();
    match command {
        "config plan" => {
            parts.extend([
                String::from("--expected-generation"),
                String::from("0"),
                String::from("--desired"),
                String::from("[network]\nmax_peers = 2\n"),
            ]);
        }
        "config apply" => {
            parts.extend([
                String::from("--expected-generation"),
                String::from("0"),
                String::from("--desired"),
                String::from("[network]\nmax_peers = 2\n"),
                String::from("--idempotency-key"),
                String::from("apply-test"),
            ]);
        }
        "update plan" | "update apply" => {
            let manifest = std::env::temp_dir().join(format!(
                "quantlinks-p21-{}-{}.json",
                std::process::id(),
                command.replace(' ', "-")
            ));
            std::fs::write(&manifest, "{}").unwrap();
            parts.extend([String::from("--manifest"), manifest.display().to_string()]);
            if command == "update apply" {
                parts.extend([
                    String::from("--artifact"),
                    String::from("Cargo.toml"),
                    String::from("--idempotency-key"),
                    String::from("update-test"),
                ]);
            }
        }
        "telemetry grant" => {
            parts.extend([
                String::from("--private-export"),
                String::from("--expires-at-ms"),
                String::from("9000"),
                String::from("--step-up"),
                String::from("--authorization-expires-at-ms"),
                String::from("5000"),
            ]);
        }
        "support-bundle write" => {
            parts.extend([
                String::from("--reviewer"),
                String::from("reviewer"),
                String::from("--expected-digest"),
                String::from("abcd1234"),
                String::from("--idempotency-key"),
                String::from("bundle-1"),
            ]);
        }
        "support-inbox list-bundles" | "support-inbox revoke-reader" => {
            parts.extend([
                String::from("--reader"),
                String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
            ]);
        }
        "support-inbox read-bundle" => {
            parts.extend([
                String::from("--reader"),
                String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
                String::from("--bundle"),
                String::from("cccccccccccccccccccccccccccccccc"),
            ]);
        }
        "support-inbox invite" => {
            parts.extend([
                String::from("--recipient"),
                String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
                String::from("--code"),
                String::from("123456"),
                String::from("--ttl-seconds"),
                String::from("3600"),
            ]);
        }
        "support-inbox authorize-reader" => {
            parts.extend([
                String::from("--reader"),
                String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"),
                String::from("--scopes"),
                String::from("list,read"),
                String::from("--ttl-seconds"),
                String::from("3600"),
            ]);
        }
        "workload-action" => {
            parts.extend([
                String::from("worker-1"),
                String::from("restart"),
                String::from("--idempotency-key"),
                String::from("act-1"),
            ]);
        }
        "operation" => parts.push(String::from("op-1")),
        "emergency-stop" => {
            parts.extend([
                String::from("--reason"),
                String::from("test"),
                String::from("--idempotency-key"),
                String::from("em-1"),
            ]);
        }
        "revoke-delegation" => {
            parts.extend([
                String::from("delegation-001"),
                String::from("--idempotency-key"),
                String::from("revoke-1"),
            ]);
        }
        "support-inbox share" => {
            let path = std::env::temp_dir()
                .join(format!("quantlinks-p21-invite-{}.hex", std::process::id()));
            std::fs::write(&path, "00").unwrap();
            parts.extend([
                String::from("--invite-file"),
                path.display().to_string(),
                String::from("--recipient-kem"),
                String::from("00"),
            ]);
        }
        "support-inbox submit" => {
            let path = std::env::temp_dir()
                .join(format!("quantlinks-p21-message-{}.hex", std::process::id()));
            std::fs::write(&path, "00").unwrap();
            parts.extend([String::from("--message-file"), path.display().to_string()]);
        }
        "enqueue-delegation" => {
            let path = std::env::temp_dir().join(format!(
                "quantlinks-p21-delegation-{}.json",
                std::process::id()
            ));
            std::fs::write(&path, r#"{"id":"req-1","requester":"did:key:zR","gender":"","provenance":[],"scopes":[]}"#).unwrap();
            parts.extend([String::from("--record-file"), path.display().to_string()]);
        }
        "workspace contact" => {
            parts.extend([
                String::from("upsert"),
                String::from("peer-1"),
                String::from("--petname"),
                String::from("Alice"),
                String::from("--claimed-name"),
                String::from("alice"),
                String::from("--idempotency-key"),
                String::from("contact-1"),
            ]);
        }
        "workspace profile save" => {
            parts.extend([
                String::from("home"),
                String::from("--description"),
                String::from("Home profile"),
                String::from("--toml"),
                String::from("[network]\nmax_peers = 2\n"),
                String::from("--idempotency-key"),
                String::from("profile-1"),
            ]);
        }
        "workspace profile delete" => {
            parts.extend([
                String::from("home"),
                String::from("--idempotency-key"),
                String::from("profile-del-1"),
            ]);
        }
        "workspace pause" => {
            parts.extend([
                String::from("--reason"),
                String::from("maintenance"),
                String::from("--idempotency-key"),
                String::from("pause-1"),
            ]);
        }
        "workspace sync-exchange" => {
            parts.extend([
                String::from("--folder"),
                String::from("sync-1"),
                String::from("--action"),
                String::from("append_text"),
                String::from("--document"),
                String::from("doc-1"),
                String::from("--index"),
                String::from("0"),
                String::from("--text"),
                String::from("hello"),
                String::from("--idempotency-key"),
                String::from("sync-exchange-1"),
            ]);
        }
        "workspace read-link" => {
            parts.extend([String::from("--id"), String::from("share-1")]);
        }
        "plugins install" => {
            parts.extend([
                String::from("--manifest"),
                String::from("/tmp/plugin/manifest.json"),
                String::from("--wasm"),
                String::from("/tmp/plugin/plugin.wasm"),
                String::from("--token-chain"),
                String::from("00"),
                String::from("--idempotency-key"),
                String::from("plugin-1"),
            ]);
        }
        "dns update" => {
            parts.extend([
                String::from("--blocklist"),
                String::from("ads.example\n"),
                String::from("--allowlist"),
                String::from("good.example\n"),
                String::from("--idempotency-key"),
                String::from("dns-1"),
            ]);
        }
        "workspace extras" => {
            parts.extend([
                String::from("--action"),
                String::from("share_create"),
                String::from("--kind"),
                String::from("file"),
                String::from("--target"),
                String::from("/tmp/report.pdf"),
                String::from("--label"),
                String::from("Report"),
                String::from("--idempotency-key"),
                String::from("extras-1"),
            ]);
        }
        "workspace resume" => {
            parts.extend([String::from("--idempotency-key"), String::from("resume-1")]);
        }
        "mark-messages-read" => {
            parts.extend([String::from("--id"), String::from("msg-001")]);
        }
        "resource-transfer" => {
            parts.extend([
                String::from("--to"),
                "11".repeat(16),
                String::from("--data"),
                String::from("bytes"),
            ]);
        }
        "workflow" => parts.push(String::from("system.status")),
        "fastpath-rendezvous" => {
            parts.push(String::from("begin"));
        }
        "completion" => parts.push(String::from("bash")),
        _ => {}
    }
    parts
}

#[test]
fn cli_covers_every_api_rpc_and_command_schema_parses() {
    check_proto_schema(proto_text()).unwrap();
    for (rpc, _request, _response) in REQUIRED_RPCS {
        assert!(
            COMMAND_SPECS
                .iter()
                .any(|spec| spec.api_methods.contains(rpc)),
            "CLI does not cover API RPC {rpc}"
        );
    }
    for spec in COMMAND_SPECS {
        let args = command_args_for_spec(spec.command);
        let parsed = parse_args(args).unwrap_or_else(|error| {
            panic!("spec command {} failed to parse: {error}", spec.command)
        });
        assert_eq!(parsed.command.name(), spec.command);
    }
    let mutations = [
        vec![
            "--confirm",
            "config",
            "apply",
            "--expected-generation",
            "0",
            "--desired",
            "[network]\nmax_peers = 2\n",
        ],
        vec![
            "--confirm",
            "workload-action",
            "worker-1",
            "stop",
            "--idempotency-key",
            "k",
        ],
        vec![
            "--confirm",
            "emergency-stop",
            "--reason",
            "test",
            "--idempotency-key",
            "k",
        ],
        vec!["--confirm", "doctor", "--repair"],
    ];
    for args in mutations {
        let parsed = parse_args(args.into_iter().map(String::from).collect()).unwrap();
        assert!(parsed.globals.confirm);
        assert!(parsed.command.requires_confirmation());
    }
    let mut update_apply_args = command_args_for_spec("update apply");
    update_apply_args.insert(0, String::from("--confirm"));
    let update_apply = parse_args(update_apply_args).unwrap();
    assert!(update_apply.globals.confirm);
    assert!(update_apply.command.requires_confirmation());
    let mut telemetry_args = command_args_for_spec("telemetry grant");
    telemetry_args.insert(0, String::from("--confirm"));
    let telemetry_grant = parse_args(telemetry_args).unwrap();
    assert!(telemetry_grant.globals.confirm);
    assert!(telemetry_grant.command.requires_confirmation());
    let mut bundle_write_args = command_args_for_spec("support-bundle write");
    bundle_write_args.insert(0, String::from("--confirm"));
    let bundle_write = parse_args(bundle_write_args).unwrap();
    assert!(bundle_write.globals.confirm);
    assert!(bundle_write.command.requires_confirmation());
    for shell in ["bash", "zsh", "fish", "powershell"] {
        let script = netctl::completion::generate(Shell::parse(shell).unwrap());
        for spec in COMMAND_SPECS {
            let first = spec.command.split_whitespace().next().unwrap();
            assert!(script.contains(first), "{shell} completion missing {first}");
        }
    }
}

#[test]
fn parser_covers_views_flags_completion_and_usage_errors() {
    for command in [
        "status",
        "policy explain",
        "crypto status",
        "resilience explain",
        "doctor",
        "peers",
        "requests",
        "transfers",
        "sites",
        "media",
        "plugins",
        "network",
        "workloads",
        "logs",
        "events",
        "help",
    ] {
        let parsed = parse_args(command_args_for_spec(command)).unwrap();
        assert_eq!(parsed.command.name(), command);
    }
    let logs = parse_args(vec![
        String::from("logs"),
        String::from("--max-lines"),
        String::from("5"),
        String::from("--follow-polls"),
        String::from("2"),
    ])
    .unwrap();
    assert!(matches!(
        logs.command,
        Command::LogTail {
            max_lines: 5,
            follow: true,
            follow_polls: Some(2)
        }
    ));
    let events = parse_args(vec![
        String::from("events"),
        String::from("--after-sequence"),
        String::from("12"),
    ])
    .unwrap();
    assert!(matches!(
        events.command,
        Command::Subscribe { after_sequence: 12 }
    ));
    assert!(matches!(
        parse_args(vec![String::from("unknown")]).unwrap_err().kind,
        CliErrorKind::Usage
    ));
    assert!(matches!(
        parse_args(vec![
            String::from("config"),
            String::from("plan"),
            String::from("--expected-generation"),
            String::from("0")
        ])
        .unwrap_err()
        .kind,
        CliErrorKind::Usage
    ));
    let globals = GlobalOptions::default();
    assert_eq!(
        globals.endpoint().name(),
        LocalEndpoint::for_state_dir(Path::new("quantlinks-state"), "headless-relay").name()
    );
    assert_eq!(
        globals.credentials_path(),
        PathBuf::from("quantlinks-state/netd-session.json")
    );
}

#[test]
fn workflow_command_parses_executes_and_writes_payload() {
    let parse = |args: &[&str]| {
        let mut all = vec![String::from("workflow")];
        all.extend(args.iter().map(|arg| String::from(*arg)));
        parse_args(all)
    };
    let key_of = |command: &Command| match command {
        Command::Workflow {
            idempotency_key, ..
        } => idempotency_key.clone(),
        other => panic!("unexpected command {other:?}"),
    };
    let client = MockClient::default();
    let globals = GlobalOptions::default();

    let first = parse(&["system.status", "--json"]).unwrap();
    assert!(first.globals.json);
    let second = parse(&["system.status"]).unwrap();
    assert!(!key_of(&first.command).is_empty());
    assert_ne!(key_of(&first.command), key_of(&second.command));
    let output = execute(&first.command, &client, &globals).unwrap();
    assert_eq!(
        output.payload,
        serde_json::json!({"result": {"ok": true}, "payload_bytes": 0})
    );
    assert!(output.human.contains("\"ok\": true"));
    assert!(output.human.contains("payload: 0 bytes"));
    assert!(client.calls()[0].starts_with("system.status|{}|"));

    let dir = temp_dir("workflow");
    let args_file = dir.join("args.json");
    let payload_file = dir.join("in.bin");
    let out_file = dir.join("out.bin");
    std::fs::write(&args_file, r#"{"id":7}"#).unwrap();
    std::fs::write(&payload_file, [0_u8, 1, 255]).unwrap();
    let args_path = args_file.to_str().unwrap();
    let payload_path = payload_file.to_str().unwrap();
    let out_path = out_file.to_str().unwrap();
    let call = parse(&[
        "files.put",
        "--args-file",
        args_path,
        "--payload-file",
        payload_path,
        "--out",
        out_path,
        "--idempotency-key",
        "k1",
    ])
    .unwrap();
    let written = execute(&call.command, &client, &globals).unwrap();
    assert_eq!(client.calls()[1], r#"files.put|{"id":7}|k1"#);
    assert_eq!(std::fs::read(&out_file).unwrap(), vec![0, 1, 255]);
    assert_eq!(written.payload["out"], out_path);
    assert_eq!(written.payload["payload_bytes"], 3);

    let inline = parse(&[
        "files.put",
        "--args",
        r#"{"a":1}"#,
        "--payload-file",
        payload_path,
    ])
    .unwrap();
    let counted = execute(&inline.command, &client, &globals).unwrap();
    assert_eq!(counted.payload["payload_bytes"], 3);
    assert!(counted.human.contains("payload: 3 bytes"));

    for bad in [
        vec![],
        vec!["a.get", "b.get"],
        vec!["a.get", "--args", "{"],
        vec!["a.get", "--args", "{}", "--args-file", args_path],
        vec!["a.get", "--idempotency-key", ""],
        vec!["a.get", "--unknown"],
    ] {
        assert_eq!(parse(&bad).unwrap_err().kind, CliErrorKind::Usage);
    }
    cleanup(&dir);
}

#[derive(Default)]
struct MockClient {
    calls: Arc<StdMutex<Vec<String>>>,
}

impl MockClient {
    fn record(&self, name: &str) {
        self.calls.lock().unwrap().push(String::from(name));
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
}

impl DaemonClient for MockClient {
    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
        idempotency_key: &str,
    ) -> Result<net_api::WorkflowCallResponse, CliError> {
        self.record(&format!("{operation}|{args_json}|{idempotency_key}"));
        Ok(net_api::WorkflowCallResponse {
            result_json: String::from(r#"{"ok":true}"#),
            payload: payload.to_vec(),
        })
    }

    fn get_node_status(&self) -> Result<NodeStatus, CliError> {
        self.record("GetNodeStatus");
        Ok(sample_status())
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, CliError> {
        self.record("ExplainConfig");
        Ok(sample_explain())
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        _desired_toml: &str,
    ) -> Result<ConfigPlanResponse, CliError> {
        self.record("PlanConfig");
        let mut plan = sample_plan();
        plan.expected_generation = expected_generation;
        Ok(plan)
    }

    fn apply_config(
        &self,
        _expected_generation: u64,
        _desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, CliError> {
        self.record("ApplyConfig");
        let mut response = sample_apply();
        response.operation.as_mut().unwrap().operation_id = format!("op-{idempotency_key}");
        Ok(response)
    }

    fn plan_update(
        &self,
        _signed_manifest_json: &str,
        _manifest_url: &str,
    ) -> Result<UpdatePlanResponse, CliError> {
        self.record("PlanUpdate");
        Ok(sample_update_plan())
    }

    fn apply_update(
        &self,
        _signed_manifest_json: &str,
        _manifest_url: &str,
        artifact_path: Option<&str>,
        artifact_url: &str,
        _idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, CliError> {
        self.record("ApplyUpdate");
        let mut response = sample_update_apply();
        response.cause = format!(
            "artifact={} url={}",
            artifact_path.unwrap_or(""),
            artifact_url
        );
        Ok(response)
    }

    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, CliError> {
        self.record("GetDiagnostics");
        Ok(sample_diagnostics())
    }

    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, CliError> {
        self.record("PrepareSupportBundle");
        Ok(SupportBundlePreviewResponse {
            artifact_names: vec![String::from("service.json")],
            digest_hex: String::from("abcd1234"),
            ready_for_approval: true,
            redactions: Some(SupportRedactionSummary {
                fields_redacted: 1,
                total_occurrences: 2,
                by_class: vec![],
            }),
        })
    }

    fn write_support_bundle(
        &self,
        reviewer: &str,
        expected_digest_hex: &str,
        _idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, CliError> {
        self.record("WriteSupportBundle");
        Ok(WriteSupportBundleResponse {
            output_dir: String::from("/tmp/state/support-bundles/bundle-abcd1234"),
            manifest_path: String::from(
                "/tmp/state/support-bundles/bundle-abcd1234/bundle-manifest.json",
            ),
            artifact_names: vec![String::from("service.json")],
            digest_hex: String::from(expected_digest_hex),
            reviewer: String::from(reviewer),
            redactions: Some(SupportRedactionSummary {
                fields_redacted: 1,
                total_occurrences: 2,
                by_class: vec![],
            }),
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, CliError> {
        self.record("ListWorkloads");
        Ok(sample_workloads())
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
        _idempotency_key: &str,
    ) -> Result<OperationHandle, CliError> {
        self.record("WorkloadAction");
        Ok(OperationHandle {
            operation_id: format!("workload-{action}-{workload_id}"),
            kind: format!("{action}:{workload_id}"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        })
    }

    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, CliError> {
        self.record("GetOperation");
        Ok(OperationHandle {
            operation_id: String::from(operation_id),
            kind: String::from("apply_config"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        })
    }

    fn emergency_stop(
        &self,
        reason: &str,
        _idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, CliError> {
        self.record("EmergencyStop");
        Ok(EmergencyStopResponse {
            completed: true,
            steps: vec![
                format!("abort_transfers:{reason}"),
                String::from("teardown_tunnels"),
            ],
            identity_preserved: true,
            ledger_preserved: true,
        })
    }

    fn log_tail(&self, _max_lines: u32) -> Result<LogTailResponse, CliError> {
        self.record("LogTail");
        Ok(sample_logs())
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, CliError> {
        self.record(if repair {
            "DoctorRepair"
        } else {
            "DoctorInspect"
        });
        Ok(DoctorResponse {
            healthy: true,
            restored_from_journal: repair,
            restored_generation: 1,
            orphan_routes_removed: if repair {
                vec![String::from("192.0.2.0/24")]
            } else {
                Vec::new()
            },
            resolver_repaired: repair,
            firewall_repaired: repair,
        })
    }

    fn subscribe(&self, _after_sequence: u64) -> Result<Vec<ApiEvent>, CliError> {
        self.record("Subscribe");
        Ok(vec![sample_event()])
    }

    fn get_workspace(&self) -> Result<net_api::GetWorkspaceResponse, CliError> {
        self.record("GetWorkspace");
        Ok(net_api::GetWorkspaceResponse {
            contacts: Vec::new(),
            profiles: Vec::new(),
            connectivity: None,
            share_links: Vec::new(),
            sync_folders: Vec::new(),
            sync_conflicts: Vec::new(),
            installed_plugins: Vec::new(),
            attachments: Vec::new(),
            workflows_json: String::new(),
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "mock client mirrors request fields for sync exchange"
    )]
    fn sync_folder_exchange(
        &self,
        _folder_id: &str,
        _action: &str,
        document_id: &str,
        _index: u32,
        _text: &str,
        _state_vector_hex: &str,
        _delta_hex: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::SyncFolderExchangeResponse, CliError> {
        self.record("SyncFolderExchange");
        Ok(net_api::SyncFolderExchangeResponse {
            changed: true,
            document_id: String::from(document_id),
            text: String::from("hello"),
            delta_hex: String::new(),
        })
    }

    fn read_share_link(
        &self,
        id: &str,
        _max_bytes: u64,
    ) -> Result<net_api::ReadShareLinkResponse, CliError> {
        self.record("ReadShareLink");
        Ok(net_api::ReadShareLinkResponse {
            id: String::from(id),
            kind: String::from("file"),
            target: String::from("/tmp/shared.txt"),
            label: String::from("Shared"),
            size_bytes: 5,
            digest_hex: String::from("abcd"),
            content: b"hello".to_vec(),
        })
    }

    fn install_plugin(
        &self,
        _manifest_path: &str,
        _wasm_path: &str,
        _token_chain_hex: &[String],
        _idempotency_key: &str,
    ) -> Result<net_api::InstallPluginResponse, CliError> {
        self.record("InstallPlugin");
        Ok(net_api::InstallPluginResponse {
            plugin_id: String::from("file-bot"),
            started: true,
        })
    }

    fn get_dns_policy(&self) -> Result<net_api::GetDnsPolicyResponse, CliError> {
        self.record("GetDnsPolicy");
        Ok(net_api::GetDnsPolicyResponse {
            blocklist_text: String::new(),
            allowlist_text: String::new(),
            status: Some(net_api::DnsPolicyStatus {
                stub_enabled: true,
                listen: String::from("127.0.0.1:5353"),
                upstream: String::from("9.9.9.9:53"),
                ..net_api::DnsPolicyStatus::default()
            }),
        })
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::UpdateDnsBlocklistResponse, CliError> {
        self.record("UpdateDnsBlocklist");
        Ok(net_api::UpdateDnsBlocklistResponse {
            updated: true,
            blocklist_text: String::from(blocklist_text),
            allowlist_text: String::from(allowlist_text),
            status: None,
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "mock client mirrors request fields for workspace extras"
    )]
    fn mutate_workspace_extras(
        &self,
        _action: &str,
        _id: &str,
        _kind: &str,
        _target: &str,
        _label: &str,
        _name: &str,
        _conflict_policy: &str,
        _expires_at_ms: u64,
        _resolution: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::MutateWorkspaceExtrasResponse, CliError> {
        self.record("MutateWorkspaceExtras");
        Ok(net_api::MutateWorkspaceExtrasResponse {
            changed: true,
            share_links: Vec::new(),
            sync_folders: Vec::new(),
            sync_conflicts: Vec::new(),
            attachments: Vec::new(),
            content_hex: String::new(),
            workflows_json: String::new(),
        })
    }

    fn mutate_contact(
        &self,
        action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        _endpoint: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::MutateContactResponse, CliError> {
        self.record("MutateContact");
        Ok(net_api::MutateContactResponse {
            changed: true,
            contacts: vec![net_api::WorkspaceContact {
                peer: String::from(peer),
                petname: String::from(petname),
                claimed_name: String::from(claimed_name),
                note: String::new(),
                verified: action == "verify",
                blocked: action == "block",
                created_at_ms: 1,
                services: Vec::new(),
                endpoint: String::new(),
            }],
        })
    }

    fn save_profile(
        &self,
        name: &str,
        description: &str,
        toml: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::SaveProfileResponse, CliError> {
        self.record("SaveProfile");
        Ok(net_api::SaveProfileResponse {
            replaced: false,
            profiles: vec![net_api::WorkspaceProfile {
                name: String::from(name),
                description: String::from(description),
                toml: String::from(toml),
                updated_at_ms: 1,
            }],
        })
    }

    fn delete_profile(
        &self,
        _name: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::DeleteProfileResponse, CliError> {
        self.record("DeleteProfile");
        Ok(net_api::DeleteProfileResponse {
            removed: true,
            profiles: Vec::new(),
        })
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        _reason: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::SetConnectivityPausedResponse, CliError> {
        self.record("SetConnectivityPaused");
        Ok(net_api::SetConnectivityPausedResponse {
            paused,
            changed: true,
        })
    }

    fn list_delegations(&self) -> Result<net_api::ListDelegationsResponse, CliError> {
        self.record("ListDelegations");
        Ok(net_api::ListDelegationsResponse {
            delegations: Vec::new(),
        })
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        _idempotency_key: &str,
    ) -> Result<net_api::RevokeDelegationResponse, CliError> {
        self.record("RevokeDelegation");
        Ok(net_api::RevokeDelegationResponse {
            revoked: true,
            delegation_id: String::from(delegation_id),
        })
    }

    fn leak_test(&self) -> Result<net_api::LeakTestResponse, CliError> {
        self.record("LeakTest");
        Ok(net_api::LeakTestResponse {
            passed: true,
            checks: Vec::new(),
        })
    }
}

#[test]
fn destructive_commands_require_confirmation_and_mock_execution_works() {
    let client = MockClient::default();
    let mut globals = GlobalOptions::default();
    let apply = Command::ConfigApply {
        expected_generation: 0,
        desired_toml: String::from("[network]\nmax_peers = 2\n"),
        idempotency_key: String::from("apply-1"),
    };
    assert!(matches!(
        execute(&apply, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    let workload = Command::WorkloadAction {
        workload_id: String::from("worker-1"),
        action: String::from("stop"),
        idempotency_key: String::from("w-1"),
    };
    assert!(matches!(
        execute(&workload, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    let emergency = Command::EmergencyStop {
        reason: String::from("test"),
        idempotency_key: String::from("em-1"),
    };
    assert!(matches!(
        execute(&emergency, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    let repair = Command::Doctor { repair: true };
    assert!(matches!(
        execute(&repair, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    assert!(client.calls().is_empty());

    globals.confirm = true;
    let applied = execute(&apply, &client, &globals).unwrap();
    assert_eq!(applied.payload["generation"], 2);
    assert!(applied.human.contains("config applied: generation 2"));
    let action = execute(&workload, &client, &globals).unwrap();
    assert_eq!(action.payload["state"], "completed");
    let stopped = execute(&emergency, &client, &globals).unwrap();
    assert_eq!(stopped.payload["completed"], true);
    let inspect = execute(&Command::Doctor { repair: false }, &client, &globals).unwrap();
    assert_eq!(inspect.payload["healthy"], true);
    let repaired = execute(&repair, &client, &globals).unwrap();
    assert_eq!(repaired.payload["orphan_routes_removed"][0], "192.0.2.0/24");
    let update_plan = Command::UpdatePlan {
        signed_manifest_json: String::from("{}"),
        manifest_url: String::new(),
    };
    let planned = execute(&update_plan, &client, &globals).unwrap();
    assert_eq!(planned.payload["release_id"], "v1.2.3");
    assert!(planned.human.contains("update plan: release_id=v1.2.3"));
    let update_apply = Command::UpdateApply {
        signed_manifest_json: String::from("{}"),
        artifact_path: Some(PathBuf::from("artifact.bin")),
        artifact_url: String::new(),
        manifest_url: String::new(),
        idempotency_key: String::from("update-1"),
    };
    let applied_update = execute(&update_apply, &client, &globals).unwrap();
    assert_eq!(applied_update.payload["activated"], true);
    assert!(
        applied_update
            .human
            .contains("update applied: activated=true slot=b")
    );
    let diagnostics = execute(&Command::Diagnostics, &client, &globals).unwrap();
    assert_eq!(diagnostics.payload["service"]["role"], "headless-relay");
    assert!(diagnostics.human.contains("diagnostics:"));
    let preview = execute(&Command::SupportBundlePrepare, &client, &globals).unwrap();
    assert_eq!(preview.payload["digest_hex"], "abcd1234");
    assert!(preview.human.contains("support bundle preview"));
    let bundle_write = Command::SupportBundleWrite {
        reviewer: String::from("reviewer"),
        expected_digest_hex: String::from("abcd1234"),
        idempotency_key: String::from("bundle-1"),
    };
    let written = execute(&bundle_write, &client, &globals).unwrap();
    assert_eq!(written.payload["reviewer"], "reviewer");
    assert!(written.human.contains("support bundle written"));
    assert_eq!(
        client.calls(),
        vec![
            "ApplyConfig",
            "WorkloadAction",
            "EmergencyStop",
            "DoctorInspect",
            "DoctorRepair",
            "PlanUpdate",
            "ApplyUpdate",
            "GetDiagnostics",
            "PrepareSupportBundle",
            "WriteSupportBundle"
        ]
    );

    // Views map to their API calls and schema-derived payloads.
    let client = MockClient::default();
    for (command, expected_call, expected_title) in [
        (Command::Status, "GetNodeStatus", "role: headless-relay"),
        (Command::PolicyExplain, "GetNodeStatus", "policy provenance"),
        (Command::Peers, "GetNodeStatus", "peers:"),
        (Command::Workloads, "ListWorkloads", "control-plane"),
        (Command::Transfers, "ListWorkloads", "transfers"),
        (Command::Sites, "ListWorkloads", "sites"),
        (Command::Media, "ListWorkloads", "media"),
        (Command::Plugins, "ListWorkloads", "plugins"),
        (
            Command::WorkspaceSyncExchange {
                folder_id: String::from("sync-1"),
                action: String::from("append_text"),
                document_id: String::from("doc-1"),
                index: 0,
                text: String::from("hello"),
                state_vector_hex: String::new(),
                delta_hex: String::new(),
                idempotency_key: String::from("sync-exchange-1"),
            },
            "SyncFolderExchange",
            "sync exchange: action=append_text",
        ),
        (
            Command::WorkspaceReadLink {
                id: String::from("share-1"),
                max_bytes: 0,
            },
            "ReadShareLink",
            "share link share-1:",
        ),
        (
            Command::PluginInstall {
                manifest_path: String::from("/tmp/plugin/manifest.json"),
                wasm_path: String::from("/tmp/plugin/plugin.wasm"),
                token_chain_hex: vec![String::from("00")],
                idempotency_key: String::from("plugin-1"),
            },
            "InstallPlugin",
            "plugin installed:",
        ),
        (Command::DnsStatus, "GetDnsPolicy", "dns: stub_enabled=true"),
        (
            Command::DnsUpdate {
                blocklist_text: String::from("ads.example\n"),
                allowlist_text: String::from("good.example\n"),
                idempotency_key: String::from("dns-1"),
            },
            "UpdateDnsBlocklist",
            "dns: updated=true",
        ),
        (Command::Workspace, "GetWorkspace", "workspace:"),
        (
            Command::WorkspaceContact {
                action: String::from("upsert"),
                peer: String::from("peer-1"),
                petname: String::from("Alice"),
                claimed_name: String::from("alice"),
                idempotency_key: String::from("contact-1"),
            },
            "MutateContact",
            "workspace contact:",
        ),
        (
            Command::WorkspaceProfileSave {
                name: String::from("home"),
                description: String::from("Home profile"),
                toml: String::from("[network]\nmax_peers = 2\n"),
                idempotency_key: String::from("profile-1"),
            },
            "SaveProfile",
            "workspace profile: saved home",
        ),
        (
            Command::WorkspaceProfileDelete {
                name: String::from("home"),
                idempotency_key: String::from("profile-del-1"),
            },
            "DeleteProfile",
            "workspace profile: deleted home",
        ),
        (
            Command::WorkspacePause {
                reason: String::from("maintenance"),
                idempotency_key: String::from("pause-1"),
            },
            "SetConnectivityPaused",
            "paused=true",
        ),
        (
            Command::WorkspaceResume {
                idempotency_key: String::from("resume-1"),
            },
            "SetConnectivityPaused",
            "paused=false",
        ),
        (
            Command::WorkspaceExtras {
                action: String::from("share_create"),
                id: String::new(),
                kind: String::from("file"),
                target: String::from("/tmp/report.pdf"),
                label: String::from("Report"),
                name: String::new(),
                conflict_policy: String::new(),
                expires_at_ms: 0,
                resolution: String::new(),
                idempotency_key: String::from("extras-1"),
            },
            "MutateWorkspaceExtras",
            "workspace extras:",
        ),
        (Command::Requests, "ListDelegations", "pending delegations"),
        (
            Command::Operation {
                operation_id: String::from("op-1"),
            },
            "GetOperation",
            "operation:",
        ),
        (
            Command::LogTail {
                max_lines: 10,
                follow: false,
                follow_polls: None,
            },
            "LogTail",
            "1 50 info",
        ),
        (
            Command::Subscribe { after_sequence: 0 },
            "Subscribe",
            "events:",
        ),
    ] {
        let call_count = client.calls().len();
        let output = execute(&command, &client, &globals).unwrap();
        assert!(
            output.human.contains(expected_title),
            "{}: {}",
            command.name(),
            output.human
        );
        let calls = client.calls();
        assert_eq!(
            calls.get(call_count).map(String::as_str),
            Some(expected_call)
        );
    }

    let crypto = execute(&Command::CryptoStatus, &client, &globals).unwrap();
    assert!(crypto.human.contains("crypto status"));
    let resilience = execute(&Command::ResilienceExplain, &client, &globals).unwrap();
    assert!(resilience.human.contains("resilience"));
    let network = execute(&Command::Network, &client, &globals).unwrap();
    assert!(network.human.contains("network explain"));
    let merged = merge_log_tails(&[
        sample_logs(),
        LogTailResponse {
            lines: vec![LogLine {
                sequence: 2,
                timestamp_ms: 60,
                level: String::from("warn"),
                message: String::from("second"),
            }],
            dropped_lines: 1,
        },
    ]);
    assert_eq!(merged.lines.len(), 2);
    assert_eq!(merged.dropped_lines, 1);
    let filtered = filter_workloads(&sample_workloads(), Some("transfer"));
    assert_eq!(filtered.workloads.len(), 1);
}

#[test]
fn config_explain_renders_complete_provenance_chain_and_human_snapshots() {
    let explain = sample_explain();
    let rendered = render_config_explain(&explain);
    for layer in [
        "compiled_defaults:compiled-defaults",
        "system_policy:mdm-profile",
        "user_configuration:node-config",
        "session_override:session",
    ] {
        assert!(
            rendered.contains(layer),
            "missing provenance layer {layer}: {rendered}"
        );
    }
    let mut combined = String::new();
    combined.push_str("=== status ===\n");
    combined.push_str(&render_status(&sample_status()));
    combined.push_str("=== config explain ===\n");
    combined.push_str(&rendered);
    combined.push_str("=== config plan ===\n");
    combined.push_str(&render_plan(&sample_plan()));
    combined.push_str("=== config apply ===\n");
    combined.push_str(&render_apply(&sample_apply()));
    combined.push_str("=== policy explain ===\n");
    combined.push_str(&render_policy(&sample_status()));
    combined.push_str("=== crypto status ===\n");
    combined.push_str(&render_crypto(&sample_status(), &explain));
    combined.push_str("=== resilience explain ===\n");
    combined.push_str(&render_filtered_explain(
        &explain,
        &["resilience."],
        "resilience explain",
    ));
    combined.push_str("=== network ===\n");
    combined.push_str(&render_network(&sample_status(), &explain));
    combined.push_str("=== peers ===\n");
    combined.push_str(&render_peers(&sample_status()));
    combined.push_str("=== workloads ===\n");
    combined.push_str(&render_workloads(&sample_workloads(), "workloads"));
    combined.push_str("=== operation ===\n");
    combined.push_str(&render_operation(&sample_operation()));
    combined.push_str("=== doctor ===\n");
    combined.push_str(&render_doctor(&DoctorResponse {
        healthy: true,
        restored_from_journal: true,
        restored_generation: 2,
        orphan_routes_removed: vec![String::from("192.0.2.0/24")],
        resolver_repaired: true,
        firewall_repaired: true,
    }));
    combined.push_str("=== emergency stop ===\n");
    combined.push_str(&render_emergency_stop(&EmergencyStopResponse {
        completed: true,
        steps: vec![
            String::from("abort_transfers"),
            String::from("clear_transmit_queue"),
        ],
        identity_preserved: true,
        ledger_preserved: true,
    }));
    combined.push_str("=== logs ===\n");
    combined.push_str(&render_logs(&sample_logs()));
    combined.push_str("=== events ===\n");
    combined.push_str(&render_events(&[sample_event()]));
    insta::assert_snapshot!("human_outputs", combined);
}

fn sample_status() -> NodeStatus {
    NodeStatus {
        role: String::from("headless-relay"),
        envelope: String::from("e2"),
        preset: String::from("fast-transfer"),
        generation: 3,
        active_peers: 2,
        queue_depth: 1,
        airtime_utilization_permille: 120,
        duty_cycle_compliant: true,
        suite_id: 1,
        suite_state: String::from("active"),
        contact_window_active: false,
        local_endpoint_hex: String::new(),
        event_epoch: 1,
        policy_provenance: vec![PolicyProvenanceEvent {
            key: String::from("crypto.suite_floor"),
            value: String::from("1"),
            layers: vec![String::from("signed:did:key:z6MkPolicy")],
        }],
    }
}

fn sample_explain() -> ExplainConfigResponse {
    ExplainConfigResponse {
        entries: vec![
            ConfigExplainEntry {
                key: String::from("node.role"),
                value: String::from("headless-relay"),
                layers: vec![
                    String::from("compiled_defaults:compiled-defaults"),
                    String::from("system_policy:mdm-profile"),
                    String::from("user_configuration:node-config"),
                    String::from("session_override:session"),
                ],
            },
            ConfigExplainEntry {
                key: String::from("crypto.suite_floor"),
                value: String::from("1"),
                layers: vec![
                    String::from("compiled_defaults:compiled-defaults"),
                    String::from("system_policy:mdm-profile"),
                ],
            },
            ConfigExplainEntry {
                key: String::from("resilience.max_rtt_ms"),
                value: String::from("2000"),
                layers: vec![
                    String::from("compiled_defaults:compiled-defaults"),
                    String::from("user_configuration:node-config"),
                ],
            },
            ConfigExplainEntry {
                key: String::from("network.max_peers"),
                value: String::from("64"),
                layers: vec![String::from("compiled_defaults:compiled-defaults")],
            },
        ],
    }
}

fn sample_plan() -> ConfigPlanResponse {
    ConfigPlanResponse {
        expected_generation: 1,
        next_generation: 2,
        changes: vec![ConfigChange {
            key: String::from("network.max_peers"),
            class: String::from("network"),
            kind: String::from("changed"),
            old_value: String::from("64"),
            new_value: String::from("32"),
        }],
        torn_down_sessions: vec![String::from("active-routing-sessions")],
        torn_down_tunnels: vec![String::from("active-vpn-tunnels")],
        predicted_airtime_ms_per_day: 250,
        envelopes_affected: vec![String::from("e2")],
        suite_policy_implications: vec![String::from("none")],
        contact_plan_implications: Vec::new(),
    }
}

fn sample_operation() -> OperationHandle {
    OperationHandle {
        operation_id: String::from("apply-1"),
        kind: String::from("apply_config"),
        state: String::from("completed"),
        progress_permille: 1_000,
        terminal_cause: String::new(),
    }
}

fn sample_apply() -> ApplyConfigResponse {
    ApplyConfigResponse {
        operation: Some(sample_operation()),
        generation: 2,
        changed_keys: vec![String::from("network.max_peers")],
    }
}

fn sample_installed_release() -> UpdateInstalledRelease {
    UpdateInstalledRelease {
        slot: String::from("a"),
        release_id: String::from("v1.2.2"),
        counter: 4,
        full_release_hash_hex: "aa".repeat(48),
        artifact_sha384_hex: "aa".repeat(48),
    }
}

fn sample_update_plan() -> UpdatePlanResponse {
    UpdatePlanResponse {
        release_id: String::from("v1.2.3"),
        channel: String::from("stable"),
        proposed_counter: 5,
        stored_counter: 4,
        action: String::from("full"),
        current_release: Some(sample_installed_release()),
        diff: vec![UpdateDiffEntry {
            field: String::from("release_id"),
            previous: String::from("v1.2.2"),
            next: String::from("v1.2.3"),
        }],
        health_check_required: true,
    }
}

fn sample_update_apply() -> ApplyUpdateResponse {
    ApplyUpdateResponse {
        activated: true,
        slot: String::from("b"),
        release: Some(UpdateInstalledRelease {
            slot: String::from("b"),
            release_id: String::from("v1.2.3"),
            counter: 5,
            full_release_hash_hex: "bb".repeat(48),
            artifact_sha384_hex: "bb".repeat(48),
        }),
        previous: Some(sample_installed_release()),
        cause: String::new(),
        stored_counter: 5,
    }
}

fn sample_diagnostics() -> DiagnosticsSnapshot {
    DiagnosticsSnapshot {
        service: Some(DiagnosticsService {
            name: String::from("netd"),
            version: String::from("0.1.0"),
            role: String::from("headless-relay"),
            pid: 7,
            target: String::from("linux-x86_64"),
            state_dir: String::from("/tmp/state"),
            telemetry_enabled: false,
            telemetry_mode: String::from("disabled"),
            update_configured: true,
        }),
        config_generation: 1,
        virtual_time_ms: 2,
        subsystems: vec![],
        metrics: vec![DiagnosticsMetric {
            name: String::from("host_cpu_count"),
            labels: vec![],
            kind: String::from("gauge"),
            value: String::from("4"),
        }],
        logs: vec![],
        qlog_retained_records: 0,
        qlog_retained_bytes: 0,
        qlog_anomaly_records: 0,
        qlog_dropped: 0,
        update: None,
        workload_count: 1,
        subscriber_count: 0,
        mesh_paths: Vec::new(),
        resource_transfers: Vec::new(),
        fast_path_sessions: Vec::new(),
        telemetry_consent: None,
        support_inbox: None,
        telemetry_ingest: None,
        mesh_link_sessions: Vec::new(),
    }
}

fn sample_workloads() -> ListWorkloadsResponse {
    ListWorkloadsResponse {
        workloads: vec![
            WorkloadStatus {
                id: String::from("control-plane"),
                kind: String::from("other"),
                state: String::from("running"),
                cause: String::new(),
                restart_count: 0,
            },
            WorkloadStatus {
                id: String::from("transfer-1"),
                kind: String::from("transfer"),
                state: String::from("running"),
                cause: String::new(),
                restart_count: 0,
            },
            WorkloadStatus {
                id: String::from("site-1"),
                kind: String::from("site"),
                state: String::from("ready"),
                cause: String::from("warming"),
                restart_count: 1,
            },
            WorkloadStatus {
                id: String::from("media-1"),
                kind: String::from("media"),
                state: String::from("running"),
                cause: String::new(),
                restart_count: 0,
            },
            WorkloadStatus {
                id: String::from("plugin-1"),
                kind: String::from("plugin"),
                state: String::from("failed"),
                cause: String::from("fuel"),
                restart_count: 2,
            },
        ],
    }
}

fn sample_logs() -> LogTailResponse {
    LogTailResponse {
        lines: vec![LogLine {
            sequence: 1,
            timestamp_ms: 50,
            level: String::from("info"),
            message: String::from("daemon started"),
        }],
        dropped_lines: 0,
    }
}

fn sample_event() -> ApiEvent {
    ApiEvent {
        sequence: 7,
        timestamp_ms: 70,
        class: EventClass::ContactWindow.code(),
        contact_window: Some(ContactWindowEvent {
            peer_id: String::from("peer-1"),
            start_ms: 100,
            end_ms: 200,
            active: true,
        }),
        ..ApiEvent::default()
    }
}

#[test]
fn credentials_file_security_redaction_and_structured_cli_errors() {
    let dir = temp_dir("credentials");
    let path = dir.join("session.json");
    let token = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let admin = vec![1_u8, 2, 3];
    let read = vec![4_u8, 5, 6];
    let credentials =
        SessionCredentials::from_parts(token.clone(), admin.clone(), read.clone()).unwrap();
    let debug = format!("{credentials:?}");
    assert!(!debug.contains(&token));
    assert!(debug.contains("[redacted]"));
    let file = serde_json::json!({
        "bearer_token": token,
        "admin_chain": admin,
        "read_only_chain": read,
    });
    std::fs::write(&path, serde_json::to_vec(&file).unwrap()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let loaded = SessionCredentials::load(&path).unwrap();
    assert_eq!(loaded.bearer_token(), token);
    assert_eq!(loaded.admin_chain(), admin.as_slice());
    assert_eq!(loaded.read_only_chain(), read.as_slice());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(matches!(
            SessionCredentials::load(&path).unwrap_err().kind,
            CliErrorKind::Credentials
        ));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    assert!(SessionCredentials::from_parts(String::from("short"), admin, read).is_err());

    let mut out = Vec::new();
    let mut err = Vec::new();
    let exit = run_with_args(
        &[
            String::from("--json"),
            String::from("--session-file"),
            dir.join("missing.json").display().to_string(),
            String::from("status"),
        ],
        &mut out,
        &mut err,
    );
    assert_eq!(exit, 3);
    assert!(out.is_empty());
    let error_payload: serde_json::Value = serde_json::from_slice(&err).unwrap();
    assert_eq!(error_payload["ok"], false);
    assert_eq!(error_payload["error"]["kind"], "credentials");
    cleanup(&dir);
}

#[test]
fn headless_workflow_against_mock_daemon_local_api() {
    let dir = temp_dir("daemon");
    let endpoint = test_endpoint(&dir, "workflow");
    let session_path = dir.join("session.json");
    let host = MockHostNetwork::new();
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(host.clone()),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([7_u8; 32]),
    )
    .unwrap();
    daemon.write_session_file(&session_path).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&session_path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    let credentials = SessionCredentials::load(&session_path).unwrap();
    let token = credentials.bearer_token().to_string();
    let read_only = credentials.read_only_chain().to_vec();
    let client = LocalApiClient::new(endpoint.clone(), credentials);
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());
    let mut globals = GlobalOptions::default();

    // status + no-secret leak.
    let handle = serve_n(&server, 1);
    let status = execute(&Command::Status, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(status.payload["role"], "headless-relay");
    assert!(!status.human.contains(&token));
    assert!(!format!("{:?}", status.payload).contains(&token));

    // config explain shows provenance chains.
    let handle = serve_n(&server, 1);
    let explain = execute(&Command::ConfigExplain, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert!(explain.human.contains("node.role"));
    assert!(explain.human.contains("compiled_defaults"));
    assert!(!explain.human.contains("user_configuration:node-config"));
    assert!(!explain.human.contains("signed_policy:"));
    let entries = explain.payload["entries"].as_array().unwrap();
    assert!(
        entries
            .iter()
            .all(|entry| !entry["layers"].as_array().unwrap().is_empty())
    );

    // plan and apply with confirmation gate.
    let plan = Command::ConfigPlan {
        expected_generation: 0,
        desired_toml: String::from("[network]\nmax_peers = 32\n"),
    };
    let handle = serve_n(&server, 1);
    let plan_output = execute(&plan, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(plan_output.payload["next_generation"], 1);
    assert!(plan_output.human.contains("network.max_peers"));

    let apply = Command::ConfigApply {
        expected_generation: 0,
        desired_toml: String::from("[network]\nmax_peers = 32\n"),
        idempotency_key: String::from("apply-headless"),
    };
    assert!(matches!(
        execute(&apply, &client, &globals).unwrap_err().kind,
        CliErrorKind::ConfirmationRequired
    ));
    globals.confirm = true;
    let handle = serve_n(&server, 1);
    let applied = execute(&apply, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(applied.payload["generation"], 1);
    assert!(applied.human.contains("network.max_peers"));

    // Two-call views and plain views.
    let handle = serve_n(&server, 2);
    let crypto = execute(&Command::CryptoStatus, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert!(crypto.human.contains("crypto status"));
    let handle = serve_n(&server, 1);
    let workloads = execute(&Command::Workloads, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert!(workloads.human.contains("control-plane"));
    let handle = serve_n(&server, 1);
    let logs = execute(
        &Command::LogTail {
            max_lines: 10,
            follow: false,
            follow_polls: None,
        },
        &client,
        &globals,
    )
    .unwrap();
    handle.join().unwrap().unwrap();
    assert!(logs.human.contains("daemon started"));
    let handle = serve_n(&server, 1);
    let events = execute(&Command::Subscribe { after_sequence: 0 }, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert!(events.human.contains("events:"));

    // Doctor repair and emergency stop both require confirm and honor token.
    let handle = serve_n(&server, 1);
    let doctor = execute(&Command::Doctor { repair: true }, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(doctor.payload["healthy"], true);
    let emergency = Command::EmergencyStop {
        reason: String::from("headless test"),
        idempotency_key: String::from("em-headless"),
    };
    let handle = serve_n(&server, 1);
    let stopped = execute(&emergency, &client, &globals).unwrap();
    handle.join().unwrap().unwrap();
    assert_eq!(stopped.payload["completed"], true);
    assert_eq!(stopped.payload["identity_preserved"], true);
    assert_eq!(stopped.payload["ledger_preserved"], true);

    // An attenuated read-only chain cannot authorize emergency stop.
    let readonly_credentials =
        SessionCredentials::from_parts(token.clone(), read_only.clone(), read_only).unwrap();
    let readonly_client = LocalApiClient::new(endpoint.clone(), readonly_credentials);
    let handle = serve_n(&server, 1);
    let denied = execute(
        &Command::EmergencyStop {
            reason: String::from("denied"),
            idempotency_key: String::from("em-denied"),
        },
        &readonly_client,
        &globals,
    )
    .unwrap_err();
    handle.join().unwrap().unwrap();
    assert_eq!(denied.kind, CliErrorKind::Unauthorized);
    assert_eq!(denied.exit_code(), 5);
    assert!(!denied.message.contains(&token));

    // WorkflowCall reaches the daemon API with the matching session chain.
    let handle = serve_n(&server, 2);
    let denied_workflow = readonly_client
        .workflow_call("system.reset", "{}", &[], "wf-denied")
        .unwrap_err();
    let invalid_workflow = client
        .workflow_call("Invalid.status", "{}", &[], "")
        .unwrap_err();
    handle.join().unwrap().unwrap();
    assert_eq!(denied_workflow.kind, CliErrorKind::Unauthorized);
    assert!(
        invalid_workflow
            .message
            .contains("operation may contain only"),
        "{}",
        invalid_workflow.message
    );

    drop(server);
    drop(client);
    drop(readonly_client);
    cleanup(&dir);
}

#[test]
fn headless_binary_workflow_json_and_confirmation_codes() {
    let dir = temp_dir("binary");
    let endpoint = test_endpoint(&dir, "binary");
    let session_path = dir.join("session.json");
    let daemon = Daemon::start(
        DaemonConfig::new(
            NodeRole::HeadlessRelay,
            Box::new(MockHostNetwork::new()),
            Box::new(MemoryJournal::new()),
        )
        .with_signing_seed([8_u8; 32]),
    )
    .unwrap();
    daemon.write_session_file(&session_path).unwrap();
    let token = SessionCredentials::load(&session_path)
        .unwrap()
        .bearer_token()
        .to_string();
    let server = Arc::new(daemon.local_server(endpoint.clone()).unwrap());

    let handle = serve_n(&server, 1);
    let output = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("status")
        .output()
        .unwrap();
    handle.join().unwrap().unwrap();
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stdout.contains(&token));
    assert!(!stderr.contains(&token));
    let parsed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(parsed["role"], "headless-relay");
    assert_eq!(parsed["generation"], 0);

    let denied = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("emergency-stop")
        .arg("--reason")
        .arg("test")
        .arg("--idempotency-key")
        .arg("em-1")
        .output()
        .unwrap();
    assert_eq!(denied.status.code(), Some(2));
    let denied_err: serde_json::Value = serde_json::from_slice(&denied.stderr).unwrap();
    assert_eq!(denied_err["error"]["kind"], "confirmation_required");

    let handle = serve_n(&server, 1);
    let confirmed = ProcessCommand::new(env!("CARGO_BIN_EXE_netctl"))
        .arg("--socket")
        .arg(endpoint.name())
        .arg("--session-file")
        .arg(&session_path)
        .arg("--json")
        .arg("--confirm")
        .arg("emergency-stop")
        .arg("--reason")
        .arg("test")
        .arg("--idempotency-key")
        .arg("em-1")
        .output()
        .unwrap();
    handle.join().unwrap().unwrap();
    assert!(
        confirmed.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&confirmed.stderr)
    );
    let stopped: serde_json::Value = serde_json::from_slice(&confirmed.stdout).unwrap();
    assert_eq!(stopped["completed"], true);
    assert!(!String::from_utf8_lossy(&confirmed.stdout).contains(&token));

    drop(server);
    cleanup(&dir);
}

#[test]
fn config_patch_flag_aliases_file_patch() {
    let dir = temp_dir("patch-alias");
    let patch = dir.join("change.toml");
    std::fs::write(&patch, "[network]\nmax_peers = 16\n").unwrap();
    let parsed = parse_args(vec![
        String::from("config"),
        String::from("plan"),
        String::from("--expected-generation"),
        String::from("3"),
        String::from("--patch"),
        patch.display().to_string(),
    ])
    .unwrap();
    match parsed.command {
        Command::ConfigPlan {
            expected_generation,
            desired_toml,
        } => {
            assert_eq!(expected_generation, 3);
            assert_eq!(desired_toml, "[network]\nmax_peers = 16\n");
        }
        other => panic!("unexpected command {other:?}"),
    }
    cleanup(&dir);
}
