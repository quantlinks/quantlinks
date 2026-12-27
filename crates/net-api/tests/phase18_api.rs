// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 18 API tests: proto/docs compatibility, JSON transcoding, admin
//! session authority, push Subscribe stream, plan/apply generation/idempotency,
//! operation handles, bounded log tail, and emergency stop.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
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
    reason = "integration tests assert deterministic API/session/plan/idempotency fixtures"
)]

extern crate alloc;

use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use std::sync::Mutex;

use net_api::{
    AirtimeEvent, ApiError, ApiEvent, ApiStateSource, ApplyConfigRequest, ApplyConfigResponse,
    ApplyUpdateRequest, ApplyUpdateResponse, ConfigChange, ConfigPlanResponse, ContactWindowEvent,
    DutyCycleEvent, EmergencyStopEvent, EmergencyStopRequest, EmergencyStopResponse, EventClass,
    EventStream, GetNodeStatusRequest, GetOperationRequest, GrantTelemetryConsentRequest,
    ListWorkloadsRequest, ListWorkloadsResponse, LogLine, LogTailEvent, LogTailRequest,
    LogTailResponse, MediaStateEvent, NODE_API_SERVICE_NAME, NodeApi, NodeApiServer, NodeStatus,
    OperationHandle, PathChurnEvent, PeerPathEvent, PlanConfigRequest, PlanUpdateRequest,
    PluginLifecycleEvent, PolicyProvenanceEvent, QueueDepthEvent, ReadShareLinkResponse,
    RevokeTelemetryConsentRequest, SCOPE_CONFIG, SCOPE_EMERGENCY, SCOPE_READ, SCOPE_TELEMETRY,
    SCOPE_WORKLOAD, SessionAuthority, SubscribeRequest, SuiteStatusEvent, TelemetryConsentInfo,
    TimeToCompleteEvent, TransferProgressEvent, UpdateDiffEntry, UpdateInstalledRelease,
    UpdatePlanResponse, WorkloadActionRequest, WorkloadStatus, WorkloadTransitionEvent,
    check_proto_schema, encode_session_chain, from_json, proto_text, reference_markdown,
    scope_covers, to_json,
};
use net_auth::{
    AuthError, Lease, RevocationBundle, RevocationState, TimeConfidence, mint_session_admin_token,
};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use tokio_stream::StreamExt;

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> net_auth::DidKey {
    net_auth::DidKey::from_verifying_key(key.public_key().clone())
}

fn time() -> TimeConfidence {
    TimeConfidence::new(1_000, 10).unwrap()
}

fn lease() -> Lease {
    Lease::new(Some(100), 10_000).unwrap()
}

fn admin_chain(scope: Option<&str>) -> (Vec<u8>, SignatureKeyPair, SignatureKeyPair) {
    let daemon = key(1);
    let session = key(2);
    let root = mint_session_admin_token(&daemon, did(&session), lease()).unwrap();
    if let Some(narrow_scope) = scope {
        let sub = key(3);
        let child = root
            .attenuate(
                &session,
                did(&sub),
                vec![net_auth::Capability::AdminSession {
                    scope: String::from(narrow_scope),
                }],
                lease(),
            )
            .unwrap();
        let encoded = encode_session_chain(&[root, child]).unwrap();
        (encoded, daemon, session)
    } else {
        let encoded = encode_session_chain(&[root]).unwrap();
        (encoded, daemon, session)
    }
}

fn authority() -> SessionAuthority {
    SessionAuthority::new(time(), RevocationState::new())
}

