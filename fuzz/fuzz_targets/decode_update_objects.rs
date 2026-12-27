// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for untrusted update manifests, counters, deltas, and SBOM JSON.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_update::{
    DeltaDescriptor, ReleaseManifest, SbomComponent, SbomDocument, SbomMetadata, SignedCounter,
    SignedReleaseManifest,
};

fuzz_target!(|data: &[u8]| {
    let sample = data.get(..data.len().min(8_192)).unwrap_or(data);
    if let Ok(manifest) = serde_json::from_slice::<ReleaseManifest>(sample) {
        drop(manifest.validate());
        drop(manifest.signing_bytes());
    }
    if let Ok(signed) = serde_json::from_slice::<SignedReleaseManifest>(sample) {
        drop(signed.manifest.validate());
    }
    if let Ok(counter) = serde_json::from_slice::<SignedCounter>(sample) {
        let _count = counter.counter;
    }
    if let Ok(delta) = serde_json::from_slice::<DeltaDescriptor>(sample) {
        let _descriptor = delta;
    }
    if let Ok(sbom) = serde_json::from_slice::<SbomDocument>(sample) {
        drop(sbom.digest_sha384());
    }
    drop(serde_json::from_slice::<SbomComponent>(sample));
    drop(serde_json::from_slice::<SbomMetadata>(sample));
});
