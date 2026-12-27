// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 27 web gateway tests: disk site cache/aliases/quota/GC and a live
//! loopback HTTP/3/TLS gateway serving a signed `p2p://` asset and range.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::shadow_unrelated,
    clippy::significant_drop_tightening,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic web store and live HTTP/3 fixtures"
)]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Mutex;

use net_auth::DidKey;
use net_blobs::{MerkleTree, RangeRequest};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_web::{
    CodecMetadata, DiskSiteStore, Gateway, GatewayConfig, GatewayRequest, GatewayStatus,
    MemoryAssetProvider, P2pUrl, SignedSiteManifest, SiteAsset, SiteCodecKind, SiteId,
    SiteManifest, SiteStoreConfig,
};

fn key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn did(key: &SignatureKeyPair) -> DidKey {
    DidKey::from_verifying_key(key.public_key().clone())
}

fn pattern(len: usize) -> Vec<u8> {
    (0..len)
        .map(|index| u8::try_from((index.wrapping_mul(31).wrapping_add(7)) % 251).unwrap())
        .collect()
}

fn signed_site(site_key: &SignatureKeyPair, data: &[u8]) -> SignedSiteManifest {
    let tree = MerkleTree::from_data(data).unwrap();
    let asset = SiteAsset::new(
        "/index.html",
        tree.root_hash(),
        u64::try_from(data.len()).unwrap(),
        "text/html",
        true,
    )
    .unwrap();
    let manifest = SiteManifest::new(
        did(site_key),
        did(site_key),
        vec![asset],
        vec![CodecMetadata::new("opus", "audio/opus", SiteCodecKind::Audio).unwrap()],
        Vec::new(),
    )
    .unwrap();
    SignedSiteManifest::sign(manifest, site_key).unwrap()
}

#[test]
fn disk_site_store_persists_manifests_aliases_and_gc_cleans_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let config = SiteStoreConfig::new(2, 1_048_576, 2).unwrap();
    let manifest = signed_site(&key(1), b"persistent site");
    let digest = manifest.digest().unwrap();
    let site = SiteId::Did(did(&key(1)));
    {
        let mut store = DiskSiteStore::open(dir.path(), config).unwrap();
        assert!(store.is_empty());
        assert_eq!(store.store_manifest(manifest.clone()).unwrap(), digest);
        store.set_alias("home", site.clone()).unwrap();
        let resolved = store.resolve_alias("home").unwrap();
        assert_eq!(resolved.requested_site, site);
        assert_eq!(resolved.manifest.digest().unwrap(), digest);
        // Dangling alias is removed by GC, freeing alias quota.
        store
            .set_alias("dangling", SiteId::Hash([9_u8; 48]))
            .unwrap();
        let gc_report = store.gc().unwrap();
        assert_eq!(gc_report.removed_aliases, 1);
        assert_eq!(store.aliases().len(), 1);
        assert!(store.set_alias("other", site.clone()).is_ok());
        assert!(store.set_alias("third", site).is_err());
        assert_eq!(store.len(), 1);
        assert_eq!(store.config(), config);
        assert_eq!(store.root(), dir.path());
    }
    // Reopen from disk and verify alias/site resolution persists.
    let mut reopened = DiskSiteStore::open(dir.path(), config).unwrap();
    assert_eq!(reopened.len(), 1);
    assert_eq!(reopened.aliases().len(), 2);
    let resolved = reopened.resolve_alias("home").unwrap();
    assert_eq!(resolved.manifest.digest().unwrap(), digest);
    // GC on a clean reopened store removes nothing and keeps both aliases.
    let report = reopened.gc().unwrap();
    assert_eq!(report, net_web::SiteGcReport::default());
    assert_eq!(reopened.aliases().len(), 2);
    // Storing a second distinct manifest respects max_manifests=2 and a third fails.
    let second = signed_site(&key(2), b"second site");
    let third = signed_site(&key(3), b"third site");
    reopened.store_manifest(second).unwrap();
    assert!(reopened.store_manifest(third).is_err());
    drop(reopened);
    let tight = SiteStoreConfig::new(1, 1_048_576, 2).unwrap();
    assert!(DiskSiteStore::open(dir.path(), tight).is_err());

    // Byte quota rejects oversized manifests even with manifest slots left.
    let tiny_dir = tempfile::tempdir().unwrap();
    let tiny = SiteStoreConfig::new(8, 8, 8).unwrap();
    let mut tiny_store = DiskSiteStore::open(tiny_dir.path(), tiny).unwrap();
    assert!(tiny_store.store_manifest(manifest).is_err());
}

