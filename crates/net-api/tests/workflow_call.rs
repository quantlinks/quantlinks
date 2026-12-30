// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `WorkflowCall` tests: scope selection, idempotency, validation, and
//! wire encoding.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    reason = "integration tests assert deterministic workflow call fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

use net_api::{
    ApiError, ApiStateSource, ApplyConfigResponse, ConfigPlanResponse, EmergencyStopResponse,
    EventStream, ListWorkloadsResponse, LocalCall, LocalRequest, LogTailResponse,
    MAX_WORKFLOW_ARGS_BYTES, MAX_WORKFLOW_OPERATION_BYTES, MAX_WORKFLOW_PAYLOAD_BYTES, NodeApi,
    NodeStatus, OperationHandle, SCOPE_CONFIG, SCOPE_READ, SessionAuthority, WorkflowCallRequest,
    WorkflowCallResponse, action_for_rpc, encode_session_chain, workflow_operation_is_read_only,
};
use net_auth::{
    Capability, DidKey, Lease, RevocationState, TimeConfidence, mint_session_admin_token,
};
use net_crypto::identity_from_seed;
use prost::Message;

#[derive(Default)]
struct MockState {
    calls: AtomicU32,
    unsupported: bool,
}

fn unused<T>() -> Result<T, ApiError> {
    Err(ApiError::State(String::from("unused")))
}

impl ApiStateSource for MockState {
    fn node_status(&self) -> Result<NodeStatus, ApiError> {
        unused()
    }
    fn subscribe(&self, _after_sequence: u64) -> Result<EventStream, ApiError> {
        unused()
    }
    fn plan_config(&self, _generation: u64, _toml: &str) -> Result<ConfigPlanResponse, ApiError> {
        unused()
    }
    fn apply_config(&self, _generation: u64, _toml: &str) -> Result<ApplyConfigResponse, ApiError> {
        unused()
    }
    fn list_workloads(&self) -> Result<ListWorkloadsResponse, ApiError> {
        unused()
    }
    fn workload_action(&self, _id: &str, _action: &str) -> Result<OperationHandle, ApiError> {
        unused()
    }
    fn get_operation(&self, _id: &str) -> Result<Option<OperationHandle>, ApiError> {
        unused()
    }
    fn emergency_stop(&self, _reason: &str) -> Result<EmergencyStopResponse, ApiError> {
        unused()
    }
    fn log_tail(&self, _max_lines: u32) -> Result<LogTailResponse, ApiError> {
        unused()
    }
    fn workflow_call(
        &self,
        operation: &str,
        args_json: &str,
        payload: &[u8],
    ) -> Result<WorkflowCallResponse, ApiError> {
        if self.unsupported {
            return DefaultState.workflow_call(operation, args_json, payload);
        }
        let call = self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(WorkflowCallResponse {
            result_json: format!("{{\"operation\":\"{operation}\",\"call\":{call}}}"),
            payload: payload.iter().copied().take(8).collect(),
        })
    }
}

struct DefaultState;

impl ApiStateSource for DefaultState {
    fn node_status(&self) -> Result<NodeStatus, ApiError> {
        unused()
    }
    fn subscribe(&self, _after_sequence: u64) -> Result<EventStream, ApiError> {
        unused()
    }
    fn plan_config(&self, _generation: u64, _toml: &str) -> Result<ConfigPlanResponse, ApiError> {
        unused()
    }
    fn apply_config(&self, _generation: u64, _toml: &str) -> Result<ApplyConfigResponse, ApiError> {
        unused()
    }
    fn list_workloads(&self) -> Result<ListWorkloadsResponse, ApiError> {
        unused()
    }
    fn workload_action(&self, _id: &str, _action: &str) -> Result<OperationHandle, ApiError> {
        unused()
    }
    fn get_operation(&self, _id: &str) -> Result<Option<OperationHandle>, ApiError> {
        unused()
    }
    fn emergency_stop(&self, _reason: &str) -> Result<EmergencyStopResponse, ApiError> {
        unused()
    }
    fn log_tail(&self, _max_lines: u32) -> Result<LogTailResponse, ApiError> {
        unused()
    }
}

fn chain(scope: Option<&str>) -> Vec<u8> {
    let lease = Lease::new(Some(100), 10_000).unwrap();
    let daemon = identity_from_seed(&[1; 32]).unwrap();
    let session = identity_from_seed(&[2; 32]).unwrap();
    let root = mint_session_admin_token(
        &daemon,
        DidKey::from_verifying_key(session.public_key().clone()),
        lease,
    )
    .unwrap();
    let Some(narrow) = scope else {
        return encode_session_chain(&[root]).unwrap();
    };
    let sub = identity_from_seed(&[3; 32]).unwrap();
    let child = root
        .attenuate(
            &session,
            DidKey::from_verifying_key(sub.public_key().clone()),
            vec![Capability::AdminSession {
                scope: String::from(narrow),
            }],
            lease,
        )
        .unwrap();
    encode_session_chain(&[root, child]).unwrap()
}

fn service(state: MockState) -> NodeApi<MockState> {
    let time = TimeConfidence::new(1_000, 10).unwrap();
    NodeApi::new(state, SessionAuthority::new(time, RevocationState::new()))
}

fn request(session_chain: &[u8], operation: &str, key: &str) -> WorkflowCallRequest {
    WorkflowCallRequest {
        session_chain: session_chain.to_vec(),
        operation: String::from(operation),
        args_json: String::from("{}"),
        payload: vec![1, 2, 3],
        idempotency_key: String::from(key),
    }
}