fn sample_event(class: EventClass, sequence: u64) -> ApiEvent {
    let mut event = ApiEvent {
        sequence,
        timestamp_ms: sequence.saturating_mul(10),
        class: class.code(),
        ..ApiEvent::default()
    };
    match class {
        EventClass::PeerPath => {
            event.peer_path = Some(PeerPathEvent {
                peer_id: String::from("peer-1"),
                path_id: String::from("path-2"),
                kind: String::from("migrated"),
                rtt_ms: 42,
            });
        }
        EventClass::WorkloadTransition => {
            event.workload = Some(WorkloadTransitionEvent {
                workload_id: String::from("transfer-1"),
                kind: String::from("transfer"),
                from_state: String::from("running"),
                to_state: String::from("draining"),
                cause: String::new(),
            });
        }
        EventClass::TransferProgress => {
            event.transfer = Some(TransferProgressEvent {
                transfer_id: String::from("t-1"),
                bytes_done: 50,
                total_bytes: 100,
                state: String::from("running"),
                time_to_complete_ms: 500,
            });
        }
        EventClass::MediaState => {
            event.media = Some(MediaStateEvent {
                session_id: String::from("media-1"),
                kind: String::from("ptt"),
                state: String::from("transmitting"),
                bitrate_bps: 16_000,
                fps: 0,
            });
        }
        EventClass::PluginLifecycle => {
            event.plugin = Some(PluginLifecycleEvent {
                plugin_id: String::from("plugin-1"),
                status: String::from("running"),
                fuel_used: 100,
                memory_bytes: 1_024,
                disk_bytes: 2_048,
                cause: String::new(),
            });
        }
        EventClass::LogTail => {
            event.log_tail = Some(LogTailEvent {
                lines: vec![LogLine {
                    sequence: 1,
                    timestamp_ms: 5,
                    level: String::from("info"),
                    message: String::from("hello"),
                }],
                dropped_lines: 0,
            });
        }
        EventClass::AirtimeUtilization => {
            event.airtime = Some(AirtimeEvent {
                interface: String::from("lora0"),
                utilization_permille: 120,
                duty_cycle_permille: 100,
                compliant: true,
            });
        }
        EventClass::DutyCycleCompliance => {
            event.duty_cycle = Some(DutyCycleEvent {
                interface: String::from("lora0"),
                used_permille: 100,
                limit_permille: 1_000,
                compliant: true,
            });
        }
        EventClass::QueueDepth => {
            event.queue_depth = Some(QueueDepthEvent {
                queue: String::from("parcel"),
                depth: 3,
                capacity: 64,
            });
        }
        EventClass::PathChurn => {
            event.path_churn = Some(PathChurnEvent {
                window_ms: 60_000,
                added: 2,
                removed: 1,
                migrations: 1,
            });
        }
        EventClass::TimeToComplete => {
            event.time_to_complete = Some(TimeToCompleteEvent {
                transfer_id: String::from("t-1"),
                remaining_bytes: 50,
                eta_ms: 250,
            });
        }
        EventClass::SuiteStatus => {
            event.suite = Some(SuiteStatusEvent {
                suite_id: 1,
                state: String::from("active"),
                overlap_until_month: 12,
            });
        }
        EventClass::ContactWindow => {
            event.contact_window = Some(ContactWindowEvent {
                peer_id: String::from("peer-1"),
                start_ms: 100,
                end_ms: 200,
                active: true,
            });
        }
        EventClass::PolicyProvenance => {
            event.policy = Some(PolicyProvenanceEvent {
                key: String::from("network.max_peers"),
                value: String::from("16"),
                layers: vec![
                    String::from("compiled_defaults"),
                    String::from("system_policy"),
                ],
            });
        }
        EventClass::EmergencyStop => {
            event.emergency_stop = Some(EmergencyStopEvent {
                reason: String::from("test"),
                completed: true,
                steps: vec![String::from("abort_transfers")],
            });
        }
        _ => {}
    }
    event
}

#[derive(Default)]
struct MockInner {
    generation: u64,
    apply_calls: u32,
    update_apply_calls: u32,
    workload_action_calls: u32,
    emergency_calls: u32,
    operations: BTreeMap<String, OperationHandle>,
    events: Vec<ApiEvent>,
    logs: Vec<LogLine>,
    telemetry_consent: Option<TelemetryConsentInfo>,
}

struct MockState {
    inner: Mutex<MockInner>,
}

impl MockState {
    fn new(generation: u64) -> Self {
        let mut events = Vec::new();
        for (index, class) in EventClass::all().into_iter().enumerate() {
            let sequence = u64::try_from(index).unwrap().saturating_add(1);
            events.push(sample_event(class, sequence));
        }
        let logs = (1..=5_u64)
            .map(|sequence| LogLine {
                sequence,
                timestamp_ms: sequence.saturating_mul(10),
                level: String::from("info"),
                message: format!("line-{sequence}"),
            })
            .collect();
        Self {
            inner: Mutex::new(MockInner {
                generation,
                events,
                logs,
                ..MockInner::default()
            }),
        }
    }
}

