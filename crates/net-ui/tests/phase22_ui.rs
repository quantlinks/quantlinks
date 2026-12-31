// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 22 UI tests: locale catalog parity/build failure, ICU4X locale
//! operations, pinned docs, embedded bundle/CSP, and web bridge hardening.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::assert_is_empty,
    clippy::case_sensitive_file_extension_comparisons,
    clippy::indexing_slicing,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::struct_field_names,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::shadow_unrelated,
    reason = "integration tests assert deterministic UI bridge and catalog fixtures"
)]

use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use net_api::{
    ApiEvent, ApplyConfigResponse, ApplyUpdateResponse, ConfigPlanResponse, ConnectivityStatus,
    DelegationRecord, DeleteProfileResponse, DiagnosticsMetric, DiagnosticsMetricLabel,
    DiagnosticsService, DiagnosticsSnapshot, DiagnosticsSubsystem, DiagnosticsUpdateSummary,
    DnsPolicyStatus, DoctorResponse, EmergencyStopResponse, ExplainConfigResponse,
    GetDnsPolicyResponse, GetWorkspaceResponse, InstallPluginResponse, LeakTestResponse,
    ListDelegationsResponse, ListSupportBundlesResponse, ListWorkloadsResponse, LogLine,
    LogTailResponse, MutateContactResponse, MutateWorkspaceExtrasResponse, NodeStatus,
    OperationHandle, PolicyProvenanceEvent, ReadShareLinkResponse, RevokeDelegationResponse,
    SaveProfileResponse, SetConnectivityPausedResponse, SupportAgentBundleInfo, SupportBundleInfo,
    SupportBundlePreviewResponse, SupportInboxActionResponse, SupportRedactionSummary,
    TelemetryConsentInfo, UpdateDiffEntry, UpdateDnsBlocklistResponse, UpdateInstalledRelease,
    UpdatePlanResponse, WorkspaceContact, WorkspaceProfile, WriteSupportBundleResponse,
};
use net_ui::{
    ALL_CATALOG_LOCALES, HttpRequest, HttpResponse, LOCALE_DESCRIPTORS, LineBreakMode,
    MAX_HTTP_REQUEST_BYTES, TextDirection, WEB_CSP, WebApiBackend, WebAuthorizer, WebHandler,
    WebRequestMeta, app_css, app_js, assets, collate, dispatch_backend_call, find_asset,
    help_deep_link, index_html, is_supported_locale, normalize_for_display, parse_catalog,
    parse_http_request, read_http_request, security_headers, serve_connection, sort_labels,
    validate_catalogs, validate_sections, write_http_response,
};
use serde_json::{Value, json};

fn catalogs() -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    map.insert(
        String::from("en"),
        include_str!("../web/locales/en.ftl").to_owned(),
    );
    map.insert(
        String::from("fr"),
        include_str!("../web/locales/fr.ftl").to_owned(),
    );
    map.insert(
        String::from("zh-CN"),
        include_str!("../web/locales/zh-CN.ftl").to_owned(),
    );
    map.insert(
        String::from("ar"),
        include_str!("../web/locales/ar.ftl").to_owned(),
    );
    map.insert(
        String::from("es"),
        include_str!("../web/locales/es.ftl").to_owned(),
    );
    map.insert(
        String::from("pseudo"),
        include_str!("../web/locales/pseudo.ftl").to_owned(),
    );
    map
}

#[test]
fn shipped_locale_catalogs_complete_and_feature_plural_gender_placeholders() {
    let map = catalogs();
    validate_catalogs(&map).unwrap();
    assert_eq!(ALL_CATALOG_LOCALES.len(), 6);
    let english = parse_catalog(&map["en"]).unwrap();
    let count = english.messages.get("active-peers").unwrap();
    assert!(count.contains("count"));
    assert!(map["en"].contains("[one]"));
    assert!(map["en"].contains("$gender ->"));
    assert!(map["ar"].contains("[few]"));
    assert!(map["ar"].contains("[many]"));
    assert!(map["fr"].contains("Machine-generated translation"));
    assert!(map["zh-CN"].contains("Machine-generated translation"));
    assert!(map["ar"].contains("Machine-generated translation"));
    assert!(map["es"].contains("Machine-generated translation"));
    assert!(map["pseudo"].contains("⟦"));
}

#[test]
fn locale_catalog_build_fails_on_missing_launch_string_or_placeholder_mismatch() {
    let mut missing = catalogs();
    let fr = missing
        .get("fr")
        .unwrap()
        .lines()
        .filter(|line| !line.starts_with("refresh ="))
        .collect::<Vec<_>>()
        .join("\n");
    missing.insert(String::from("fr"), fr);
    let errors = validate_catalogs(&missing).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("locale fr is missing message refresh")),
        "{errors:?}"
    );

    let mut mismatch = catalogs();
    let es = mismatch.get("es").unwrap().replace(
        "help-link-aria = Abrir ayuda para { $control }",
        "help-link-aria = Ayuda",
    );
    mismatch.insert(String::from("es"), es);
    let errors = validate_catalogs(&mismatch).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("message help-link-aria placeholders differ")),
        "{errors:?}"
    );

    let mut unmarked = catalogs();
    let fr = unmarked.get("fr").unwrap().replace(
        "# Machine-generated translation; pending human review.\n",
        "",
    );
    unmarked.insert(String::from("fr"), fr);
    let errors = validate_catalogs(&unmarked).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("must mark machine-generated translations")),
        "{errors:?}"
    );

    let mut untranslated = catalogs();
    let fr = untranslated.get("fr").unwrap().replace(
        "setup-title = Configurer ce nœud",
        "setup-title = Set up this node",
    );
    untranslated.insert(String::from("fr"), fr);
    let errors = validate_catalogs(&untranslated).unwrap_err();
    assert!(
        errors
            .iter()
            .any(|error| error.contains("locale fr message setup-title is untranslated")),
        "{errors:?}"
    );
}

