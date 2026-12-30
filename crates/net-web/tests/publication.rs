// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed site publication records and link parsing.
#![allow(
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::{String, ToString as _};
use alloc::vec;
use alloc::vec::Vec;

use net_auth::DidKey;
use net_crypto::hash::sha384;
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_web::publication::{
    Freshness, Link, LinkError, Publication, PublicationId, PublicationSet, SignedPublication,
    asset_root, decode_path, encode_path, share_link, validate_published_path, verify_asset,
};
use net_web::{SignedSiteManifest, SiteAsset, SiteManifest};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn manifest(key: &SignatureKeyPair, body: &[u8]) -> Vec<u8> {
    let did = DidKey::from_verifying_key(key.public_key().clone());
    let asset = SiteAsset::new(
        "/index.html",
        asset_root(body).unwrap(),
        u64::try_from(body.len()).unwrap(),
        "text/html",
        false,
    )
    .unwrap();
    verify_asset(&asset, body).unwrap();
    assert!(verify_asset(&asset, b"other").is_err());
    let manifest = SiteManifest::new(did.clone(), did, vec![asset], vec![], vec![]).unwrap();
    SignedSiteManifest::sign(manifest, key)
        .unwrap()
        .encode()
        .unwrap()
}

fn record(manifest: &[u8], sequence: u64) -> Publication {
    let digest = sha384(manifest).unwrap();
    let nonce: [u8; 16] = digest[..16].try_into().unwrap();
    Publication {
        nonce,
        sequence,
        published_at_ms: 1_000,
        withdrawn: false,
        title: String::from("Notes"),
        description: String::new(),
        entry: String::from("/index.html"),
        manifest: sha384(manifest).unwrap(),
        asset_count: 1,
        total_bytes: 5,
    }
}

#[test]
fn records_keep_identity_and_reject_rollback() {
    let owner = key(1);
    let bytes = manifest(&owner, b"hello");
    let first = SignedPublication::sign(record(&bytes, 1), &owner).unwrap();
    let second = SignedPublication::sign(record(&bytes, 2), &owner).unwrap();
    assert_eq!(first.id(), second.id());
    assert_eq!(
        PublicationId::parse(&first.id().to_string()).unwrap(),
        first.id()
    );
    assert_eq!(second.freshness(1, &first.digest()), Freshness::Newer);
    assert_eq!(second.freshness(2, &second.digest()), Freshness::Same);
    assert_eq!(first.freshness(2, &second.digest()), Freshness::Rollback);
    assert_eq!(second.freshness(2, &first.digest()), Freshness::Rollback);

    let set = PublicationSet::new(owner.public_key(), vec![second]).unwrap();
    let mut encoded = set.encode().unwrap();
    let decoded = PublicationSet::decode(&encoded).unwrap();
    assert_eq!(decoded, set);
    decoded.open_manifest(&bytes).unwrap();
    assert!(decoded.open_manifest(&manifest(&owner, b"world")).is_err());
    let last = encoded.len().saturating_sub(1);
    encoded[last] ^= 1;
    assert!(PublicationSet::decode(&encoded).is_err());

    let other = key(2);
    let foreign = SignedPublication::sign(record(&bytes, 1), &other).unwrap();
    assert_ne!(foreign.id(), first.id());
    assert!(PublicationSet::new(owner.public_key(), vec![foreign.clone()]).is_err());
    let set = PublicationSet::new(other.public_key(), vec![foreign]).unwrap();
    assert!(set.open_manifest(&bytes).is_err());

    let mut bad = record(&bytes, 0);
    assert!(bad.encode().is_err());
    bad.sequence = 1;
    bad.entry = String::from("/../x");
    assert!(bad.encode().is_err());
}

#[test]
fn links_parse_strictly() {
    let id = "ab".repeat(32);
    let parsed = Link::parse(&format!("p2p://site/{id}/a%20b.html?x=1#top")).unwrap();
    assert_eq!(
        parsed,
        Link::Site {
            id: PublicationId::parse(&id).unwrap(),
            path: String::from("/a b.html"),
        }
    );
    assert!(Link::parse(&format!("p2p://site/{id}")).is_ok());
    assert_eq!(
        Link::parse(&format!("p2p://site/{id}/%2e%2e/x")),
        Err(LinkError::Invalid)
    );
    let (endpoint, token) = ("cd".repeat(16), "ef".repeat(32));
    assert_eq!(
        Link::parse(&share_link(&endpoint, &token)),
        Ok(Link::Share { endpoint, token })
    );
    assert_eq!(
        Link::parse("p2p://share/share-12"),
        Ok(Link::LegacyShare(String::from("share-12")))
    );
    assert!(matches!(
        Link::parse("p2p://contact?peer=a"),
        Ok(Link::Contact(_))
    ));
    assert_eq!(Link::parse("p2p://other/x"), Err(LinkError::Unsupported));
    for bad in ["", "https://x", "p2p://", "p2p://share/x", "p2p://site/zz/"] {
        assert_eq!(Link::parse(bad), Err(LinkError::Invalid));
    }
    let path = "/dir/é 100%.txt";
    assert_eq!(decode_path(&encode_path(path)).unwrap(), path);
    assert!(decode_path("/%zz").is_err());
    assert!(validate_published_path("/a//b").is_err());
}
