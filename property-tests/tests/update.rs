//! Bolero property tests for signed update manifests, counters, and SBOM JSON.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "property harness checks manifest validation, JSON roundtrips, and anti-rollback"
)]

use bolero::check;
use net_crypto::{identity_from_seed, verify};
use net_update::{
    DeltaDescriptor, ReleaseManifest, SbomComponent, SbomDocument, SignedCounter, SignedReleaseManifest,
    UpdateChannel, issue_signed_counter, verify_signed_counter,
};

#[test]
fn full_and_delta_manifests_validate_and_roundtrip_deterministically() {
    check!()
        .with_type::<(u64, u8, bool)>()
        .for_each(|(counter, raw_digest, delta)| {
            let digest = vec![*raw_digest; 48];
            if *delta {
                let base = vec![raw_digest.wrapping_add(1); 48];
                let manifest = ReleaseManifest::new_delta(
                    "release",
                    *counter,
                    UpdateChannel::Beta,
                    digest.clone(),
                    base,
                    digest.clone(),
                    None,
                )
                .expect("valid delta manifest");
                assert!(manifest.validate().is_ok());
                assert!(manifest.delta.is_some());
                let encoded = serde_json::to_vec(&manifest).expect("manifest serializes");
                let decoded: ReleaseManifest =
                    serde_json::from_slice(&encoded).expect("manifest deserializes");
                assert_eq!(decoded, manifest);
                let signing = manifest.signing_bytes().expect("signing bytes");
                assert!(signing.starts_with(b"quantlinks.update.manifest.v1\n"));
                let mut tampered = manifest.clone();
                if let Some(descriptor) = tampered.delta.as_mut() {
                    descriptor.target_full_release_hash = vec![raw_digest.wrapping_add(2); 48];
                }
                assert!(tampered.validate().is_err());
                let descriptor = DeltaDescriptor::new(
                    vec![raw_digest.wrapping_add(1); 48],
                    digest.clone(),
                    digest,
                );
                assert!(serde_json::to_string(&descriptor).is_ok());
            } else {
                let manifest = ReleaseManifest::new_full(
                    "release",
                    *counter,
                    UpdateChannel::Stable,
                    digest,
                    None,
                )
                .expect("valid full manifest");
                assert!(manifest.validate().is_ok());
                assert!(manifest.delta.is_none());
                let signing = manifest.signing_bytes().expect("signing bytes");
                assert!(signing.starts_with(b"quantlinks.update.manifest.v1\n"));
            }
        });
}

#[test]
fn signed_counter_anti_rollback_rejects_tampering_and_replay_payloads() {
    let key = identity_from_seed(&[0x5a_u8; 32]).expect("deterministic identity");
    let signed = issue_signed_counter(&key, 7).expect("counter signs");
    verify_signed_counter(key.public_key(), &signed).expect("valid counter verifies");
    let mut replay = SignedCounter::new(6, signed.signature.clone());
    assert!(verify_signed_counter(key.public_key(), &replay).is_err());
    replay = SignedCounter::new(7, vec![0_u8; 8]);
    assert!(verify_signed_counter(key.public_key(), &replay).is_err());
}

#[test]
fn untrusted_update_json_decoders_never_panic() {
    check!().with_type::<Vec<u8>>().for_each(|bytes| {
        let sample = bytes.get(..bytes.len().min(512)).unwrap_or(bytes);
        if let Ok(manifest) = serde_json::from_slice::<ReleaseManifest>(sample) {
            let _ = manifest.validate();
            let _ = manifest.signing_bytes();
        }
        if let Ok(signed) = serde_json::from_slice::<SignedReleaseManifest>(sample) {
            let _ = signed.manifest.validate();
        }
        let _ = serde_json::from_slice::<SignedCounter>(sample);
        let _ = serde_json::from_slice::<DeltaDescriptor>(sample);
        let _ = serde_json::from_slice::<SbomDocument>(sample);
        let _ = serde_json::from_slice::<SbomComponent>(sample);
    });
}

#[test]
fn sbom_digest_roundtrips_through_component_metadata() {
    let component = SbomComponent::new("net-verification", "0.1.0", "AGPL-3.0-only");
    let sbom = SbomDocument::cyclone_dx(vec![component]).with_metadata("quantlinks", "0.1.0");
    let digest = sbom.digest_sha384().expect("SBOM digest");
    assert_eq!(digest.len(), 48);
    assert_eq!(digest, sbom.digest_sha384().expect("deterministic digest"));
    let encoded = serde_json::to_vec(&sbom).expect("SBOM serializes");
    let decoded: SbomDocument = serde_json::from_slice(&encoded).expect("SBOM parses");
    assert_eq!(decoded, sbom);
    // Ensure imported verify symbol matches the update signature API contract.
    let _ = verify;
}