#[allow(
    clippy::significant_drop_tightening,
    clippy::needless_collect,
    reason = "in-memory mock state uses a single mutex and builds owned test vectors"
)]
impl ApiStateSource for MockState {
    fn node_status(&self) -> Result<NodeStatus, ApiError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        Ok(NodeStatus {
            role: String::from("desktop"),
            envelope: String::from("e2"),
            preset: String::from("fast-transfer"),
            generation: inner.generation,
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
                key: String::from("network.max_peers"),
                value: String::from("16"),
                layers: vec![String::from("compiled_defaults")],
            }],
        })
    }

    fn subscribe(&self, after_sequence: u64) -> Result<EventStream, ApiError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        let events: Vec<ApiEvent> = inner
            .events
            .iter()
            .filter(|event| event.sequence > after_sequence)
            .cloned()
            .collect();
        Ok(EventStream::new(tokio_stream::iter(
            events.into_iter().map(Ok),
        )))
    }

    fn plan_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ConfigPlanResponse, ApiError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        if expected_generation != inner.generation {
            return Err(ApiError::GenerationMismatch {
                expected: expected_generation,
                actual: inner.generation,
            });
        }
        if desired_toml == "invalid" {
            return Err(ApiError::InvalidRequest(String::from(
                "invalid desired toml",
            )));
        }
        Ok(ConfigPlanResponse {
            expected_generation,
            next_generation: expected_generation.saturating_add(1),
            changes: vec![ConfigChange {
                key: String::from("routing.default_profile"),
                class: String::from("routing"),
                kind: String::from("changed"),
                old_value: String::from("direct-multipath"),
                new_value: String::from("compact-spanning-mesh"),
            }],
            torn_down_sessions: vec![String::from("active-routing-sessions")],
            torn_down_tunnels: vec![String::from("active-vpn-tunnels")],
            predicted_airtime_ms_per_day: 500,
            envelopes_affected: vec![String::from("e0"), String::from("e2")],
            suite_policy_implications: vec![String::from("renegotiate")],
            contact_plan_implications: vec![String::from("contact-plan")],
        })
    }

    fn apply_config(
        &self,
        expected_generation: u64,
        desired_toml: &str,
    ) -> Result<ApplyConfigResponse, ApiError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        if expected_generation != inner.generation {
            return Err(ApiError::GenerationMismatch {
                expected: expected_generation,
                actual: inner.generation,
            });
        }
        if desired_toml == "invalid" {
            return Err(ApiError::InvalidRequest(String::from(
                "invalid desired toml",
            )));
        }
        inner.generation = inner.generation.saturating_add(1);
        inner.apply_calls = inner.apply_calls.saturating_add(1);
        let operation = OperationHandle {
            operation_id: format!("apply-{}", inner.apply_calls),
            kind: String::from("apply_config"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        };
        Ok(ApplyConfigResponse {
            operation: Some(operation),
            generation: inner.generation,
            changed_keys: vec![String::from("routing.default_profile")],
        })
    }

    fn list_workloads(&self) -> Result<ListWorkloadsResponse, ApiError> {
        Ok(ListWorkloadsResponse {
            workloads: vec![WorkloadStatus {
                id: String::from("transfer-1"),
                kind: String::from("transfer"),
                state: String::from("running"),
                cause: String::new(),
                restart_count: 0,
            }],
        })
    }

    fn workload_action(
        &self,
        workload_id: &str,
        action: &str,
    ) -> Result<OperationHandle, ApiError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        inner.workload_action_calls = inner.workload_action_calls.saturating_add(1);
        let operation = OperationHandle {
            operation_id: format!("workload-{}", inner.workload_action_calls),
            kind: format!("{action}:{workload_id}"),
            state: String::from("completed"),
            progress_permille: 1_000,
            terminal_cause: String::new(),
        };
        let _previous = inner
            .operations
            .insert(operation.operation_id.clone(), operation.clone());
        drop(inner);
        Ok(operation)
    }

    fn get_operation(&self, operation_id: &str) -> Result<Option<OperationHandle>, ApiError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        Ok(inner.operations.get(operation_id).cloned())
    }

    fn emergency_stop(&self, reason: &str) -> Result<EmergencyStopResponse, ApiError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        inner.emergency_calls = inner.emergency_calls.saturating_add(1);
        Ok(EmergencyStopResponse {
            completed: true,
            steps: vec![
                format!("abort_transfers:{reason}"),
                String::from("teardown_tunnels"),
                String::from("clear_transmit_queue"),
            ],
            identity_preserved: true,
            ledger_preserved: true,
        })
    }

    fn log_tail(&self, max_lines: u32) -> Result<LogTailResponse, ApiError> {
        let inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        let max = usize::try_from(max_lines).unwrap_or(usize::MAX);
        let dropped = inner.logs.len().saturating_sub(max);
        let start = inner.logs.len().saturating_sub(max);
        let lines = inner.logs[start..].to_vec();
        drop(inner);
        Ok(LogTailResponse {
            lines,
            dropped_lines: u32::try_from(dropped).unwrap_or(u32::MAX),
        })
    }

    fn plan_update(
        &self,
        signed_manifest_json: &str,
        _manifest_url: &str,
    ) -> Result<UpdatePlanResponse, ApiError> {
        if signed_manifest_json == "reject" {
            return Err(ApiError::State(String::from("update rejected")));
        }
        Ok(UpdatePlanResponse {
            release_id: String::from("v1.0.0"),
            channel: String::from("stable"),
            proposed_counter: 1,
            stored_counter: 0,
            action: String::from("full"),
            current_release: None,
            diff: vec![UpdateDiffEntry {
                field: String::from("release_id"),
                previous: String::from("<none>"),
                next: String::from("v1.0.0"),
            }],
            health_check_required: true,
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
    ) -> Result<TelemetryConsentInfo, ApiError> {
        if !owner_step_up || authorization_expires_at_ms <= 1_000 {
            return Err(ApiError::Unauthorized(String::from(
                "owner step-up authorization is required",
            )));
        }
        if public_publish && public_fields.is_empty() {
            return Err(ApiError::InvalidRequest(String::from(
                "public publication requires public fields",
            )));
        }
        let info = TelemetryConsentInfo {
            active: true,
            private_export,
            public_publish,
            public_fields: public_fields.to_vec(),
            expires_at_ms,
            digest_hex: String::from("digest"),
        };
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        inner.telemetry_consent = Some(info.clone());
        Ok(info)
    }

    fn revoke_telemetry_consent(&self) -> Result<TelemetryConsentInfo, ApiError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        inner.telemetry_consent = None;
        Ok(TelemetryConsentInfo {
            active: false,
            private_export: false,
            public_publish: false,
            public_fields: Vec::new(),
            expires_at_ms: 0,
            digest_hex: String::new(),
        })
    }

    fn apply_update(
        &self,
        _signed_manifest_json: &str,
        _manifest_url: &str,
        artifact: &[u8],
        artifact_path: &str,
        _artifact_url: &str,
    ) -> Result<ApplyUpdateResponse, ApiError> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| ApiError::Internal(String::from("lock")))?;
        inner.update_apply_calls = inner.update_apply_calls.saturating_add(1);
        Ok(ApplyUpdateResponse {
            activated: true,
            slot: String::from("b"),
            release: Some(UpdateInstalledRelease {
                slot: String::from("b"),
                release_id: String::from("v1.0.0"),
                counter: 1,
                full_release_hash_hex: String::from("aa"),
                artifact_sha384_hex: String::from("aa"),
            }),
            previous: None,
            cause: format!("{}:{}", artifact.len(), artifact_path),
            stored_counter: 1,
        })
    }
}

