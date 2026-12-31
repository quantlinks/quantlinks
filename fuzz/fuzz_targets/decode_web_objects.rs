// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Fuzz target for signed CBOR site manifest and site bundle decoders.
#![no_main]

use libfuzzer_sys::fuzz_target;
use net_web::publication::{
    Link, Publication, PublicationSet, decode_path, encode_path, validate_published_path,
};
use net_web::{SignedSiteManifest, SiteBundle, SiteManifest};

fuzz_target!(|data: &[u8]| {
    if let Ok(record) = Publication::decode(data) {
        assert_eq!(record.encode().ok().as_deref(), Some(data));
    }
    if let Ok(set) = PublicationSet::decode(data) {
        assert_eq!(set.encode().ok().as_deref(), Some(data));
        drop(set.open_manifest(data));
    }
    if let Ok(text) = core::str::from_utf8(data) {
        drop(Link::parse(text));
        drop(validate_published_path(text));
        if let Ok(path) = decode_path(text) {
            assert_eq!(decode_path(&encode_path(&path)).ok(), Some(path));
        }
    }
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
