// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for signed CBOR site manifest and site bundle decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_web::{SignedSiteManifest, SiteBundle, SiteManifest};

fuzz_target!(|data: &[u8]| {
    if let Ok(signed) = SignedSiteManifest::decode(data) {
        if let Ok(encoded) = signed.encode() {
            drop(SignedSiteManifest::decode(&encoded));
        }
    }
    if let Ok(manifest) = SiteManifest::decode_canonical(data) {
        if let Ok(encoded) = manifest.encode_canonical() {
            drop(SiteManifest::decode_canonical(&encoded));
        }
    }
    if let Ok(bundle) = SiteBundle::decode(data) {
        if let Ok(encoded) = bundle.encode() {
            drop(SiteBundle::decode(&encoded));
        }
    }
});