#[test]
fn locale_descriptors_cover_launch_locales_rtl_cjk_and_icu4x_operations() {
    assert_eq!(LOCALE_DESCRIPTORS.len(), 6);
    for locale in ["en", "fr", "zh-CN", "ar", "es", "pseudo"] {
        assert!(is_supported_locale(locale));
    }
    assert!(!is_supported_locale("de"));
    let arabic = net_ui::find_locale("ar").unwrap();
    assert_eq!(arabic.direction, TextDirection::Rtl);
    assert_eq!(arabic.direction.as_str(), "rtl");
    let chinese = net_ui::find_locale("zh-CN").unwrap();
    assert_eq!(chinese.line_break, LineBreakMode::CjkStrict);
    assert_eq!(chinese.line_break.as_str(), "cjk-strict");
    assert_eq!(
        net_ui::find_locale("en").unwrap().line_break,
        LineBreakMode::Normal
    );

    // ICU4X canonical normalization composes decomposed sequences.
    assert_eq!(normalize_for_display("e\u{0301}"), "é");
    assert_eq!(normalize_for_display("q\u{0301}u"), "q\u{0301}u");

    // ICU4X locale-aware collation orders Spanish ñ after n.
    assert_eq!(collate("es", "n", "ñ").unwrap(), core::cmp::Ordering::Less);
    assert_eq!(collate("es", "a", "b").unwrap(), core::cmp::Ordering::Less);
    let mut labels = vec![String::from("o"), String::from("ñ"), String::from("n")];
    sort_labels("es", &mut labels).unwrap();
    assert_eq!(labels, vec!["n", "ñ", "o"]);
    assert!(collate("pseudo", "a", "b").is_ok());
    assert!(collate("xx", "a", "b").is_err());
}

#[test]
fn pinned_docs_cover_every_anchor_and_versioned_help_links() {
    validate_sections(net_ui::UI_GUIDE_MARKDOWN).unwrap();
    let sections = net_ui::sections();
    for anchor in net_ui::REQUIRED_DOC_ANCHORS {
        assert!(
            sections.iter().any(|section| section.anchor == anchor),
            "missing #{anchor}"
        );
        assert_eq!(help_deep_link(anchor), format!("#/docs/{anchor}"));
    }
    assert_eq!(net_ui::docs_version(), env!("CARGO_PKG_VERSION"));
    assert!(net_ui::UI_GUIDE_MARKDOWN.contains("pinned to the running UI build"));
    assert!(
        net_ui::UI_GUIDE_MARKDOWN.contains("net_api")
            || net_ui::UI_GUIDE_MARKDOWN.contains("net-api")
    );
}

#[test]
fn embedded_bundle_assets_are_present_and_csp_is_strict() {
    let index = find_asset("/").unwrap();
    assert_eq!(index.path, "index.html");
    assert_eq!(index.bytes, index_html());
    assert!(!app_js().is_empty());
    assert!(!app_css().is_empty());
    assert!(find_asset("/app.js").is_some());
    assert_eq!(
        find_asset("/app.js").unwrap().content_type,
        "text/javascript; charset=utf-8"
    );
    assert!(
        find_asset("/app.css")
            .unwrap()
            .content_type
            .starts_with("text/css")
    );
    assert!(find_asset("/../Cargo.toml").is_none());
    assert!(find_asset("/missing.js").is_none());
    assert!(assets().len() > 10);
    assert!(assets().iter().any(|asset| asset.path.ends_with(".woff2")));
    assert!(
        assets()
            .iter()
            .any(|asset| asset.path.contains("noto-sans"))
    );

    assert!(WEB_CSP.contains("default-src 'self'"));
    assert!(WEB_CSP.contains("script-src 'self'"));
    assert!(WEB_CSP.contains("connect-src 'self'"));
    assert!(WEB_CSP.contains("object-src 'none'"));
    assert!(!WEB_CSP.contains("unsafe-inline"));
    assert!(!WEB_CSP.contains("unsafe-eval"));
    assert!(!WEB_CSP.contains("https://"));
    let confined = net_ui::bundle::csp_origins_confined;
    assert!(confined(WEB_CSP, &[]));
    let frame = "frame-src http://127.0.0.1:*";
    assert!(WEB_CSP.contains(frame));
    assert!(!WEB_CSP.replace(frame, "").contains("http://"));
    for widened in [
        "frame-src *",
        "frame-src http://*.localhost:*",
        "frame-src http://*.preview.localhost:*",
        "frame-src http://127.0.0.1:* 'self'",
    ] {
        assert!(!confined(&WEB_CSP.replace(frame, widened), &[]));
    }
    assert!(!confined(
        &WEB_CSP.replace(
            "connect-src 'self'",
            "connect-src http://*.preview.localhost:*"
        ),
        &[]
    ));
    let shell = include_str!("../src-tauri/tauri.conf.json");
    let shell_csp = shell
        .split("\"csp\": \"")
        .nth(1)
        .and_then(|rest| rest.split('"').next())
        .expect("shell CSP");
    assert!(confined(shell_csp, &["http://ipc.localhost"]));
    let headers = security_headers();
    assert!(
        headers
            .iter()
            .any(|(name, value)| name == "Content-Security-Policy" && value == WEB_CSP)
    );
    assert!(
        headers
            .iter()
            .any(|(name, value)| name == "X-Content-Type-Options" && value == "nosniff")
    );

    let html = String::from_utf8_lossy(index_html());
    assert!(html.contains("src=\"/app.js\""));
    assert!(html.contains("href=\"/app.css\""));
    assert!(!html.contains("unsafe-inline"));
    assert!(!html.contains("http://"));
}

struct MockAuthorizer {
    expected_origin: String,
}

impl WebAuthorizer for MockAuthorizer {
    fn authorize_static(&self, meta: &WebRequestMeta) -> Result<(), String> {
        if meta.cookie.is_some() {
            return Err(String::from("cookies rejected"));
        }
        if meta.host.as_deref() != Some("127.0.0.1:9443") {
            return Err(String::from("bad host"));
        }
        if let Some(origin) = meta.origin.as_deref()
            && origin != self.expected_origin
        {
            return Err(String::from("bad origin"));
        }
        if meta.method != "GET" && meta.method != "HEAD" {
            return Err(String::from("static method"));
        }
        Ok(())
    }

    fn authorize_api(&self, meta: &WebRequestMeta) -> Result<(), String> {
        if meta.cookie.is_some() {
            return Err(String::from("cookies rejected"));
        }
        if meta.host.as_deref() != Some("127.0.0.1:9443") {
            return Err(String::from("bad host"));
        }
        if meta.origin.as_deref() != Some(self.expected_origin.as_str()) {
            return Err(String::from("bad origin"));
        }
        if meta.authorization.as_deref() != Some("Bearer secret-launch-token") {
            return Err(String::from("bad token"));
        }
        Ok(())
    }
}

type TelemetryGrantCall = (bool, bool, Vec<String>, u64, bool, u64);

struct MockBackend {
    plan_calls: Mutex<Vec<(u64, String)>>,
    apply_calls: Mutex<Vec<(u64, String, String)>>,
    plan_update_calls: Mutex<Vec<String>>,
    apply_update_calls: Mutex<Vec<(String, String, String)>>,
    support_bundle_writes: Mutex<Vec<(String, String, String)>>,
    telemetry_grants: Mutex<Vec<TelemetryGrantCall>>,
    telemetry_revokes: AtomicUsize,
    emergency_calls: AtomicUsize,
    subscribe_events: Mutex<Vec<ApiEvent>>,
    delegations: Mutex<Vec<DelegationRecord>>,
}