fn calls(api: &NodeApi<MockState>) -> u32 {
    api.state().calls.load(Ordering::SeqCst)
}

#[test]
fn workflow_read_only_classification_uses_final_segment() {
    for segment in [
        "list", "get", "status", "snapshot", "read", "poll", "preview",
    ] {
        assert!(workflow_operation_is_read_only(segment));
        assert!(workflow_operation_is_read_only(&format!(
            "transfers.inbox.{segment}"
        )));
    }
    for operation in [
        "",
        "transfers.start",
        "list.remove",
        "a.lists",
        "a.get_all",
        "a.",
    ] {
        assert!(!workflow_operation_is_read_only(operation), "{operation}");
    }
    let action = action_for_rpc("WorkflowCall").unwrap();
    assert!(action.mutating && action.idempotency_key);
}

#[test]
fn workflow_read_only_calls_need_read_scope_and_bypass_cache() {
    let api = service(MockState::default());
    let read = chain(Some(SCOPE_READ));
    let first = api
        .workflow_call(request(&read, "transfers.list", ""))
        .unwrap();
    assert_eq!(first.payload, vec![1, 2, 3]);
    let second = api
        .workflow_call(request(&read, "transfers.list", "same"))
        .unwrap();
    let third = api
        .workflow_call(request(&read, "transfers.list", "same"))
        .unwrap();
    assert_ne!(second, third);
    assert_eq!(calls(&api), 3);
    assert!(matches!(
        api.workflow_call(request(&read, "transfers.start", "k1")),
        Err(ApiError::Unauthorized(_))
    ));
    assert!(matches!(
        api.workflow_call(request(&[], "transfers.list", "")),
        Err(ApiError::Unauthorized(_))
    ));
    let config = chain(Some(SCOPE_CONFIG));
    assert!(matches!(
        api.workflow_call(request(&config, "transfers.list", "")),
        Err(ApiError::Unauthorized(_))
    ));
    assert_eq!(calls(&api), 3);
}

#[test]
fn workflow_mutations_require_and_replay_idempotency_keys() {
    let api = service(MockState::default());
    let config = chain(Some(SCOPE_CONFIG));
    assert!(matches!(
        api.workflow_call(request(&config, "transfers.start", "")),
        Err(ApiError::InvalidRequest(_))
    ));
    let base = request(&config, "transfers.start", "k1");
    let first = api.workflow_call(base.clone()).unwrap();
    assert_eq!(api.workflow_call(base.clone()).unwrap(), first);
    assert_eq!(calls(&api), 1);

    let conflicts = [
        WorkflowCallRequest {
            payload: vec![1, 2, 4],
            ..base.clone()
        },
        WorkflowCallRequest {
            args_json: String::from("{\"a\":1}"),
            ..base.clone()
        },
        WorkflowCallRequest {
            operation: String::from("transfers.stop"),
            ..base
        },
    ];
    for conflict in conflicts {
        assert_eq!(
            api.workflow_call(conflict),
            Err(ApiError::IdempotencyConflict(String::from("k1")))
        );
    }
    assert_eq!(calls(&api), 1);
}

#[test]
fn workflow_calls_validate_operation_and_sizes() {
    let api = service(MockState::default());
    let full = chain(None);
    let longest = "a".repeat(MAX_WORKFLOW_OPERATION_BYTES);
    assert!(api.workflow_call(request(&full, &longest, "k1")).is_ok());
    assert!(
        api.workflow_call(request(&full, "a_b-c.9.list", ""))
            .is_ok()
    );
    let too_long = "a".repeat(MAX_WORKFLOW_OPERATION_BYTES + 1);
    for operation in [
        "",
        too_long.as_str(),
        "Transfers.list",
        "a b",
        "a/list",
        "é",
    ] {
        assert!(
            matches!(
                api.workflow_call(request(&full, operation, "k2")),
                Err(ApiError::InvalidRequest(_))
            ),
            "{operation}"
        );
    }
    let big_args = WorkflowCallRequest {
        args_json: " ".repeat(MAX_WORKFLOW_ARGS_BYTES + 1),
        ..request(&full, "a.list", "")
    };
    assert!(matches!(
        api.workflow_call(big_args),
        Err(ApiError::InvalidRequest(_))
    ));
    let big_payload = WorkflowCallRequest {
        payload: vec![0; MAX_WORKFLOW_PAYLOAD_BYTES + 1],
        ..request(&full, "a.list", "")
    };
    assert!(matches!(
        api.workflow_call(big_payload),
        Err(ApiError::InvalidRequest(_))
    ));
    assert_eq!(calls(&api), 2);
}

#[test]
fn workflow_call_default_source_errors_and_wire_roundtrips() {
    let api = service(MockState {
        unsupported: true,
        ..MockState::default()
    });
    assert!(matches!(
        api.workflow_call(request(&chain(None), "system.status", "")),
        Err(ApiError::InvalidRequest(_))
    ));

    let original = request(&[9, 8], "system.status", "k");
    let decoded = WorkflowCallRequest::decode(original.encode_to_vec().as_slice()).unwrap();
    assert_eq!(decoded, original);

    let local = LocalRequest::new(
        "token",
        LocalCall::WorkflowCall {
            session_chain: vec![1],
            operation: String::from("system.status"),
            args_json: String::from("{}"),
            payload: vec![0, 255],
            idempotency_key: String::new(),
        },
    );
    let encoded = serde_json::to_string(&local).unwrap();
    assert!(encoded.contains("\"method\":\"workflow_call\""));
    assert_eq!(
        serde_json::from_str::<LocalRequest>(&encoded).unwrap(),
        local
    );
}