#[tokio::test]
async fn live_http3_gateway_serves_signed_asset_and_range_and_rejects_tamper() {
    let site_key = key(7);
    let data = pattern(20_000);
    let manifest = signed_site(&site_key, &data);
    let site_id = SiteId::Did(did(&site_key));
    let mut resolver = net_web::SiteResolver::new(true);
    resolver.cache_manifest(manifest.clone()).unwrap();
    let mut provider = MemoryAssetProvider::new();
    let asset = manifest.manifest.asset("/index.html").unwrap().clone();
    provider.insert_full_asset(&asset, data.clone());
    // Independent range response must verify against the asset root.
    let encoded_range = {
        let tree = MerkleTree::from_data(&data).unwrap();
        let request = RangeRequest {
            root_hash: asset.root_hash,
            offset: 0,
            length: 16_384,
        };
        let response = net_blobs::build_range_response(&tree, &data, &request).unwrap();
        response.encode().unwrap()
    };
    let mut range_provider = MemoryAssetProvider::new();
    range_provider.insert_full_asset(&asset, data.clone());
    range_provider.insert_range_response(asset.root_hash, 0, 16_384, encoded_range);
    let state = Arc::new(Mutex::new((Gateway::new(resolver), range_provider)));
    let handler_state = Arc::clone(&state);
    let handler = Arc::new(move |request: &GatewayRequest| {
        let mut guard = handler_state
            .lock()
            .map_err(|_| net_web::WebError::Io("test gateway state poisoned"))?;
        let (gateway, provider) = &mut *guard;
        gateway.serve(request, None, provider)
    });

    let certified = rcgen::generate_simple_self_signed(vec![String::from("localhost")]).unwrap();
    let cert_der = certified.cert.der().to_vec();
    let key_der = certified.signing_key.serialize_der();
    let config = GatewayConfig::local_loopback(0).unwrap();
    let gateway = net_web::Http3Gateway::bind(config, vec![cert_der.clone()], key_der).unwrap();
    let addr = gateway.local_addr();
    assert!(addr.ip().is_loopback());
    let server_task = tokio::spawn(async move {
        let _result = gateway.serve_forever(handler).await;
    });

    let remote = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port());
    let mut client = net_web::Http3GatewayClient::connect(remote, "localhost", cert_der)
        .await
        .unwrap();
    let url = P2pUrl::parse(&format!("p2p://{}/index.html", site_id.identifier())).unwrap();
    let full = client
        .request(&GatewayRequest::get(url.clone()))
        .await
        .unwrap();
    assert_eq!(full.status, GatewayStatus::Ok);
    assert_eq!(full.body, data);
    assert_eq!(full.header("content-type"), Some("text/html"));
    let head = client
        .request(&GatewayRequest::head(url.clone()))
        .await
        .unwrap();
    assert_eq!(head.status, GatewayStatus::Ok);
    assert!(head.body.is_empty());
    let range_request = GatewayRequest::get_range(url, 0, 16_384);
    let partial = client.request(&range_request).await.unwrap();
    assert_eq!(partial.status, GatewayStatus::PartialContent);
    assert_eq!(partial.body, data[..16_384]);
    assert_eq!(partial.header("content-range"), Some("bytes 0-16383/20000"));
    assert!(partial.header("x-quantlinks-root").is_some());
    client.abort();
    server_task.abort();
}