#[test]
fn proto_schema_docs_and_json_transcoding() {
    check_proto_schema(proto_text()).unwrap();
    let missing_rpc = format!(
        "{}\n  rpc UndocumentedAction(GetNodeStatusRequest) returns (NodeStatus);",
        proto_text()
    );
    assert!(check_proto_schema(&missing_rpc).is_err());
    let missing_message = format!("{}\nmessage UndocumentedMessage {{}}", proto_text());
    assert!(check_proto_schema(&missing_message).is_err());
    let apply = net_api::action_for_rpc("ApplyConfig").unwrap();
    assert!(apply.mutating && apply.requires_confirmation && apply.idempotency_key);
    assert!(net_api::check_action_schema().is_ok());
    assert!(check_proto_schema("").is_err());
    assert_eq!(
        reference_markdown(),
        include_str!("../../../docs/api-reference.md")
    );
    assert_eq!(NODE_API_SERVICE_NAME, "quantlinks.api.v1.NodeApi");
    let all = EventClass::all();
    assert_eq!(all.len(), 15);
    let mut codes = Vec::new();
    for class in all {
        assert_ne!(class.name(), "unspecified");
        codes.push(class.code());
        assert!(proto_text().contains(net_api::docs::proto_event_class_name(class)));
    }
    codes.sort_unstable();
    codes.dedup();
    assert_eq!(codes, (1..=15).collect::<Vec<_>>());

    let status = NodeStatus {
        role: String::from("desktop"),
        envelope: String::from("e2"),
        preset: String::from("fast-transfer"),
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
            key: String::from("crypto.suite_floor"),
            value: String::from("2"),
            layers: vec![String::from("system_policy")],
        }],
    };
    let status_json = to_json(&status).unwrap();
    assert!(status_json.contains("\"generation\":4"));
    assert!(status_json.contains("policy_provenance"));
    let status_back: NodeStatus = from_json(&status_json).unwrap();
    assert_eq!(status_back, status);

    let event = sample_event(EventClass::PeerPath, 9);
    let event_json = to_json(&event).unwrap();
    assert!(event_json.contains("\"sequence\":9"));
    assert!(event_json.contains("peer_path"));
    assert_eq!(from_json::<ApiEvent>(&event_json).unwrap(), event);
    for class in EventClass::all() {
        let event = sample_event(class, 1);
        let json = to_json(&event).unwrap();
        assert_eq!(from_json::<ApiEvent>(&json).unwrap(), event);
    }

    let plan = ConfigPlanResponse {
        expected_generation: 1,
        next_generation: 2,
        changes: vec![ConfigChange {
            key: String::from("vpn.enabled"),
            class: String::from("vpn"),
            kind: String::from("changed"),
            old_value: String::from("false"),
            new_value: String::from("true"),
        }],
        torn_down_sessions: vec![String::from("active-routing-sessions")],
        torn_down_tunnels: vec![String::from("active-vpn-tunnels")],
        predicted_airtime_ms_per_day: 500,
        envelopes_affected: vec![String::from("e0")],
        suite_policy_implications: Vec::new(),
        contact_plan_implications: Vec::new(),
    };
    let plan_json = to_json(&plan).unwrap();
    assert!(plan_json.contains("torn_down_tunnels"));
    assert_eq!(from_json::<ConfigPlanResponse>(&plan_json).unwrap(), plan);
    assert!(matches!(
        from_json::<NodeStatus>("{"),
        Err(ApiError::Serialization(_))
    ));
}

