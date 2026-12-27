// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for management API protobuf frames, JSON transcoding, and
//! local IPC envelopes.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_api::local_protocol::{LocalRequest, LocalResponse};
use net_api::messages::{
    ApiEvent, ApplyConfigRequest, DoctorRequest, EmergencyStopRequest, GetNodeStatusRequest,
    ListWorkloadsRequest, LogTailRequest, PlanConfigRequest, SubscribeRequest,
    WorkloadActionRequest,
};
use prost::Message;

fuzz_target!(|data: &[u8]| {
    let sample = data.get(..data.len().min(8_192)).unwrap_or(data);
    drop(GetNodeStatusRequest::decode(sample));
    drop(SubscribeRequest::decode(sample));
    drop(ApiEvent::decode(sample));
    drop(PlanConfigRequest::decode(sample));
    drop(ApplyConfigRequest::decode(sample));
    drop(ListWorkloadsRequest::decode(sample));
    drop(WorkloadActionRequest::decode(sample));
    drop(DoctorRequest::decode(sample));
    drop(LogTailRequest::decode(sample));
    drop(EmergencyStopRequest::decode(sample));
    drop(net_api::from_json::<ApiEvent>(&String::from_utf8_lossy(sample)));
    drop(serde_json::from_slice::<LocalRequest>(sample));
    drop(serde_json::from_slice::<LocalResponse>(sample));
});