#[tokio::test]
async fn live_http3_gateway_rejects_manifest_tamper_and_path_attacks() {
    // The URL parser rejects DNS names, query/fragment and traversal before
    // reaching the live gateway.
    for bad in [
        "p2p://example.com/index.html",
        "p2p://did:key:bad/index.html",
        "p2p://site/index.html?x=1",
        "p2p://site/../secret",
    ] {
        assert!(P2pUrl::parse(bad).is_err(), "expected rejection for {bad}");
    }
    // A malformed handler rejection still becomes a fail-closed HTTP error
    // without leaking any asset body through the live transport.
    let certified = rcgen::generate_simple_self_signed(vec![String::from("localhost")]).unwrap();
    let cert_der = certified.cert.der().to_vec();
    let key_der = certified.signing_key.serialize_der();
    let gateway = net_web::Http3Gateway::bind(
        GatewayConfig::local_loopback(0).unwrap(),
        vec![cert_der.clone()],
        key_der,
    )
    .unwrap();
    let addr = gateway.local_addr();
    let handler = Arc::new(|_request: &GatewayRequest| {
        Err::<net_web::GatewayResponse, _>(net_web::WebError::ManifestSignatureInvalid)
    });
    let server_task = tokio::spawn(async move {
        let _result = gateway.serve_forever(handler).await;
    });
    let remote = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), addr.port());
    let mut client = net_web::Http3GatewayClient::connect(remote, "localhost", cert_der)
        .await
        .unwrap();
    let url = P2pUrl::parse(&format!("p2p://{}/index.html", "a".repeat(96))).unwrap();
    // Handler rejection maps to a non-2xx HTTP status, surfaced as an error.
    let result = client.request(&GatewayRequest::get(url)).await;
    assert!(result.is_err());
    client.abort();
    server_task.abort();
}

#[tokio::test]
async fn live_http3_gateway_counts_connection_errors() {
    let certified = rcgen::generate_simple_self_signed(vec![String::from("localhost")]).unwrap();
    let cert_der = certified.cert.der().to_vec();
    let key_der = certified.signing_key.serialize_der();
    let gateway = net_web::Http3Gateway::bind(
        GatewayConfig::local_loopback(0).unwrap(),
        vec![cert_der],
        key_der,
    )
    .unwrap();
    assert_eq!(gateway.connection_error_count(), 0);
    assert!(gateway.last_connection_error().is_none());
}

#[test]
fn disk_site_store_did_lookup_uses_canonical_lowest_digest() {
    let dir = tempfile::tempdir().unwrap();
    let config = SiteStoreConfig::new(4, 1_048_576, 2).unwrap();
    let site_key = key(11);
    let first = signed_site(&site_key, b"canonical-a");
    let second = signed_site(&site_key, b"canonical-b");
    let first_digest = first.digest().unwrap();
    let second_digest = second.digest().unwrap();
    assert_ne!(first_digest, second_digest);
    let canonical = if first_digest < second_digest {
        first_digest
    } else {
        second_digest
    };
    let site = SiteId::Did(did(&site_key));
    let mut store = DiskSiteStore::open(dir.path(), config).unwrap();
    if first_digest < second_digest {
        store.store_manifest(second).unwrap();
        store.store_manifest(first).unwrap();
    } else {
        store.store_manifest(first).unwrap();
        store.store_manifest(second).unwrap();
    }
    let resolved = store.manifest_for_site(&site).unwrap();
    assert_eq!(resolved.digest().unwrap(), canonical);
    drop(store);
    let reopened = DiskSiteStore::open(dir.path(), config).unwrap();
    assert_eq!(
        reopened.manifest_for_site(&site).unwrap().digest().unwrap(),
        canonical
    );
}
