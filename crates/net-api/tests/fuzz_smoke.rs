// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for management API protobuf/JSON frames.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted API frames"
)]

use net_api::local_protocol::{LocalRequest, LocalResponse};
use net_api::messages::{
    AirtimeEvent, ApiEvent, ApplyConfigRequest, ApplyUpdateRequest, DoctorRequest, DutyCycleEvent,
    EmergencyStopRequest, EventClass, GetNodeStatusRequest, ListWorkloadsRequest, LogTailEvent,
    LogTailRequest, PlanConfigRequest, PlanUpdateRequest, PluginLifecycleEvent, SubscribeRequest,
    WorkloadActionRequest,
};
use prost::Message;

#[test]
fn api_proto_and_json_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x4150_492d_736d_6f6b_u64;
    for _ in 0..1_500_u32 {
        state ^= state.wrapping_shl(13);
        state ^= state.wrapping_shr(7);
        state ^= state.wrapping_shl(17);
        let len = usize::try_from(state & 0x1ff).unwrap();
        let mut bytes = Vec::with_capacity(len);
        let mut next = state;
        for _ in 0..len {
            next = next.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            bytes.push(u8::try_from((next >> 32) & 0xff).unwrap());
        }
        let _ = GetNodeStatusRequest::decode(bytes.as_slice());
        let _ = SubscribeRequest::decode(bytes.as_slice());
        let _ = ApiEvent::decode(bytes.as_slice());
        let _ = PlanConfigRequest::decode(bytes.as_slice());
        let _ = ApplyConfigRequest::decode(bytes.as_slice());
        let _ = PlanUpdateRequest::decode(bytes.as_slice());
        let _ = ApplyUpdateRequest::decode(bytes.as_slice());
        let _ = ListWorkloadsRequest::decode(bytes.as_slice());
        let _ = WorkloadActionRequest::decode(bytes.as_slice());
        let _ = DoctorRequest::decode(bytes.as_slice());
        let _ = LogTailRequest::decode(bytes.as_slice());
        let _ = EmergencyStopRequest::decode(bytes.as_slice());
        let _ = AirtimeEvent::decode(bytes.as_slice());
        let _ = DutyCycleEvent::decode(bytes.as_slice());
        let _ = LogTailEvent::decode(bytes.as_slice());
        let _ = PluginLifecycleEvent::decode(bytes.as_slice());
        let _ = EventClass::try_from(i32::try_from(state & 0x1f).unwrap());
        let text = String::from_utf8_lossy(&bytes);
        let _ = net_api::from_json::<ApiEvent>(&text);
        let _ = serde_json::from_slice::<LocalRequest>(&bytes);
        let _ = serde_json::from_slice::<LocalResponse>(&bytes);
    }
}
