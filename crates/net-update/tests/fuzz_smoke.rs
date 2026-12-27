// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic fuzz smoke corpus for update manifest/counter/SBOM JSON.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    let_underscore_drop,
    clippy::let_underscore_must_use,
    clippy::let_underscore_untyped,
    clippy::unwrap_used,
    reason = "fuzz smoke test feeds pseudo-random bytes to untrusted release metadata"
)]

use net_update::{
    DeltaDescriptor, ReleaseManifest, SbomComponent, SbomDocument, SbomMetadata, SignedCounter,
    SignedReleaseManifest,
};

#[test]
fn update_metadata_decoders_never_panic_on_smoke_corpus() {
    let mut state = 0x5550_4441_5445_2d73_u64;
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
        if let Ok(manifest) = serde_json::from_slice::<ReleaseManifest>(&bytes) {
            let _ = manifest.validate();
            let _ = manifest.signing_bytes();
        }
        if let Ok(signed) = serde_json::from_slice::<SignedReleaseManifest>(&bytes) {
            let _ = signed.manifest.validate();
        }
        if let Ok(counter) = serde_json::from_slice::<SignedCounter>(&bytes) {
            let _ = counter.counter;
        }
        if let Ok(delta) = serde_json::from_slice::<DeltaDescriptor>(&bytes) {
            let _ = delta;
        }
        if let Ok(sbom) = serde_json::from_slice::<SbomDocument>(&bytes) {
            let _ = sbom.digest_sha384();
        }
        let _ = serde_json::from_slice::<SbomComponent>(&bytes);
        let _ = serde_json::from_slice::<SbomMetadata>(&bytes);
    }
}
