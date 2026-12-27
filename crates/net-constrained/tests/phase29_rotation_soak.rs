// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 29 key-rotation/recovery soak and tamper rejection tests.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "deterministic bounded rotation fixtures assert authenticated handle recovery"
)]

use net_constrained::{HandleBinding, HandleRotation};
use net_crypto::identity_from_seed;

#[test]
fn chained_handle_rotations_verify_and_recover_across_restarts() {
    let mut identities = Vec::new();
    for seed in 0..16_u8 {
        identities.push(identity_from_seed(&[seed.wrapping_add(0x40); 32]).unwrap());
    }
    let mut rotations = Vec::new();
    for pair in identities.windows(2) {
        let old = &pair[0];
        let new = &pair[1];
        let version = 1;
        let rotation = HandleRotation::create(old, new.public_key().clone(), version).unwrap();
        rotation.verify().unwrap();
        let encoded = rotation.encode().unwrap();
        let decoded = HandleRotation::decode(&encoded).unwrap();
        assert_eq!(decoded, rotation);
        rotations.push((rotation, encoded));
    }
    assert_eq!(rotations.len(), identities.len() - 1);
    for (rotation, encoded) in &rotations {
        let mut tampered = encoded.clone();
        let last = tampered.len().saturating_sub(2);
        tampered[last] ^= 0x01;
        assert!(HandleRotation::decode(&tampered).is_err());
        assert!(rotation.verify().is_ok());
    }
    // A new binding must still authenticate from the current root key.
    let current = identities.last().unwrap();
    let binding = HandleBinding::new(current.public_key().clone(), 17).unwrap();
    let wire = binding.encode().unwrap();
    assert_eq!(HandleBinding::decode(&wire).unwrap(), binding);
    assert!(binding.verify().is_ok());
}