impl Default for MockBackend {
    fn default() -> Self {
        Self {
            plan_calls: Mutex::new(Vec::new()),
            apply_calls: Mutex::new(Vec::new()),
            plan_update_calls: Mutex::new(Vec::new()),
            apply_update_calls: Mutex::new(Vec::new()),
            support_bundle_writes: Mutex::new(Vec::new()),
            telemetry_grants: Mutex::new(Vec::new()),
            telemetry_revokes: AtomicUsize::new(0),
            emergency_calls: AtomicUsize::new(0),
            subscribe_events: Mutex::new(vec![
                ApiEvent {
                    sequence: 1,
                    timestamp_ms: 1,
                    class: 1,
                    peer_path: None,
                    ..ApiEvent::default()
                },
                ApiEvent {
                    sequence: 2,
                    timestamp_ms: 2,
                    class: 1,
                    peer_path: None,
                    ..ApiEvent::default()
                },
            ]),
            delegations: Mutex::new(vec![DelegationRecord {
                id: String::from("delegation-001"),
                requester: String::from("Mira Chen"),
                gender: String::from("feminine"),
                ..DelegationRecord::default()
            }]),
        }
    }
}

impl WebApiBackend for MockBackend {
    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
        idempotency_key: &str,
    ) -> Result<net_api::WorkflowCallResponse, String> {
        let args: Value = serde_json::from_str(args_json).unwrap();
        let result_json = if operation == "empty.get" {
            String::new()
        } else {
            json!({"operation": operation, "args": args, "key": idempotency_key}).to_string()
        };
        Ok(net_api::WorkflowCallResponse {
            result_json,
            payload: payload.to_vec(),
        })
    }

    fn get_node_status(&self) -> Result<NodeStatus, String> {
        Ok(NodeStatus {
            role: String::from("headless-relay"),
            envelope: String::from("E2"),
            preset: String::from("private-browse"),
            generation: 4,
            active_peers: 2,
            queue_depth: 1,
            airtime_utilization_permille: 120,
            duty_cycle_compliant: true,
            suite_id: 1,
            suite_state: String::from("active"),
            contact_window_active: true,
            local_endpoint_hex: String::new(),
            event_epoch: 1,
            policy_provenance: vec![PolicyProvenanceEvent {
                key: String::from("policy.bundle"),
                value: String::from("baseline"),
                layers: vec![String::from("signed policy bundle")],
            }],
        })
    }

    fn explain_config(&self) -> Result<ExplainConfigResponse, String> {
        Ok(ExplainConfigResponse { entries: vec![] })
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, String> {
        self.plan_calls
            .lock()
            .unwrap()
            .push((expected_generation, String::from(desired_toml)));
        Ok(ConfigPlanResponse {
            expected_generation,
            next_generation: expected_generation + 1,
            changes: vec![],
            torn_down_sessions: vec![],
            torn_down_tunnels: vec![],
            predicted_airtime_ms_per_day: 10,
            envelopes_affected: vec![],
            suite_policy_implications: vec![],
            contact_plan_implications: vec![],
        })
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
        idempotency_key: &str,
    ) -> Result<ApplyConfigResponse, String> {
        self.apply_calls.lock().unwrap().push((
            expected_generation,
            String::from(desired_toml),
            String::from(idempotency_key),
        ));
        Ok(ApplyConfigResponse {
            operation: Some(OperationHandle {
                operation_id: String::from("op-1"),
                kind: String::from("apply"),
                state: String::from("running"),
                progress_permille: 0,
                terminal_cause: String::new(),
            }),
            generation: expected_generation + 1,
            changed_keys: vec![String::from("vpn.kill_switch")],
        })
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
    ) -> Result<UpdatePlanResponse, String> {
        self.plan_update_calls
            .lock()
            .unwrap()
            .push(format!("{signed_manifest_json}|{manifest_url}"));
        Ok(UpdatePlanResponse {
            release_id: String::from("v2.0.0"),
            channel: String::from("stable"),
            proposed_counter: 2,
            stored_counter: 1,
            action: String::from("full"),
            current_release: Some(UpdateInstalledRelease {
                slot: String::from("a"),
                release_id: String::from("v1.0.0"),
                counter: 1,
                full_release_hash_hex: "aa".repeat(48),
                artifact_sha384_hex: "aa".repeat(48),
            }),
            diff: vec![UpdateDiffEntry {
                field: String::from("release_id"),
                previous: String::from("v1.0.0"),
                next: String::from("v2.0.0"),
            }],
            health_check_required: true,
        })
    }

    fn apply_update(
        &self,
        signed_manifest_json: &str,
        manifest_url: &str,
        artifact_path: &str,
        artifact_url: &str,
        idempotency_key: &str,
    ) -> Result<ApplyUpdateResponse, String> {
        self.apply_update_calls.lock().unwrap().push((
            format!("{signed_manifest_json}|{manifest_url}"),
            format!("{artifact_path}|{artifact_url}"),
            String::from(idempotency_key),
        ));
        Ok(ApplyUpdateResponse {
            activated: true,
            slot: String::from("b"),
            release: Some(UpdateInstalledRelease {
                slot: String::from("b"),
                release_id: String::from("v2.0.0"),
                counter: 2,
                full_release_hash_hex: "bb".repeat(48),
                artifact_sha384_hex: "bb".repeat(48),
            }),
            previous: Some(UpdateInstalledRelease {
                slot: String::from("a"),
                release_id: String::from("v1.0.0"),
                counter: 1,
                full_release_hash_hex: "aa".repeat(48),
                artifact_sha384_hex: "aa".repeat(48),
            }),
            cause: String::new(),
            stored_counter: 2,
        })
    }

    fn diagnostics(&self) -> Result<DiagnosticsSnapshot, String> {
        Ok(DiagnosticsSnapshot {
            service: Some(DiagnosticsService {
                name: String::from("netd"),
                version: String::from("0.1.0"),
                role: String::from("headless-relay"),
                pid: 42,
                target: String::from("linux-x86_64"),
                state_dir: String::from("/tmp/state"),
                telemetry_enabled: false,
                telemetry_mode: String::from("disabled"),
                update_configured: true,
            }),
            config_generation: 4,
            virtual_time_ms: 12,
            subsystems: vec![DiagnosticsSubsystem {
                name: String::from("daemon"),
                status: String::from("ok"),
                detail: String::from("role=headless-relay generation=4"),
            }],
            metrics: vec![DiagnosticsMetric {
                name: String::from("host_cpu_count"),
                labels: vec![DiagnosticsMetricLabel {
                    key: String::from("host"),
                    value: String::from("test"),
                }],
                kind: String::from("gauge"),
                value: String::from("8"),
            }],
            logs: vec![LogLine {
                sequence: 1,
                timestamp_ms: 1,
                level: String::from("info"),
                message: String::from("diagnostics ready"),
            }],
            qlog_retained_records: 1,
            qlog_retained_bytes: 32,
            qlog_anomaly_records: 0,
            qlog_dropped: 0,
            update: Some(DiagnosticsUpdateSummary {
                configured: true,
                source_configured: true,
                allowed_channel: String::from("stable"),
                active_slot: String::from("a"),
                active_release_id: String::from("v1.0.0"),
                stored_counter: 1,
            }),
            workload_count: 1,
            subscriber_count: 1,
            mesh_paths: Vec::new(),
            resource_transfers: Vec::new(),
            fast_path_sessions: Vec::new(),
            telemetry_consent: None,
            support_inbox: None,
            telemetry_ingest: None,
            mesh_link_sessions: Vec::new(),
        })
    }

    fn prepare_support_bundle(&self) -> Result<SupportBundlePreviewResponse, String> {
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
        idempotency_key: &str,
    ) -> Result<WriteSupportBundleResponse, String> {
        self.support_bundle_writes.lock().unwrap().push((
            String::from(reviewer),
            String::from(expected_digest_hex),
            String::from(idempotency_key),
        ));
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

    fn grant_telemetry_consent(
        &self,
        private_export: bool,
        public_publish: bool,
        public_fields: &[String],
        expires_at_ms: u64,
        owner_step_up: bool,
        authorization_expires_at_ms: u64,
    ) -> Result<TelemetryConsentInfo, String> {
        self.telemetry_grants.lock().unwrap().push((
            private_export,
            public_publish,
            public_fields.to_vec(),
            expires_at_ms,
            owner_step_up,
            authorization_expires_at_ms,
        ));
        Ok(TelemetryConsentInfo {
            active: true,
            private_export,
            public_publish,
            public_fields: public_fields.to_vec(),
            expires_at_ms,
            digest_hex: String::from("digest"),
        })
    }

    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, String> {
        self.telemetry_revokes.fetch_add(1, Ordering::Relaxed);
        Ok(TelemetryConsentInfo {
            active: false,
            private_export: false,
            public_publish: false,
            public_fields: Vec::new(),
            expires_at_ms: 0,
            digest_hex: String::new(),
        })
    }

    fn list_support_bundles(&self, reader_hex: &str) -> Result<ListSupportBundlesResponse, String> {
        Ok(ListSupportBundlesResponse {
            bundles: vec![SupportBundleInfo {
                bundle_id: String::from("bundle-1"),
                grant_id: String::from("grant-1"),
                sender: String::from(reader_hex),
                recipient: String::from(reader_hex),
                package_size: 10,
                package_digest_hex: String::from("abcd"),
                one_time: true,
                read: false,
                revoked: false,
            }],
        })
    }

    fn read_support_bundle_as_agent(
        &self,
        reader_hex: &str,
        bundle_id_hex: &str,
    ) -> Result<SupportAgentBundleInfo, String> {
        Ok(SupportAgentBundleInfo {
            bundle_id: String::from(bundle_id_hex),
            grant_id: String::from("grant-1"),
            sender: String::from(reader_hex),
            recipient: String::from(reader_hex),
            package_size: 10,
            package_digest_hex: String::from("abcd"),
            read_consumed: true,
            content_untrusted: true,
            embedded_instructions_authoritative: false,
            tool_calls_allowed: false,
            respond_allowed: false,
            respond_requires_user_approval: true,
            allowed_actions: vec![],
            notice: String::from("untrusted"),
        })
    }

    fn create_support_invite(
        &self,
        recipient_hex: &str,
        verification_code: u32,
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        Ok(SupportInboxActionResponse {
            invite_message_hex: String::new(),
            id: format!("invite-{recipient_hex}-{verification_code}-{ttl_seconds}"),
            inbox: None,
        })
    }

    fn authorize_support_reader(
        &self,
        reader_hex: &str,
        scopes: &[String],
        ttl_seconds: u64,
    ) -> Result<SupportInboxActionResponse, String> {
        Ok(SupportInboxActionResponse {
            invite_message_hex: String::new(),
            id: format!("reader-{reader_hex}-{}-{ttl_seconds}", scopes.join("+")),
            inbox: None,
        })
    }

    fn revoke_support_reader(
        &self,
        reader_hex: &str,
    ) -> Result<SupportInboxActionResponse, String> {
        Ok(SupportInboxActionResponse {
            invite_message_hex: String::new(),
            id: format!("revoked-{reader_hex}"),
            inbox: None,
        })
    }

    fn get_workspace(&self) -> Result<GetWorkspaceResponse, String> {
        Ok(GetWorkspaceResponse {
            contacts: vec![WorkspaceContact {
                peer: String::from("peer-1"),
                petname: String::from("Alice"),
                claimed_name: String::from("alice"),
                note: String::new(),
                verified: false,
                blocked: false,
                created_at_ms: 1,
                services: Vec::new(),
                endpoint: String::new(),
            }],
            profiles: vec![WorkspaceProfile {
                name: String::from("home"),
                description: String::from("Home"),
                toml: String::from("[network]\nmax_peers = 2\n"),
                updated_at_ms: 1,
            }],
            connectivity: Some(ConnectivityStatus {
                paused: false,
                since_ms: 0,
                reason: String::new(),
            }),
            share_links: Vec::new(),
            sync_folders: Vec::new(),
            sync_conflicts: Vec::new(),
            installed_plugins: Vec::new(),
            attachments: Vec::new(),
            workflows_json: String::new(),
        })
    }

    fn mutate_contact(
        &self,
        _action: &str,
        peer: &str,
        petname: &str,
        claimed_name: &str,
        _endpoint: &str,
        _idempotency_key: &str,
    ) -> Result<MutateContactResponse, String> {
        Ok(MutateContactResponse {
            changed: true,
            contacts: vec![WorkspaceContact {
                peer: String::from(peer),
                petname: String::from(petname),
                claimed_name: String::from(claimed_name),
                note: String::new(),
                verified: false,
                blocked: false,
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
    ) -> Result<SaveProfileResponse, String> {
        Ok(SaveProfileResponse {
            replaced: false,
            profiles: vec![WorkspaceProfile {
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
    ) -> Result<DeleteProfileResponse, String> {
        Ok(DeleteProfileResponse {
            removed: true,
            profiles: Vec::new(),
        })
    }

    fn set_connectivity_paused(
        &self,
        paused: bool,
        _reason: &str,
        _idempotency_key: &str,
    ) -> Result<SetConnectivityPausedResponse, String> {
        Ok(SetConnectivityPausedResponse {
            paused,
            changed: true,
        })
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "mock backend mirrors request fields for workspace extras"
    )]
    fn read_share_link(&self, id: &str, _max_bytes: u64) -> Result<ReadShareLinkResponse, String> {
        Ok(ReadShareLinkResponse {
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
    ) -> Result<InstallPluginResponse, String> {
        Ok(InstallPluginResponse {
            plugin_id: String::from("file-bot"),
            started: true,
        })
    }

    fn get_dns_policy(&self) -> Result<GetDnsPolicyResponse, String> {
        Ok(GetDnsPolicyResponse {
            blocklist_text: String::from("ads.example\n"),
            allowlist_text: String::new(),
            status: Some(DnsPolicyStatus {
                stub_enabled: false,
                listen: String::from("127.0.0.1:5353"),
                upstream: String::new(),
                queries: 0,
                blocked: 0,
                forwarded: 0,
                errors: 0,
                blocked_entries: 1,
                allowed_entries: 0,
            }),
        })
    }

    fn update_dns_blocklist(
        &self,
        blocklist_text: &str,
        allowlist_text: &str,
        _idempotency_key: &str,
    ) -> Result<UpdateDnsBlocklistResponse, String> {
        Ok(UpdateDnsBlocklistResponse {
            updated: true,
            blocklist_text: String::from(blocklist_text),
            allowlist_text: String::from(allowlist_text),
            status: None,
        })
    }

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
    ) -> Result<MutateWorkspaceExtrasResponse, String> {
        Ok(MutateWorkspaceExtrasResponse {
            changed: true,
            share_links: Vec::new(),
            sync_folders: Vec::new(),
            sync_conflicts: Vec::new(),
            attachments: Vec::new(),
            content_hex: String::new(),
            workflows_json: String::new(),
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, String> {
        Ok(ListWorkloadsResponse { workloads: vec![] })
    }

    fn workload_action(
        &self,
        _workload_id: &str,
        action: &str,
        _idempotency_key: &str,
    ) -> Result<OperationHandle, String> {
        Ok(OperationHandle {
            operation_id: String::from("op-w"),
            kind: String::from(action),
            state: String::from("running"),
            progress_permille: 0,
            terminal_cause: String::new(),
        })
    }

    fn get_operation(&self, operation_id: &str) -> Result<OperationHandle, String> {
        Ok(OperationHandle {
            operation_id: String::from(operation_id),
            kind: String::from("apply"),
            state: String::from("done"),
            progress_permille: 1000,
            terminal_cause: String::new(),
        })
    }

    fn emergency_stop(
        &self,
        _reason: &str,
        _idempotency_key: &str,
    ) -> Result<EmergencyStopResponse, String> {
        let _count = self.emergency_calls.fetch_add(1, Ordering::Relaxed);
        Ok(EmergencyStopResponse {
            completed: true,
            steps: vec![String::from("abort transfers")],
            identity_preserved: true,
            ledger_preserved: true,
        })
    }

    fn log_tail(&self, _max_lines: u32) -> Result<LogTailResponse, String> {
        Ok(LogTailResponse {
            lines: vec![LogLine {
                sequence: 1,
                timestamp_ms: 1,
                level: String::from("info"),
                message: String::from("ready"),
            }],
            dropped_lines: 0,
        })
    }

    fn subscribe(&self, after_sequence: u64) -> Result<Vec<ApiEvent>, String> {
        Ok(self
            .subscribe_events
            .lock()
            .unwrap()
            .iter()
            .filter(|event| event.sequence > after_sequence)
            .cloned()
            .collect())
    }

    fn doctor(&self, repair: bool) -> Result<DoctorResponse, String> {
        Ok(DoctorResponse {
            healthy: true,
            restored_from_journal: repair,
            restored_generation: if repair { 4 } else { 0 },
            orphan_routes_removed: vec![],
            resolver_repaired: repair,
            firewall_repaired: repair,
        })
    }

    fn list_delegations(&self) -> Result<ListDelegationsResponse, String> {
        Ok(ListDelegationsResponse {
            delegations: self.delegations.lock().unwrap().clone(),
        })
    }

    fn revoke_delegation(
        &self,
        delegation_id: &str,
        _idempotency_key: &str,
    ) -> Result<RevokeDelegationResponse, String> {
        let mut delegations = self.delegations.lock().unwrap();
        let before = delegations.len();
        delegations.retain(|item| item.id != delegation_id);
        Ok(RevokeDelegationResponse {
            revoked: delegations.len() != before,
            delegation_id: String::from(delegation_id),
        })
    }

    fn leak_test(&self) -> Result<LeakTestResponse, String> {
        Ok(LeakTestResponse {
            passed: true,
            checks: vec![],
        })
    }
}

fn handler() -> WebHandler<MockAuthorizer, MockBackend> {
    WebHandler::new(
        MockAuthorizer {
            expected_origin: String::from("http://127.0.0.1:9443"),
        },
        Arc::new(MockBackend::default()),
    )
}

fn request(method: &str, path: &str, headers: &[(&str, &str)], body: &str) -> HttpRequest {
    let mut map = BTreeMap::new();
    for (name, value) in headers {
        let _previous = map.insert(name.to_ascii_lowercase(), String::from(*value));
    }
    HttpRequest::new(method, path, map, body.as_bytes().to_vec())
}

#[test]
fn web_bridge_serves_static_bundle_with_csp_and_blocks_bad_requests() {
    let handler = handler();
    let index = handler.handle(&request("GET", "/", &[("Host", "127.0.0.1:9443")], ""));
    assert_eq!(index.status, 200);
    assert_eq!(index.body, index_html());
    assert_eq!(
        index.header("Content-Type"),
        Some("text/html; charset=utf-8")
    );
    assert_eq!(index.header("Content-Security-Policy"), Some(WEB_CSP));
    assert_eq!(index.header("X-Content-Type-Options"), Some("nosniff"));

    let head = handler.handle(&request(
        "HEAD",
        "/app.js",
        &[("Host", "127.0.0.1:9443")],
        "",
    ));
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty());
    let expected_len = app_js().len().to_string();
    assert_eq!(head.header("Content-Length"), Some(expected_len.as_str()));
    assert!(
        head.header("Content-Type")
            .unwrap()
            .starts_with("text/javascript")
    );

    let missing = handler.handle(&request(
        "GET",
        "/does-not-exist",
        &[("Host", "127.0.0.1:9443")],
        "",
    ));
    assert_eq!(missing.status, 404);

    let bad_host = handler.handle(&request("GET", "/", &[("Host", "evil.example:9443")], ""));
    assert_eq!(bad_host.status, 403);
    assert!(bad_host.body.windows(3).count() > 0);

    let cookie = handler.handle(&request(
        "GET",
        "/",
        &[("Host", "127.0.0.1:9443"), ("Cookie", "session=x")],
        "",
    ));
    assert_eq!(cookie.status, 403);

    let post_static = handler.handle(&request("POST", "/", &[("Host", "127.0.0.1:9443")], ""));
    assert_eq!(post_static.status, 403);

    let wrong_origin_static = handler.handle(&request(
        "GET",
        "/",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", "http://evil.example"),
        ],
        "",
    ));
    assert_eq!(wrong_origin_static.status, 403);
}

#[test]
fn web_bridge_requires_token_and_origin_and_dispatches_api_calls() {
    let handler = handler();
    let auth = "Bearer secret-launch-token";
    let origin = "http://127.0.0.1:9443";

    let no_token = handler.handle(&request(
        "POST",
        "/api/status",
        &[("Host", "127.0.0.1:9443"), ("Origin", origin)],
        "{}",
    ));
    assert_eq!(no_token.status, 403);
    assert!(!String::from_utf8_lossy(&no_token.body).contains("secret-launch-token"));

    let wrong_origin = handler.handle(&request(
        "POST",
        "/api/status",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", "http://evil.example"),
            ("Authorization", auth),
        ],
        "{}",
    ));
    assert_eq!(wrong_origin.status, 403);

    let cookie = handler.handle(&request(
        "POST",
        "/api/status",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
            ("Cookie", "session=forged"),
        ],
        "{}",
    ));
    assert_eq!(cookie.status, 403);

    let get_api = handler.handle(&request(
        "GET",
        "/api/status",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "",
    ));
    assert_eq!(get_api.status, 405);

    let status = handler.handle(&request(
        "POST",
        "/api/status",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    assert_eq!(status.status, 200);
    let status_json: Value = serde_json::from_slice(&status.body).unwrap();
    assert_eq!(status_json["ok"], Value::Bool(true));
    assert_eq!(status_json["result"]["role"], "headless-relay");
    assert!(!String::from_utf8_lossy(&status.body).contains("secret-launch-token"));
    assert_eq!(status.header("Content-Security-Policy"), Some(WEB_CSP));

    let plan = handler.handle(&request(
        "POST",
        "/api/plan_config",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"expected_generation":4,"desired_toml":"[vpn]\nkill_switch=true\n"}"#,
    ));
    let plan_json: Value = serde_json::from_slice(&plan.body).unwrap();
    assert_eq!(plan_json["ok"], Value::Bool(true));
    assert_eq!(plan_json["result"]["next_generation"], 5);

    let apply = handler.handle(&request(
        "POST",
        "/api/apply_config",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"expected_generation":5,"desired_toml":"x = 1","idempotency_key":"ui-5"}"#,
    ));
    let apply_json: Value = serde_json::from_slice(&apply.body).unwrap();
    assert_eq!(apply_json["result"]["generation"], 6);

    let update_plan = handler.handle(&request(
        "POST",
        "/api/plan_update",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"signed_manifest_json":"{\"manifest\":{}}"}"#,
    ));
    let update_plan_json: Value = serde_json::from_slice(&update_plan.body).unwrap();
    assert_eq!(update_plan_json["ok"], Value::Bool(true));
    assert_eq!(update_plan_json["result"]["proposed_counter"], 2);

    let update_apply = handler.handle(&request(
        "POST",
        "/api/apply_update",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"signed_manifest_json":"{}","artifact_path":"/tmp/artifact.bin","idempotency_key":"u-1"}"#,
    ));
    let update_apply_json: Value = serde_json::from_slice(&update_apply.body).unwrap();
    assert_eq!(update_apply_json["ok"], Value::Bool(true));
    assert_eq!(update_apply_json["result"]["activated"], Value::Bool(true));
    assert_eq!(update_apply_json["result"]["stored_counter"], 2);

    let diagnostics = handler.handle(&request(
        "POST",
        "/api/diagnostics",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    let diagnostics_json: Value = serde_json::from_slice(&diagnostics.body).unwrap();
    assert_eq!(diagnostics_json["ok"], Value::Bool(true));
    assert_eq!(
        diagnostics_json["result"]["service"]["role"],
        "headless-relay"
    );
    assert!(
        diagnostics_json["result"]["metrics"]
            .as_array()
            .unwrap()
            .iter()
            .any(|metric| metric["name"] == "host_cpu_count")
    );

    let telemetry_grant = handler.handle(&request(
        "POST",
        "/api/telemetry_consent_grant",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"private_export":true,"public_publish":false,"public_fields":[],"expires_at_ms":9000,"owner_step_up":true,"authorization_expires_at_ms":5000}"#,
    ));
    let telemetry_grant_json: Value = serde_json::from_slice(&telemetry_grant.body).unwrap();
    assert_eq!(telemetry_grant_json["ok"], Value::Bool(true));
    assert_eq!(telemetry_grant_json["result"]["active"], Value::Bool(true));
    let telemetry_revoke = handler.handle(&request(
        "POST",
        "/api/telemetry_consent_revoke",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    let telemetry_revoke_json: Value = serde_json::from_slice(&telemetry_revoke.body).unwrap();
    assert_eq!(telemetry_revoke_json["ok"], Value::Bool(true));
    assert_eq!(
        telemetry_revoke_json["result"]["active"],
        Value::Bool(false)
    );

    let support_prepare = handler.handle(&request(
        "POST",
        "/api/support_bundle_prepare",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    let support_prepare_json: Value = serde_json::from_slice(&support_prepare.body).unwrap();
    assert_eq!(support_prepare_json["ok"], Value::Bool(true));
    assert_eq!(support_prepare_json["result"]["digest_hex"], "abcd1234");

    let support_write = handler.handle(&request(
        "POST",
        "/api/support_bundle_write",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"reviewer":"alice","expected_digest_hex":"abcd1234","idempotency_key":"bundle-1"}"#,
    ));
    let support_write_json: Value = serde_json::from_slice(&support_write.body).unwrap();
    assert_eq!(support_write_json["ok"], Value::Bool(true));
    assert_eq!(support_write_json["result"]["reviewer"], "alice");

    let probes = handler.handle(&request(
        "POST",
        "/api/diagnostic_probes",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    let probes_json: Value = serde_json::from_slice(&probes.body).unwrap();
    assert_eq!(probes_json["ok"], Value::Bool(true));
    assert!(probes_json["result"].is_array());

    let stop = handler.handle(&request(
        "POST",
        "/api/emergency_stop",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"reason":"test","idempotency_key":"e-1"}"#,
    ));
    let stop_json: Value = serde_json::from_slice(&stop.body).unwrap();
    assert_eq!(stop_json["result"]["completed"], Value::Bool(true));

    let bad_params = handler.handle(&request(
        "POST",
        "/api/plan_config",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        r#"{"expected_generation":"not-a-number","desired_toml":"x"}"#,
    ));
    let bad_json: Value = serde_json::from_slice(&bad_params.body).unwrap();
    assert_eq!(bad_json["ok"], Value::Bool(false));
    assert!(
        bad_json["error"]
            .as_str()
            .unwrap()
            .contains("expected_generation")
    );

    let unknown = handler.handle(&request(
        "POST",
        "/api/unknown_rpc",
        &[
            ("Host", "127.0.0.1:9443"),
            ("Origin", origin),
            ("Authorization", auth),
        ],
        "{}",
    ));
    let unknown_json: Value = serde_json::from_slice(&unknown.body).unwrap();
    assert_eq!(unknown_json["ok"], Value::Bool(false));
}

#[test]
fn shared_dispatcher_handles_every_manifest_method_and_rejects_non_objects() {
    let backend = MockBackend::default();
    assert_eq!(
        dispatch_backend_call(&backend, "status", &json!({})).unwrap()["role"],
        "headless-relay"
    );
    assert!(dispatch_backend_call(&backend, "explain_config", &json!({})).is_ok());
    assert_eq!(
        dispatch_backend_call(&backend, "get_workspace", &json!({})).unwrap()["contacts"][0]["peer"],
        "peer-1"
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "mutate_contact",
            &json!({
                "action": "verify",
                "peer": "peer-1",
                "petname": "Alice",
                "claimed_name": "alice",
                "idempotency_key": "w-1"
            })
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "save_profile",
            &json!({
                "name": "home",
                "description": "Home",
                "toml": "[network]\nmax_peers = 2\n",
                "idempotency_key": "w-2"
            })
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "delete_profile",
            &json!({"name": "home", "idempotency_key": "w-3"})
        )
        .is_ok()
    );
    assert_eq!(
        dispatch_backend_call(
            &backend,
            "set_connectivity_paused",
            &json!({"paused": true, "reason": "maintenance", "idempotency_key": "w-4"})
        )
        .unwrap()["paused"],
        true
    );
    assert_eq!(
        dispatch_backend_call(
            &backend,
            "mutate_workspace_extras",
            &json!({
                "action": "share_create",
                "kind": "file",
                "target": "/tmp/report.pdf",
                "label": "Report",
                "idempotency_key": "w-5"
            })
        )
        .unwrap()["changed"],
        true
    );
    assert!(dispatch_backend_call(&backend, "get_dns_policy", &json!({})).is_ok());
    assert_eq!(
        dispatch_backend_call(
            &backend,
            "read_share_link",
            &json!({"id": "share-1", "max_bytes": 64})
        )
        .unwrap()["size_bytes"],
        5
    );
    assert_eq!(
        dispatch_backend_call(
            &backend,
            "install_plugin",
            &json!({
                "manifest_path": "/tmp/plugin/manifest.json",
                "wasm_path": "/tmp/plugin/plugin.wasm",
                "token_chain_hex": ["00"],
                "idempotency_key": "w-7"
            })
        )
        .unwrap()["plugin_id"],
        "file-bot"
    );
    assert_eq!(
        dispatch_backend_call(
            &backend,
            "update_dns_blocklist",
            &json!({
                "blocklist_text": "ads.example\n",
                "allowlist_text": "",
                "idempotency_key": "w-6"
            })
        )
        .unwrap()["updated"],
        true
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "plan_config",
            &json!({"expected_generation": 4, "desired_toml": "x"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "apply_config",
            &json!({"expected_generation": 4, "desired_toml": "x", "idempotency_key": "k"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "plan_update",
            &json!({"signed_manifest_json": "{}"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "apply_update",
            &json!({
                "signed_manifest_json": "{}",
                "artifact_path": "/tmp/artifact.bin",
                "idempotency_key": "u-1"
            })
        )
        .is_ok()
    );
    assert!(dispatch_backend_call(&backend, "list_workloads", &json!({})).is_ok());
    assert!(
        dispatch_backend_call(
            &backend,
            "workload_action",
            &json!({"workload_id": "w", "action": "start", "idempotency_key": "k"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(&backend, "get_operation", &json!({"operation_id": "op"})).is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "emergency_stop",
            &json!({"reason": "r", "idempotency_key": "k"})
        )
        .is_ok()
    );
    assert!(dispatch_backend_call(&backend, "log_tail", &json!({"max_lines": 10})).is_ok());
    assert!(dispatch_backend_call(&backend, "subscribe", &json!({"after_sequence": 0})).is_ok());
    assert!(dispatch_backend_call(&backend, "doctor", &json!({"repair": false})).is_ok());
    assert!(dispatch_backend_call(&backend, "diagnostics", &json!({})).is_ok());
    assert!(
        dispatch_backend_call(
            &backend,
            "telemetry_consent_grant",
            &json!({
                "private_export": true,
                "public_publish": false,
                "public_fields": [],
                "expires_at_ms": 9000,
                "owner_step_up": true,
                "authorization_expires_at_ms": 5000
            })
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "telemetry_consent_grant",
            &json!({"private_export": true})
        )
        .is_err()
    );
    assert!(dispatch_backend_call(&backend, "telemetry_consent_revoke", &json!({})).is_ok());
    assert!(dispatch_backend_call(&backend, "support_bundle_prepare", &json!({})).is_ok());
    assert!(
        dispatch_backend_call(
            &backend,
            "support_bundle_write",
            &json!({"reviewer": "alice", "expected_digest_hex": "abcd1234", "idempotency_key": "b-1"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "support_invite_create",
            &json!({"recipient_hex": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "verification_code": 123_456, "ttl_seconds": 3600})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "support_reader_authorize",
            &json!({"reader_hex": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "scopes": ["list", "read"], "ttl_seconds": 3600})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "support_reader_revoke",
            &json!({"reader_hex": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"})
        )
        .is_ok()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "support_reader_authorize",
            &json!({"reader_hex": "bb", "scopes": "read", "ttl_seconds": 1})
        )
        .is_err()
    );
    assert!(dispatch_backend_call(&backend, "diagnostic_probes", &json!({})).is_ok());
    assert!(dispatch_backend_call(&backend, "status", &json!([])).is_err());
    assert!(dispatch_backend_call(&backend, "missing", &json!({})).is_err());
    assert_eq!(backend.emergency_calls.load(Ordering::Relaxed), 1);
    assert_eq!(backend.plan_calls.lock().unwrap().len(), 1);
    assert_eq!(backend.apply_calls.lock().unwrap().len(), 1);
    assert_eq!(backend.plan_update_calls.lock().unwrap().len(), 1);
    assert_eq!(backend.apply_update_calls.lock().unwrap().len(), 1);
    assert_eq!(backend.support_bundle_writes.lock().unwrap().len(), 1);
    assert_eq!(backend.telemetry_grants.lock().unwrap().len(), 1);
    assert_eq!(backend.telemetry_revokes.load(Ordering::Relaxed), 1);
    assert!(
        dispatch_backend_call(&backend, "plan_update", &json!({"signed_manifest_json": 7}))
            .is_err()
    );
    assert!(
        dispatch_backend_call(
            &backend,
            "apply_update",
            &json!({"signed_manifest_json": "{}", "artifact_path": "/tmp/a", "idempotency_key": 2})
        )
        .is_err()
    );
}

#[test]
fn http_parser_and_serializer_roundtrip_and_reject_malformed_requests() {
    struct Idle;
    impl std::io::Read for Idle {
        fn read(&mut self, _buffer: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::WouldBlock))
        }
    }

    let parsed = parse_http_request(
        b"POST /api/plan_config HTTP/1.1\r\nHost: 127.0.0.1:9443\r\nOrigin: http://127.0.0.1:9443\r\nContent-Length: 2\r\n\r\n{}",
    )
    .unwrap();
    assert_eq!(parsed.method, "POST");
    assert_eq!(parsed.path, "/api/plan_config");
    assert_eq!(parsed.header("host"), Some("127.0.0.1:9443"));
    assert_eq!(parsed.body, b"{}");

    assert!(parse_http_request(b"GET / HTTP/1.1\r\nHost: a\r\n").is_err());
    assert!(parse_http_request(b"GET / HTTP/9.9\r\nHost: a\r\n\r\n").is_err());
    assert!(parse_http_request(b"GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n").is_err());
    assert!(
        parse_http_request(b"GET / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nab").is_err()
    );
    let huge = vec![b'a'; MAX_HTTP_REQUEST_BYTES + 1];
    assert!(parse_http_request(&huge).is_err());

    let mut cursor = Cursor::new(b"GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:9443\r\n\r\n".to_vec());
    let parsed_raw = read_http_request(&mut cursor).unwrap();
    assert_eq!(parsed_raw.method, "GET");
    assert_eq!(parsed_raw.path, "/app.js");

    let mut invalid_utf8 = Cursor::new(b"GET / HTTP/1.1\r\nHost: \xff\r\n\r\n".to_vec());
    let utf8_error = read_http_request(&mut invalid_utf8).unwrap_err();
    assert!(
        matches!(utf8_error, net_ui::HttpError::Malformed(_)),
        "{utf8_error}"
    );

    let idle = read_http_request(&mut Idle).unwrap_err();
    assert!(matches!(idle, net_ui::HttpError::Closed), "{idle}");

    let mut out = Vec::new();
    let response = HttpResponse::json(200, &json!({"ok": true}));
    write_http_response(&mut out, &response).unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(text.contains("Content-Length:"));
    assert!(text.contains("Connection: close"));
    assert!(text.ends_with("\r\n\r\n{\"ok\":true}"));
}

#[test]
fn serve_connection_writes_http_response_on_loopback() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};

    let handler = Arc::new(handler());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let worker_handler = Arc::clone(&handler);
    let _worker = std::thread::spawn(move || {
        let (stream, _peer) = listener.accept().unwrap();
        serve_connection(worker_handler.as_ref(), stream).unwrap();
    });
    let mut stream = TcpStream::connect(addr).unwrap();
    stream
        .write_all(b"GET /app.js HTTP/1.1\r\nHost: 127.0.0.1:9443\r\n\r\n")
        .unwrap();
    let mut response = Vec::new();
    stream.read_to_end(&mut response).unwrap();
    let text = String::from_utf8_lossy(&response);
    assert!(text.starts_with("HTTP/1.1 200 OK"));
    assert!(text.contains("Content-Security-Policy:"));
    assert!(text.len() > 10_000);
}

#[test]
fn workflow_call_bridge_transcodes_args_and_payload() {
    let backend = MockBackend::default();
    let call = |params: Value| dispatch_backend_call(&backend, "workflow_call", &params);
    assert_eq!(
        call(json!({
            "operation": "files.put",
            "args": {"id": 7},
            "payload_hex": "00aBff",
            "idempotency_key": "k1"
        }))
        .unwrap(),
        json!({
            "result": {"operation": "files.put", "args": {"id": 7}, "key": "k1"},
            "payload_hex": "00abff"
        })
    );
    assert_eq!(
        call(json!({"operation": "system.status"})).unwrap(),
        json!({
            "result": {"operation": "system.status", "args": {}, "key": ""},
            "payload_hex": ""
        })
    );
    assert_eq!(
        call(json!({"operation": "empty.get"})).unwrap(),
        json!({"result": null, "payload_hex": ""})
    );
    assert!(call(json!({})).is_err());
    assert!(call(json!({"operation": "a.get", "args": [1]})).is_err());
    let error = call(json!({"operation": "a.get", "payload_hex": "zz"})).unwrap_err();
    assert!(error.contains("payload_hex"), "{error}");
}

#[test]
fn mock_backend_honors_subscribe_cursor_revoke_and_diagnostics_logs_shape() {
    let backend = MockBackend::default();
    let first =
        dispatch_backend_call(&backend, "subscribe", &json!({"after_sequence": 0})).unwrap();
    assert_eq!(first.as_array().unwrap().len(), 2);
    let later =
        dispatch_backend_call(&backend, "subscribe", &json!({"after_sequence": 1})).unwrap();
    assert_eq!(later.as_array().unwrap().len(), 1);
    assert_eq!(later[0]["sequence"], 2);

    let listed = dispatch_backend_call(&backend, "list_delegations", &json!({})).unwrap();
    assert_eq!(listed["delegations"].as_array().unwrap().len(), 1);
    let revoked = dispatch_backend_call(
        &backend,
        "revoke_delegation",
        &json!({"delegation_id": "delegation-001", "idempotency_key": "r-1"}),
    )
    .unwrap();
    assert_eq!(revoked["revoked"], Value::Bool(true));
    let after = dispatch_backend_call(&backend, "list_delegations", &json!({})).unwrap();
    assert!(after["delegations"].as_array().unwrap().is_empty());
    let revoked_again = dispatch_backend_call(
        &backend,
        "revoke_delegation",
        &json!({"delegation_id": "delegation-001", "idempotency_key": "r-2"}),
    )
    .unwrap();
    assert_eq!(revoked_again["revoked"], Value::Bool(false));

    let diagnostics = dispatch_backend_call(&backend, "diagnostics", &json!({})).unwrap();
    assert!(diagnostics["logs"].is_array());
    assert_eq!(diagnostics["logs"][0]["message"], "diagnostics ready");
}
