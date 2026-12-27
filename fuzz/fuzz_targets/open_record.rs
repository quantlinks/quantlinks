// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for sealed-record decoding and authenticated opening.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_crypto::encoding::{decode_tagged, ObjectKind};
use net_crypto::{open_record, AeadKey, AwsLcProvider, Nonce, Suite};

fuzz_target!(|data: &[u8]| {
    let is_sealed_candidate = decode_tagged(data)
        .is_ok_and(|object| object.kind() == ObjectKind::SealedRecord);
    if !is_sealed_candidate {
        return;
    }
    let Ok(key) = AeadKey::from_bytes(&[0x42_u8; 32]) else {
        return;
    };
    let Ok(nonce) = Nonce::from_bytes(&[0_u8; 12]) else {
        return;
    };
    let provider = AwsLcProvider::new();
    let _ = open_record(&provider, &Suite::V1, &key, nonce.as_bytes(), data);
});