#[test]
fn session_authority_admin_tokens_scope_attenuation_and_tamper() {
    let authority = authority();
    assert!(scope_covers("session:*", SCOPE_READ));
    assert!(scope_covers("session:*", SCOPE_CONFIG));
    assert!(scope_covers(SCOPE_READ, SCOPE_READ));
    assert!(!scope_covers(SCOPE_READ, SCOPE_CONFIG));
    assert!(scope_covers("*", SCOPE_EMERGENCY));

    let (full_chain, _, _) = admin_chain(None);
    for scope in [SCOPE_READ, SCOPE_CONFIG, SCOPE_WORKLOAD, SCOPE_EMERGENCY] {
        authority.authorize(&full_chain, scope).unwrap();
    }
    let (read_chain, _, _) = admin_chain(Some(SCOPE_READ));
    authority.authorize(&read_chain, SCOPE_READ).unwrap();
    assert!(matches!(
        authority.authorize(&read_chain, SCOPE_CONFIG),
        Err(ApiError::Unauthorized(_))
    ));
    assert!(matches!(
        authority.authorize(&[], SCOPE_READ),
        Err(ApiError::Unauthorized(_))
    ));
    let mut tampered = full_chain.clone();
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    assert!(matches!(
        authority.authorize(&tampered, SCOPE_READ),
        Err(ApiError::Unauthorized(_) | ApiError::Auth(_))
    ));
    let expired = SessionAuthority::new(
        TimeConfidence::new(20_000, 10).unwrap(),
        RevocationState::new(),
    );
    assert!(matches!(
        expired.authorize(&full_chain, SCOPE_READ),
        Err(ApiError::Auth(AuthError::TokenExpired))
    ));

    let daemon = key(1);
    let session = key(2);
    let root = mint_session_admin_token(&daemon, did(&session), lease()).unwrap();
    let root_id = root.id().unwrap();
    let bundle = RevocationBundle::issue(&daemon, 1, 900, vec![root_id]).unwrap();
    let mut revocations = RevocationState::new();
    revocations
        .apply_bundle(&bundle, &did(&daemon), &time())
        .unwrap();
    let revoked_authority = SessionAuthority::new(time(), revocations);
    let revoked_chain = encode_session_chain(&[root]).unwrap();
    assert!(matches!(
        revoked_authority.authorize(&revoked_chain, SCOPE_READ),
        Err(ApiError::Auth(AuthError::Revoked))
    ));
}

#[test]
fn telemetry_consent_rpc_requires_owner_scope_and_step_up() {
    let service = NodeApi::new(MockState::new(0), authority());
    let (full_chain, _, _) = admin_chain(None);
    let (read_chain, _, _) = admin_chain(Some(SCOPE_READ));
    assert!(authority().authorize(&full_chain, SCOPE_TELEMETRY).is_ok());
    assert!(matches!(
        authority().authorize(&read_chain, SCOPE_TELEMETRY),
        Err(ApiError::Unauthorized(_))
    ));
    let request = GrantTelemetryConsentRequest {
        session_chain: read_chain,
        private_export: true,
        public_publish: false,
        public_fields: Vec::new(),
        expires_at_ms: 9_000,
        owner_step_up: true,
        authorization_expires_at_ms: 2_000,
    };
    assert!(matches!(
        service.grant_telemetry_consent(request),
        Err(ApiError::Unauthorized(_))
    ));
    let no_step_up = GrantTelemetryConsentRequest {
        session_chain: full_chain.clone(),
        private_export: true,
        public_publish: false,
        public_fields: Vec::new(),
        expires_at_ms: 9_000,
        owner_step_up: false,
        authorization_expires_at_ms: 2_000,
    };
    assert!(matches!(
        service.grant_telemetry_consent(no_step_up),
        Err(ApiError::Unauthorized(_))
    ));
    let grant = service
        .grant_telemetry_consent(GrantTelemetryConsentRequest {
            session_chain: full_chain.clone(),
            private_export: false,
            public_publish: true,
            public_fields: vec![String::from("protocol_version")],
            expires_at_ms: 9_000,
            owner_step_up: true,
            authorization_expires_at_ms: 2_000,
        })
        .unwrap();
    assert!(grant.active);
    assert!(grant.public_publish);
    assert_eq!(grant.public_fields, vec![String::from("protocol_version")]);
    let revoked = service
        .revoke_telemetry_consent(RevokeTelemetryConsentRequest {
            session_chain: full_chain,
        })
        .unwrap();
    assert!(!revoked.active);
}

