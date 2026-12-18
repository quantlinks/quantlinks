//! Fuzz target for signed plugin manifests and local IPC input decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_plugins::{
    HealthRequest, HealthResponse, IpcRequest, IpcResponse, SignedPluginManifest,
};
use prost::Message;

fuzz_target!(|data: &[u8]| {
    if let Ok(signed) = SignedPluginManifest::decode(data)
        && let Ok(encoded) = signed.encode()
    {
        drop(SignedPluginManifest::decode(&encoded));
    }
    drop(IpcRequest::decode(data));
    drop(IpcResponse::decode(data));
    drop(HealthRequest::decode(data));
    drop(HealthResponse::decode(data));
});
