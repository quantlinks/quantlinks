// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for plugin manifest and IPC decoders.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted plugin decoders"
)]

use net_plugins::{
    HealthRequest, HealthResponse, IpcRequest, IpcResponse, PluginManifest, SignedPluginManifest,
    resource_covers,
};
use prost::Message;

#[test]
fn plugin_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x706c_7567_696e_6675_u64;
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
        drop(SignedPluginManifest::decode(&bytes));
        drop(IpcRequest::decode(bytes.as_slice()));
        drop(IpcResponse::decode(bytes.as_slice()));
        drop(HealthRequest::decode(bytes.as_slice()));
        drop(HealthResponse::decode(bytes.as_slice()));
        let mut mutated = bytes.clone();
        if let Some(first) = mutated.first_mut() {
            *first ^= 0xff;
        }
        drop(SignedPluginManifest::decode(&mutated));
        drop(IpcRequest::decode(mutated.as_slice()));
        let text = String::from_utf8_lossy(&bytes);
        if let Ok(manifest) = serde_json::from_slice::<PluginManifest>(&bytes) {
            let _ = manifest.allows_resource(&text);
        }
        if let Ok(utf8_text) = core::str::from_utf8(&bytes) {
            let (pattern, resource) = utf8_text.split_once('/').unwrap_or((utf8_text, ""));
            let _ = resource_covers(pattern, resource);
        }
    }
}