#[test]
fn mock_update_plan_apply_validation_and_idempotency() {
    let state = MockState::new(1);
    let service = NodeApi::new(state, authority());
    let (chain, _, _) = admin_chain(None);
    let (read_chain, _, _) = admin_chain(Some(SCOPE_READ));

    assert!(matches!(
        service.plan_update(PlanUpdateRequest {
            session_chain: read_chain.clone(),
            signed_manifest_json: String::from("{}"),
            manifest_url: String::new(),
        }),
        Err(ApiError::Unauthorized(_))
    ));
    assert!(matches!(
        service.plan_update(PlanUpdateRequest {
            session_chain: chain.clone(),
            signed_manifest_json: String::new(),
            manifest_url: String::new(),
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    let plan = service
        .plan_update(PlanUpdateRequest {
            session_chain: chain.clone(),
            signed_manifest_json: String::from("{}"),
            manifest_url: String::new(),
        })
        .unwrap();
    assert_eq!(plan.release_id, "v1.0.0");
    assert_eq!(plan.proposed_counter, 1);
    assert!(plan.health_check_required);
    assert_eq!(plan.diff.len(), 1);
    assert!(matches!(
        service.plan_update(PlanUpdateRequest {
            session_chain: chain.clone(),
            signed_manifest_json: String::from("reject"),
            manifest_url: String::new(),
        }),
        Err(ApiError::State(_))
    ));

    let apply_request = ApplyUpdateRequest {
        session_chain: chain.clone(),
        signed_manifest_json: String::from("{}"),
        artifact: vec![1_u8, 2, 3],
        artifact_path: String::new(),
        idempotency_key: String::from("update-1"),
        manifest_url: String::new(),
        artifact_url: String::new(),
    };
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            session_chain: read_chain,
            ..apply_request.clone()
        }),
        Err(ApiError::Unauthorized(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            artifact_path: String::from("also-set"),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            artifact: Vec::new(),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            idempotency_key: String::new(),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            artifact: vec![0_u8; 10],
            artifact_path: String::from("a\0b"),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            artifact: Vec::new(),
            artifact_path: String::new(),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.apply_update(ApplyUpdateRequest {
            artifact: vec![1_u8],
            artifact_url: String::from("http://127.0.0.1:1/artifact.bin"),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    assert!(matches!(
        service.plan_update(PlanUpdateRequest {
            session_chain: chain.clone(),
            signed_manifest_json: String::from("{}"),
            manifest_url: String::from("http://127.0.0.1:1/manifest.json"),
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    let applied = service.apply_update(apply_request.clone()).unwrap();
    assert!(applied.activated);
    assert_eq!(applied.slot, "b");
    assert_eq!(applied.stored_counter, 1);
    assert_eq!(applied.cause, "3:");
    let replay = service.apply_update(apply_request.clone()).unwrap();
    assert_eq!(replay, applied);
    assert_eq!(service.state().inner.lock().unwrap().update_apply_calls, 1);
    assert_eq!(
        service
            .apply_update(ApplyUpdateRequest {
                signed_manifest_json: String::from("{\"changed\":true}"),
                ..apply_request.clone()
            })
            .unwrap_err(),
        ApiError::IdempotencyConflict(String::from("update-1"))
    );
    let second = service
        .apply_update(ApplyUpdateRequest {
            idempotency_key: String::from("update-2"),
            artifact: Vec::new(),
            artifact_path: String::from("artifact.bin"),
            ..apply_request
        })
        .unwrap();
    assert_eq!(second.cause, "0:artifact.bin");
    assert_eq!(service.state().inner.lock().unwrap().update_apply_calls, 2);
}

#[tokio::test]
async fn mock_service_subscribe_plan_apply_idempotency_operations_and_emergency() {
    let state = MockState::new(1);
    let service = NodeApi::new(state, authority());
    let (chain, _, _) = admin_chain(None);
    let (read_chain, _, _) = admin_chain(Some(SCOPE_READ));

    assert_eq!(
        service
            .get_node_status(GetNodeStatusRequest {
                session_chain: Vec::new(),
            })
            .unwrap_err(),
        ApiError::Unauthorized(String::from("missing admin session chain"))
    );
    let status = service
        .get_node_status(GetNodeStatusRequest {
            session_chain: chain.clone(),
        })
        .unwrap();
    assert_eq!(status.generation, 1);
    assert_eq!(status.role, "desktop");
    assert_eq!(status.policy_provenance.len(), 1);

    // Subscribe is a single push stream covering every event class.
    let mut stream = service
        .subscribe(SubscribeRequest {
            session_chain: read_chain.clone(),
            after_sequence: 0,
        })
        .unwrap();
    let mut received = Vec::new();
    while let Some(item) = stream.next().await {
        received.push(item.unwrap());
    }
    assert_eq!(received.len(), EventClass::all().len());
    for class in EventClass::all() {
        assert!(
            received.iter().any(|event| event.class == class.code()),
            "stream missing event class {}",
            class.name()
        );
    }
    let mut after = service
        .subscribe(SubscribeRequest {
            session_chain: chain.clone(),
            after_sequence: 14,
        })
        .unwrap();
    let tail = after.next().await.unwrap().unwrap();
    assert_eq!(tail.sequence, 15);
    assert!(after.next().await.is_none());

    // Plan/apply generation checks and idempotency keys.
    let plan = service
        .plan_config(PlanConfigRequest {
            session_chain: chain.clone(),
            expected_generation: 1,
            desired_toml: String::from("[network]\nmax_peers = 32\n"),
        })
        .unwrap();
    assert_eq!(plan.expected_generation, 1);
    assert_eq!(plan.next_generation, 2);
    assert_eq!(plan.changes.len(), 1);
    assert_eq!(
        plan.torn_down_tunnels,
        vec![String::from("active-vpn-tunnels")]
    );
    assert_eq!(
        service
            .plan_config(PlanConfigRequest {
                session_chain: chain.clone(),
                expected_generation: 0,
                desired_toml: String::from("ok"),
            })
            .unwrap_err(),
        ApiError::GenerationMismatch {
            expected: 0,
            actual: 1
        }
    );
    assert!(matches!(
        service.plan_config(PlanConfigRequest {
            session_chain: read_chain.clone(),
            expected_generation: 1,
            desired_toml: String::from("ok"),
        }),
        Err(ApiError::Unauthorized(_))
    ));
    assert!(matches!(
        service.plan_config(PlanConfigRequest {
            session_chain: chain.clone(),
            expected_generation: 1,
            desired_toml: String::new(),
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    let apply_request = ApplyConfigRequest {
        session_chain: chain.clone(),
        expected_generation: 1,
        desired_toml: String::from("[network]\nmax_peers = 32\n"),
        idempotency_key: String::from("apply-1"),
    };
    assert_eq!(
        service
            .apply_config(ApplyConfigRequest {
                expected_generation: 0,
                ..apply_request.clone()
            })
            .unwrap_err(),
        ApiError::GenerationMismatch {
            expected: 0,
            actual: 1
        }
    );
    let applied = service.apply_config(apply_request.clone()).unwrap();
    assert_eq!(applied.generation, 2);
    assert_eq!(
        applied.changed_keys,
        vec![String::from("routing.default_profile")]
    );
    assert!(applied.operation.is_some());
    let replay = service.apply_config(apply_request.clone()).unwrap();
    assert_eq!(replay, applied);
    assert_eq!(service.state().inner.lock().unwrap().apply_calls, 1);
    assert_eq!(
        service
            .apply_config(ApplyConfigRequest {
                desired_toml: String::from("different"),
                ..apply_request.clone()
            })
            .unwrap_err(),
        ApiError::IdempotencyConflict(String::from("apply-1"))
    );
    assert!(matches!(
        service.apply_config(ApplyConfigRequest {
            idempotency_key: String::new(),
            ..apply_request.clone()
        }),
        Err(ApiError::InvalidRequest(_))
    ));
    let second = service
        .apply_config(ApplyConfigRequest {
            idempotency_key: String::from("apply-2"),
            expected_generation: 2,
            ..apply_request
        })
        .unwrap();
    assert_eq!(second.generation, 3);
    assert_eq!(service.state().inner.lock().unwrap().apply_calls, 2);

    // Workload actions and operation handles.
    let action_request = WorkloadActionRequest {
        session_chain: chain.clone(),
        workload_id: String::from("transfer-1"),
        action: String::from("start"),
        idempotency_key: String::from("work-1"),
    };
    let operation = service.workload_action(action_request.clone()).unwrap();
    assert_eq!(operation.operation_id, "workload-1");
    assert_eq!(operation.kind, "start:transfer-1");
    let action_replay = service.workload_action(action_request.clone()).unwrap();
    assert_eq!(action_replay, operation);
    assert_eq!(
        service.state().inner.lock().unwrap().workload_action_calls,
        1
    );
    assert_eq!(
        service
            .workload_action(WorkloadActionRequest {
                action: String::from("stop"),
                ..action_request
            })
            .unwrap_err(),
        ApiError::IdempotencyConflict(String::from("work-1"))
    );
    let fetched = service
        .get_operation(GetOperationRequest {
            session_chain: chain.clone(),
            operation_id: operation.operation_id.clone(),
        })
        .unwrap();
    assert_eq!(fetched.operation, Some(operation));
    assert!(matches!(
        service.get_operation(GetOperationRequest {
            session_chain: chain.clone(),
            operation_id: String::from("missing"),
        }),
        Err(ApiError::NotFound(_))
    ));
    let workloads = service
        .list_workloads(ListWorkloadsRequest {
            session_chain: chain.clone(),
        })
        .unwrap();
    assert_eq!(workloads.workloads.len(), 1);
    assert_eq!(workloads.workloads[0].id, "transfer-1");

    // Bounded log tail.
    let tail = service
        .log_tail(LogTailRequest {
            session_chain: chain.clone(),
            max_lines: 2,
        })
        .unwrap();
    assert_eq!(tail.lines.len(), 2);
    assert_eq!(tail.dropped_lines, 3);
    assert_eq!(tail.lines[0].sequence, 4);
    let clamped = service
        .log_tail(LogTailRequest {
            session_chain: chain.clone(),
            max_lines: 50_000,
        })
        .unwrap();
    assert!(clamped.lines.len() <= 1_000);
    assert!(matches!(
        service.log_tail(LogTailRequest {
            session_chain: chain.clone(),
            max_lines: 0,
        }),
        Err(ApiError::InvalidRequest(_))
    ));

    // Emergency stop idempotency.
    let emergency_request = EmergencyStopRequest {
        session_chain: chain.clone(),
        reason: String::from("test"),
        idempotency_key: String::from("em-1"),
    };
    let emergency = service.emergency_stop(emergency_request.clone()).unwrap();
    assert!(emergency.completed);
    assert!(emergency.identity_preserved);
    assert!(emergency.ledger_preserved);
    let emergency_replay = service.emergency_stop(emergency_request.clone()).unwrap();
    assert_eq!(emergency_replay, emergency);
    assert_eq!(service.state().inner.lock().unwrap().emergency_calls, 1);
    assert_eq!(
        service
            .emergency_stop(EmergencyStopRequest {
                reason: String::from("different"),
                ..emergency_request
            })
            .unwrap_err(),
        ApiError::IdempotencyConflict(String::from("em-1"))
    );
    assert!(matches!(
        service.emergency_stop(EmergencyStopRequest {
            session_chain: read_chain,
            reason: String::from("test"),
            idempotency_key: String::from("em-2"),
        }),
        Err(ApiError::Unauthorized(_))
    ));

    let server = NodeApiServer::new(service);
    assert!(format!("{server:?}").contains(NODE_API_SERVICE_NAME));
}

#[test]
fn session_authority_refreshes_time_and_revocations() {
    let (full_chain, _, _) = admin_chain(None);
    let authority = SessionAuthority::new(time(), RevocationState::new());
    assert!(authority.authorize(&full_chain, SCOPE_READ).is_ok());
    let expired = TimeConfidence::new(20_000, 10).unwrap();
    authority
        .refresh_context(expired, RevocationState::new())
        .unwrap();
    assert!(matches!(
        authority.authorize(&full_chain, SCOPE_READ),
        Err(ApiError::Auth(AuthError::TokenExpired))
    ));

    let daemon = key(1);
    let session = key(2);
    let root = mint_session_admin_token(&daemon, did(&session), lease()).unwrap();
    let root_id = root.id().unwrap();
    let bundle = RevocationBundle::issue(&daemon, 1, 900, vec![root_id]).unwrap();
    let mut revocations = RevocationState::new();
    revocations
        .apply_bundle(&bundle, &did(&daemon), &time())
        .unwrap();
    let authority = SessionAuthority::new(time(), RevocationState::new());
    let chain = encode_session_chain(&[root]).unwrap();
    assert!(authority.authorize(&chain, SCOPE_READ).is_ok());
    authority.refresh_context(time(), revocations).unwrap();
    assert!(matches!(
        authority.authorize(&chain, SCOPE_READ),
        Err(ApiError::Auth(AuthError::Revoked))
    ));
}

#[test]
fn read_share_link_content_serializes_compactly() {
    let response = ReadShareLinkResponse {
        id: String::from("share-1"),
        kind: String::from("file"),
        target: String::from("/tmp/report.bin"),
        label: String::from("Report"),
        size_bytes: 300_000,
        digest_hex: "ab".repeat(48),
        content: vec![0x5a; 300_000],
    };
    let encoded = serde_json::to_string(&response).unwrap();
    assert!(encoded.len() < 500_000, "content was not base64 encoded");
    let decoded: ReadShareLinkResponse = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded.content.len(), 300_000);
    assert_eq!(decoded, response);
}
