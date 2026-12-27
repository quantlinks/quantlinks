// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for signed plugin manifests, WIT/resource boundaries, and local
//! IPC input decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_plugins::{
    HealthRequest, HealthResponse, IpcRequest, IpcResponse, PluginManifest, SignedPluginManifest,
    resource_covers,
};
use prost::Message;

fuzz_target!(|data: &[u8]| {
    let sample = data.get(..data.len().min(8_192)).unwrap_or(data);
    if let Ok(signed) = SignedPluginManifest::decode(sample)
        && let Ok(encoded) = signed.encode()
    {
        drop(SignedPluginManifest::decode(&encoded));
    }
    if let Ok(manifest) = serde_json::from_slice::<PluginManifest>(sample) {
        let _allowed = manifest.allows_resource(core::str::from_utf8(sample).unwrap_or(""));
    }
    drop(IpcRequest::decode(sample));
    drop(IpcResponse::decode(sample));
    drop(HealthRequest::decode(sample));
    drop(HealthResponse::decode(sample));
    if let Ok(text) = core::str::from_utf8(sample) {
        let (pattern, resource) = text.split_once('/').unwrap_or((text, ""));
        let _covered = resource_covers(pattern, resource);
    }
});
