// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 15 web gateway tests: p2p resolution/cache, signed CBOR manifests,
//! verified Merkle asset ranges, signed bundles, E0 estimates/cached manifest
//! verification, UCAN-gated CRDT tables, and local gateway policy.
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::cloned_ref_to_slice_refs,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::redundant_clone,
    clippy::shadow_unrelated,
    clippy::similar_names,
    clippy::too_many_lines,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration tests assert deterministic web manifest/asset/gateway fixtures"
)]

extern crate alloc;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::net::{IpAddr, Ipv4Addr};

use net_auth::{DidKey, Lease, RevocationBundle, RevocationState, TimeConfidence};
use net_blobs::compression::CompressionCodec;
use net_blobs::{CHUNK_SIZE, MerkleTree, RangeRequest, RangeResponse, build_range_response};
use net_constrained::{E0_MAX_PAYLOAD, E0_PARCEL_OVERHEAD};
use net_crypto::{SignatureKeyPair, identity_from_seed};
use net_web::{
    AliasBook, AssetRange, BundlePolicy, CodecMetadata, DynamicTable, E0ParcelBudget, Gateway,
    GatewayConfig, GatewayMethod, GatewayRequest, GatewayStatus, MAX_SITE_BUNDLE_BYTES,
    MemoryAssetProvider, P2pUrl, ResolutionSource, SignedSiteManifest, SiteAsset, SiteBundle,
    SiteCodecKind, SiteDirectory, SiteId, SiteManifest, SiteResolver, TableOp, TableSpec, WebError,
    WritePolicy, issue_owner_write_delegation,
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

fn asset_manifest(
    site_key: &SignatureKeyPair,
    asset_path: &str,
    data: &[u8],
    content_type: &str,
    brotli_preferred: bool,
    tables: Vec<TableSpec>,
) -> (SignedSiteManifest, SiteAsset) {
    let tree = MerkleTree::from_data(data).unwrap();
    let asset = SiteAsset::new(
        asset_path,
        tree.root_hash(),
        u64::try_from(data.len()).unwrap(),
        content_type,
        brotli_preferred,
    )
    .unwrap();
    let codecs = vec![
        CodecMetadata::new("opus", "audio/opus", SiteCodecKind::Audio).unwrap(),
        CodecMetadata::new("av1", "video/av1", SiteCodecKind::Video).unwrap(),
        CodecMetadata::new("wasm", "application/wasm", SiteCodecKind::Text).unwrap(),
    ];
    let manifest = SiteManifest::new(
        did(site_key),
        did(site_key),
        vec![asset.clone()],
        codecs,
        tables,
    )
    .unwrap();
    let signed = SignedSiteManifest::sign(manifest, site_key).unwrap();
    (signed, asset)
}

struct TrackingDirectory {
    manifest: Option<SignedSiteManifest>,
    calls: usize,
}

impl SiteDirectory for TrackingDirectory {
    fn lookup(&mut self, _site: &SiteId) -> Option<SignedSiteManifest> {
        self.calls += 1;
        self.manifest.clone()
    }
}

#[test]
fn p2p_resolution_offline_cache_and_no_dns_fallback() {
    let site_key = key(1);
    let (signed, asset) = asset_manifest(
        &site_key,
        "/index.html",
        b"hello p2p site",
        "text/html",
        true,
        Vec::new(),
    );
    let digest = signed.digest().unwrap();
    let did_id = SiteId::Did(did(&site_key));
    let hash_id = SiteId::Hash(digest);
    let did_url =
        P2pUrl::parse(&alloc::format!("p2p://{}/index.html", did_id.identifier())).unwrap();
    let hash_url =
        P2pUrl::parse(&alloc::format!("p2p://{}/index.html", hash_id.identifier())).unwrap();
    assert_eq!(did_url.site(), &did_id);
    assert_eq!(did_url.path(), "/index.html");
    assert_eq!(hash_url.site(), &hash_id);
    assert_eq!(
        did_url.to_string(),
        alloc::format!("p2p://{did_id}/index.html")
    );
    assert_eq!(did_id.content_hash(), None);
    assert_eq!(hash_id.content_hash(), Some(digest));
    assert_eq!(SiteId::parse(&did_id.identifier()).unwrap(), did_id);
    assert_eq!(SiteId::parse(&hash_id.identifier()).unwrap(), hash_id);

    for bad in [
        "https://example.com/",
        "p2p://example.com/index.html",
        "p2p://did:key:bad/index.html",
        "p2p://local-alias/index.html",
        &alloc::format!("p2p://{}/../secret", did_id.identifier()),
        &alloc::format!("p2p://{}/index.html?x=1", did_id.identifier()),
        &alloc::format!("p2p://{}/index.html#frag", did_id.identifier()),
    ] {
        assert!(
            matches!(P2pUrl::parse(bad), Err(WebError::InvalidUrl(_))),
            "expected invalid URL for {bad}"
        );
    }
    assert!(P2pUrl::new(did_id.clone(), "/../secret").is_err());
    assert!(P2pUrl::new(did_id.clone(), "/index.html").is_ok());

    let mut aliases = AliasBook::new();
    assert!(aliases.is_empty());
    aliases.set_alias("my-site", did_id.clone()).unwrap();
    assert_eq!(aliases.resolve_alias("my-site"), Some(&did_id));
    assert_eq!(aliases.len(), 1);
    assert!(aliases.set_alias("", did_id.clone()).is_err());
    assert!(aliases.set_alias("a/b", did_id.clone()).is_err());
    assert!(aliases.set_alias("did:key:z", did_id.clone()).is_err());
    assert!(aliases.set_alias("bad\u{202e}", did_id.clone()).is_err());
    assert!(P2pUrl::parse("p2p://my-site/index.html").is_err());
    assert_eq!(aliases.remove_alias("my-site"), Some(did_id.clone()));
    assert!(aliases.resolve_alias("my-site").is_none());

    let mut offline = SiteResolver::new(true);
    let mut directory = TrackingDirectory {
        manifest: Some(signed.clone()),
        calls: 0,
    };
    assert_eq!(
        offline.resolve_url(&did_url, Some(&mut directory)),
        Err(WebError::OfflineMiss)
    );
    assert_eq!(directory.calls, 0);
    assert!(offline.cache().is_empty());
    offline.cache_manifest(signed.clone()).unwrap();
    assert_eq!(offline.cache().len(), 2);
    let resolved_did = offline.resolve_url(&did_url, None).unwrap();
    assert_eq!(resolved_did.source, ResolutionSource::LocalCache);
    assert_eq!(resolved_did.requested_site, did_id);
    assert_eq!(resolved_did.asset, Some(asset.clone()));
    let resolved_hash = offline.resolve_url(&hash_url, None).unwrap();
    assert_eq!(resolved_hash.source, ResolutionSource::LocalCache);
    assert_eq!(resolved_hash.requested_site, hash_id);
    assert_eq!(resolved_hash.asset, Some(asset));

    let mut tampered = signed.clone();
    tampered.signature[0] ^= 0x01;
    let mut tampered_resolver = SiteResolver::new(true);
    assert_eq!(
        tampered_resolver.cache_manifest(tampered.clone()),
        Err(WebError::ManifestSignatureInvalid)
    );
    let mut directory_tampered = TrackingDirectory {
        manifest: Some(tampered),
        calls: 0,
    };
    let mut online = SiteResolver::new(false);
    assert_eq!(
        online.resolve_url(&did_url, Some(&mut directory_tampered)),
        Err(WebError::ManifestSignatureInvalid)
    );
    assert_eq!(directory_tampered.calls, 1);
    assert!(online.cache().is_empty());

    let mut online_dir = TrackingDirectory {
        manifest: Some(signed.clone()),
        calls: 0,
    };
    let fetched = online.resolve_url(&did_url, Some(&mut online_dir)).unwrap();
    assert_eq!(fetched.source, ResolutionSource::Directory);
    assert_eq!(online_dir.calls, 1);
    assert_eq!(online.cache().len(), 2);
    let cached = online.resolve_url(&did_url, Some(&mut online_dir)).unwrap();
    assert_eq!(cached.source, ResolutionSource::LocalCache);
    assert_eq!(online_dir.calls, 1);

    let wrong_site = asset_manifest(
        &key(2),
        "/index.html",
        b"other site",
        "text/html",
        false,
        Vec::new(),
    )
    .0;
    let mut wrong_dir = TrackingDirectory {
        manifest: Some(wrong_site),
        calls: 0,
    };
    let mut online2 = SiteResolver::new(false);
    assert_eq!(
        online2.resolve_url(&did_url, Some(&mut wrong_dir)),
        Err(WebError::ManifestMismatch("site did:key differs"))
    );
    let mut missing_dir = TrackingDirectory {
        manifest: None,
        calls: 0,
    };
    assert_eq!(
        online2.resolve_url(&did_url, Some(&mut missing_dir)),
        Err(WebError::SiteNotFound)
    );
    assert_eq!(
        online2.resolve_url(&did_url, None),
        Err(WebError::SiteNotFound)
    );
    let root_url = P2pUrl::parse(&alloc::format!("p2p://{}", did_id.identifier())).unwrap();
    assert_eq!(root_url.path(), "/");
    let mut offline_root = SiteResolver::new(true);
    offline_root.cache_manifest(signed).unwrap();
    assert_eq!(
        offline_root.resolve_url(&root_url, None).unwrap().asset,
        None
    );
}

#[test]
fn signed_cbor_manifest_roundtrip_strict_decode_and_signature_failures() {
    let site_key = key(3);
    let table = TableSpec::new(
        "guestbook",
        "/tables/guestbook",
        vec![String::from("author"), String::from("message")],
    )
    .unwrap();
    let (signed, asset) = asset_manifest(
        &site_key,
        "/index.html",
        b"<html>manifest test</html>",
        "text/html; charset=utf-8",
        true,
        vec![table.clone()],
    );
    assert_eq!(signed.manifest.version, 1);
    assert_eq!(signed.manifest.site, did(&site_key));
    assert_eq!(signed.manifest.owner, did(&site_key));
    assert_eq!(signed.manifest.assets, vec![asset.clone()]);
    assert_eq!(signed.manifest.table("guestbook"), Some(&table));
    assert_eq!(signed.manifest.asset("/index.html"), Some(&asset));
    assert!(signed.manifest.asset("/missing").is_none());
    signed.verify().unwrap();

    let encoded = signed.encode().unwrap();
    assert!(encoded.len() <= net_web::MAX_MANIFEST_BYTES + 16_384);
    let decoded = SignedSiteManifest::decode(&encoded).unwrap();
    assert_eq!(decoded, signed);
    decoded.verify().unwrap();
    assert_eq!(decoded.digest().unwrap(), signed.digest().unwrap());
    let manifest_bytes = signed.manifest.encode_canonical().unwrap();
    let decoded_manifest = SiteManifest::decode_canonical(&manifest_bytes).unwrap();
    assert_eq!(decoded_manifest, signed.manifest);
    assert!(signed.matches_site(&SiteId::Did(did(&site_key))).is_ok());
    assert!(
        signed
            .matches_site(&SiteId::Hash(signed.digest().unwrap()))
            .is_ok()
    );
    assert!(matches!(
        signed.matches_site(&SiteId::Did(did(&key(4)))),
        Err(WebError::ManifestMismatch(_))
    ));
    let mut wrong_hash = signed.digest().unwrap();
    wrong_hash[0] ^= 0x01;
    assert!(matches!(
        signed.matches_site(&SiteId::Hash(wrong_hash)),
        Err(WebError::ManifestMismatch(_))
    ));

    let mut bad_sig = signed.clone();
    bad_sig.signature[0] ^= 0x01;
    assert_eq!(bad_sig.verify(), Err(WebError::ManifestSignatureInvalid));
    let mut bad_sig_bytes = encoded.clone();
    let last = bad_sig_bytes.len() - 1;
    bad_sig_bytes[last] ^= 0x01;
    assert_eq!(
        SignedSiteManifest::decode(&bad_sig_bytes),
        Err(WebError::ManifestSignatureInvalid)
    );
    assert!(SignedSiteManifest::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded.clone();
    trailing.push(0);
    assert!(SignedSiteManifest::decode(&trailing).is_err());
    let mut wrong_domain = encoded.clone();
    wrong_domain[0] ^= 0xff;
    assert!(SignedSiteManifest::decode(&wrong_domain).is_err());

    assert!(matches!(
        SignedSiteManifest::sign(signed.manifest.clone(), &key(4)),
        Err(WebError::ManifestInvalid(_))
    ));

    let mut bad_version = signed.manifest.clone();
    bad_version.version = 2;
    assert!(matches!(
        bad_version.validate(),
        Err(WebError::ManifestInvalid(_))
    ));
    assert!(bad_version.encode_canonical().is_err());
    assert!(
        SiteManifest::new(
            did(&site_key),
            did(&site_key),
            Vec::new(),
            Vec::new(),
            Vec::new()
        )
        .is_err()
    );
    let duplicate_assets = SiteManifest::new(
        did(&site_key),
        did(&site_key),
        vec![asset.clone(), asset.clone()],
        Vec::new(),
        Vec::new(),
    );
    assert!(matches!(
        duplicate_assets,
        Err(WebError::ManifestInvalid(_))
    ));
    let duplicate_codecs = SiteManifest::new(
        did(&site_key),
        did(&site_key),
        vec![asset.clone()],
        vec![
            CodecMetadata::new("opus", "audio/opus", SiteCodecKind::Audio).unwrap(),
            CodecMetadata::new("opus", "audio/opus", SiteCodecKind::Audio).unwrap(),
        ],
        Vec::new(),
    );
    assert!(matches!(
        duplicate_codecs,
        Err(WebError::ManifestInvalid(_))
    ));
    let duplicate_tables = SiteManifest::new(
        did(&site_key),
        did(&site_key),
        vec![asset.clone()],
        Vec::new(),
        vec![table.clone(), table.clone()],
    );
    assert!(matches!(
        duplicate_tables,
        Err(WebError::ManifestInvalid(_))
    ));
    assert!(SiteAsset::new("/bad", [0; 48], 1, "", false).is_err());
    assert!(SiteAsset::new("relative", [0; 48], 1, "text/plain", false).is_err());
    assert!(SiteAsset::new("/x", [0; 48], 1, "text/plain\r\nX: y", false).is_err());
    assert!(TableSpec::new("", "/tables/x", vec![String::from("a")]).is_err());
    assert!(TableSpec::new("x", "/tables/x", Vec::new()).is_err());
    assert!(TableSpec::new("x", "/tables/x", vec![String::from("a"), String::from("a")]).is_err());
    assert!(CodecMetadata::new("", "text/plain", SiteCodecKind::Text).is_err());
    assert!(CodecMetadata::new("x", "", SiteCodecKind::Text).is_err());
    assert!(SiteCodecKind::parse("bogus").is_err());
    assert_eq!(SiteCodecKind::Audio.as_str(), "audio");
}

#[test]
fn verified_asset_ranges_full_get_and_tamper_fail_closed() {
    let site_key = key(5);
    let len = 20 * CHUNK_SIZE + 500;
    let data = pattern(len);
    let (signed, asset) = asset_manifest(
        &site_key,
        "/big.bin",
        &data,
        "application/octet-stream",
        false,
        Vec::new(),
    );
    let url = P2pUrl::parse(&alloc::format!(
        "p2p://{}/big.bin",
        did(&site_key).to_did_string()
    ))
    .unwrap();
    let tree = MerkleTree::from_data(&data).unwrap();
    let offset = 14 * CHUNK_SIZE;
    let length = 4 * CHUNK_SIZE;
    let range_request = RangeRequest {
        root_hash: tree.root_hash(),
        offset: u64::try_from(offset).unwrap(),
        length: u64::try_from(length).unwrap(),
    };
    let range_response = build_range_response(&tree, &data, &range_request).unwrap();
    range_response.verify(tree.root_hash()).unwrap();
    let encoded_range = range_response.encode().unwrap();
    let decoded_range = RangeResponse::decode(&encoded_range).unwrap();
    assert_eq!(decoded_range, range_response);
    assert_eq!(decoded_range.data, data[offset..offset + length]);

    let mut resolver = SiteResolver::new(true);
    resolver.cache_manifest(signed.clone()).unwrap();
    let mut provider = MemoryAssetProvider::new();
    provider.insert_range_response(
        tree.root_hash(),
        range_request.offset,
        range_request.length,
        encoded_range.clone(),
    );
    provider.insert_full_asset(&asset, data.clone());
    let mut gateway = Gateway::new(resolver);
    let range_gateway_request =
        GatewayRequest::get_range(url.clone(), range_request.offset, range_request.length);
    assert_eq!(range_gateway_request.method, GatewayMethod::Get);
    let response = gateway
        .serve(&range_gateway_request, None, &mut provider)
        .unwrap();
    assert_eq!(response.status, GatewayStatus::PartialContent);
    assert_eq!(response.status.code(), 206);
    assert_eq!(response.body, data[offset..offset + length]);
    assert_eq!(
        response.header("content-range"),
        Some(alloc::format!("bytes {}-{}/{}", offset, offset + length - 1, data.len()).as_str())
    );
    assert_eq!(
        response.header("content-type"),
        Some("application/octet-stream")
    );
    assert_eq!(
        response.header("content-length"),
        Some(length.to_string().as_str())
    );
    assert_eq!(
        response.header("x-quantlinks-verified"),
        Some("sha384-merkle")
    );
    assert_eq!(
        response.header("x-quantlinks-site"),
        Some(did(&site_key).to_did_string().as_str())
    );
    assert!(response.header("x-quantlinks-root").is_some());
    assert!(response.header("x-quantlinks-manifest-digest").is_some());

    let full = gateway
        .serve(&GatewayRequest::get(url.clone()), None, &mut provider)
        .unwrap();
    assert_eq!(full.status, GatewayStatus::Ok);
    assert_eq!(full.status.code(), 200);
    assert_eq!(full.body, data);
    assert_eq!(
        full.header("content-length"),
        Some(data.len().to_string().as_str())
    );
    let head = gateway
        .serve(&GatewayRequest::head(url.clone()), None, &mut provider)
        .unwrap();
    assert_eq!(head.status, GatewayStatus::Ok);
    assert!(head.body.is_empty());
    assert_eq!(
        head.header("content-length"),
        Some(data.len().to_string().as_str())
    );

    // Full-data fallback builds and verifies a range proof locally.
    let mut full_only = MemoryAssetProvider::new();
    full_only.insert_full_asset(&asset, data.clone());
    let fallback = gateway
        .serve(&range_gateway_request, None, &mut full_only)
        .unwrap();
    assert_eq!(fallback.status, GatewayStatus::PartialContent);
    assert_eq!(fallback.body, data[offset..offset + length]);

    // Tampered range response data or proof fails before any body is produced.
    let mut bad_data = range_response.clone();
    bad_data.data[16] ^= 0x01;
    let bad_data_encoded = bad_data.encode().unwrap();
    let mut bad_provider = MemoryAssetProvider::new();
    bad_provider.insert_range_response(
        tree.root_hash(),
        range_request.offset,
        range_request.length,
        bad_data_encoded,
    );
    assert_eq!(
        gateway.serve(&range_gateway_request, None, &mut bad_provider),
        Err(WebError::AssetHashMismatch)
    );
    let mut bad_proof = range_response.clone();
    bad_proof.proof.groups[0].chunk_hashes[0][0] ^= 0x10;
    let bad_proof_encoded = bad_proof.encode().unwrap();
    let mut bad_proof_provider = MemoryAssetProvider::new();
    bad_proof_provider.insert_range_response(
        tree.root_hash(),
        range_request.offset,
        range_request.length,
        bad_proof_encoded.clone(),
    );
    assert_eq!(
        gateway.serve(&range_gateway_request, None, &mut bad_proof_provider),
        Err(WebError::AssetHashMismatch)
    );
    let mut malformed_provider = MemoryAssetProvider::new();
    malformed_provider.insert_range_response(
        tree.root_hash(),
        range_request.offset,
        range_request.length,
        vec![0, 1, 2],
    );
    assert!(matches!(
        gateway.serve(&range_gateway_request, None, &mut malformed_provider),
        Err(WebError::RangeRejected(_))
    ));

    let resolved = gateway.resolver_mut().resolve_url(&url, None).unwrap();
    assert_eq!(resolved.asset, Some(asset.clone()));
    let direct = Gateway::serve_range_response(
        &resolved,
        &asset,
        AssetRange::new(range_request.offset, range_request.length),
        &encoded_range,
    )
    .unwrap();
    assert_eq!(direct.body, data[offset..offset + length]);
    assert_eq!(
        Gateway::serve_range_response(
            &resolved,
            &asset,
            AssetRange::new(range_request.offset, range_request.length),
            &bad_proof_encoded,
        ),
        Err(WebError::AssetHashMismatch)
    );

    let mut tampered_full = MemoryAssetProvider::new();
    let mut bad_bytes = data.clone();
    bad_bytes[0] ^= 0xff;
    tampered_full.insert_full_asset(&asset, bad_bytes);
    assert_eq!(
        gateway.serve(&GatewayRequest::get(url.clone()), None, &mut tampered_full),
        Err(WebError::AssetHashMismatch)
    );
    assert_eq!(
        gateway.serve(&range_gateway_request, None, &mut tampered_full),
        Err(WebError::AssetHashMismatch)
    );

    for (range_offset, range_length) in [
        (1_u64, u64::try_from(length).unwrap()),
        (0_u64, 100_u64),
        (0_u64, 0_u64),
        (
            u64::try_from(len + 1).unwrap(),
            u64::try_from(CHUNK_SIZE).unwrap(),
        ),
    ] {
        let request = GatewayRequest::get_range(url.clone(), range_offset, range_length);
        assert!(matches!(
            gateway.serve(&request, None, &mut provider),
            Err(WebError::RangeRejected(_))
        ));
    }
    let missing = P2pUrl::parse(&alloc::format!(
        "p2p://{}/missing.bin",
        did(&site_key).to_did_string()
    ))
    .unwrap();
    assert_eq!(
        gateway.serve(&GatewayRequest::get(missing), None, &mut provider),
        Err(WebError::AssetNotFound)
    );
    assert_eq!(
        Gateway::serve_range_response(&resolved, &asset, AssetRange::new(1, 10), &encoded_range),
        Err(WebError::RangeRejected(
            "range offset must be 16 KiB aligned"
        ))
    );
}

#[test]
fn signed_bundles_codec_policy_and_cached_manifest_verification() {
    let site_key = key(6);
    let text = b"<!doctype html><html><body><h1>quantlinks</h1></body></html>";
    let (signed, asset) = asset_manifest(
        &site_key,
        "/index.html",
        text,
        "text/html; charset=utf-8",
        true,
        Vec::new(),
    );
    let did_id = SiteId::Did(did(&site_key));
    let text_bundle = SiteBundle::build(
        did_id.clone(),
        &signed,
        "/index.html",
        text,
        &site_key,
        BundlePolicy::new(false, false),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        text_bundle.compression_manifest.manifest.codec,
        CompressionCodec::BrotliText
    );
    assert_eq!(
        text_bundle.compression_manifest.manifest.plaintext_root,
        asset.root_hash
    );
    assert_eq!(
        text_bundle
            .verify_with_manifest(&signed, 1_048_576)
            .unwrap(),
        text
    );
    let encoded = text_bundle.encode().unwrap();
    assert!(encoded.len() <= MAX_SITE_BUNDLE_BYTES);
    let decoded = SiteBundle::decode(&encoded).unwrap();
    assert_eq!(decoded, text_bundle);
    assert_eq!(
        decoded.verify_with_manifest(&signed, 1_048_576).unwrap(),
        text
    );
    assert!(SiteBundle::decode(&encoded[..encoded.len() - 1]).is_err());
    let mut trailing = encoded.clone();
    trailing.push(0);
    assert!(SiteBundle::decode(&trailing).is_err());

    let hash_site = SiteId::Hash(signed.digest().unwrap());
    let hash_bundle = SiteBundle::build(
        hash_site,
        &signed,
        "/index.html",
        text,
        &site_key,
        BundlePolicy::new(false, false),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        hash_bundle
            .verify_with_manifest(&signed, 1_048_576)
            .unwrap(),
        text
    );

    let mut bad_digest = text_bundle.clone();
    bad_digest.manifest_digest[0] ^= 0x01;
    assert_eq!(
        bad_digest.verify_with_manifest(&signed, 1_048_576),
        Err(WebError::BundleInvalid(
            "bundle manifest digest does not match cached manifest"
        ))
    );
    let mut bad_bytes = text_bundle.clone();
    bad_bytes.compressed_bytes[0] ^= 0x01;
    assert_eq!(
        bad_bytes.verify_with_manifest(&signed, 1_048_576),
        Err(WebError::BundleInvalid("bundle decompression failed"))
    );
    let mut bad_compression_sig = text_bundle.clone();
    bad_compression_sig.compression_manifest.signature[0] ^= 0x01;
    assert_eq!(
        bad_compression_sig.verify_with_manifest(&signed, 1_048_576),
        Err(WebError::BundleInvalid("bundle decompression failed"))
    );
    let mut bad_cached = signed.clone();
    bad_cached.signature[0] ^= 0x01;
    assert_eq!(
        text_bundle.verify_with_manifest(&bad_cached, 1_048_576),
        Err(WebError::ManifestSignatureInvalid)
    );
    let mut wrong_site = text_bundle.clone();
    wrong_site.site = SiteId::Did(did(&key(7)));
    assert!(matches!(
        wrong_site.verify_with_manifest(&signed, 1_048_576),
        Err(WebError::ManifestMismatch(_))
    ));
    assert_eq!(
        SiteBundle::build(
            did_id.clone(),
            &signed,
            "/index.html",
            text,
            &key(7),
            BundlePolicy::new(false, false),
        ),
        Err(WebError::BundleInvalid(
            "bundle signer does not match manifest site"
        ))
    );
    assert_eq!(
        SiteBundle::build(
            did_id,
            &signed,
            "/index.html",
            b"wrong content",
            &site_key,
            BundlePolicy::new(false, false),
        ),
        Err(WebError::AssetHashMismatch)
    );
    assert_eq!(
        SiteBundle::build(
            SiteId::Did(did(&site_key)),
            &signed,
            "/missing",
            text,
            &site_key,
            BundlePolicy::new(false, false),
        ),
        Err(WebError::AssetNotFound)
    );

    let policy = BundlePolicy::default();
    assert_eq!(
        policy.codec_for("text/plain", false),
        Some(CompressionCodec::BrotliText)
    );
    assert_eq!(
        policy.codec_for("application/json", false),
        Some(CompressionCodec::BrotliText)
    );
    assert_eq!(policy.codec_for("application/octet-stream", false), None);
    assert_eq!(
        BundlePolicy::new(true, false).codec_for("application/octet-stream", false),
        Some(CompressionCodec::ZstdSeekable)
    );
    assert_eq!(
        BundlePolicy::new(false, true).codec_for("image/png", false),
        Some(CompressionCodec::ZstdSeekable)
    );

    let binary = pattern(2_000);
    let (binary_manifest, _) = asset_manifest(
        &site_key,
        "/image.bin",
        &binary,
        "application/octet-stream",
        false,
        Vec::new(),
    );
    let cold = SiteBundle::build(
        SiteId::Did(did(&site_key)),
        &binary_manifest,
        "/image.bin",
        &binary,
        &site_key,
        BundlePolicy::new(true, false),
    )
    .unwrap()
    .unwrap();
    assert_eq!(
        cold.compression_manifest.manifest.codec,
        CompressionCodec::ZstdSeekable
    );
    assert_eq!(
        cold.verify_with_manifest(&binary_manifest, 1_048_576)
            .unwrap(),
        binary
    );
    assert_eq!(
        SiteBundle::build(
            SiteId::Did(did(&site_key)),
            &binary_manifest,
            "/image.bin",
            &binary,
            &site_key,
            BundlePolicy::new(false, false),
        ),
        Ok(None)
    );
}

#[test]
fn e0_bundle_download_estimate_parcels_and_ceremony_cached_verification() {
    let site_key = key(8);
    let page = pattern(700);
    let (signed, _) = asset_manifest(
        &site_key,
        "/index.html",
        &page,
        "text/html",
        true,
        Vec::new(),
    );
    let bundle = SiteBundle::build(
        SiteId::Did(did(&site_key)),
        &signed,
        "/index.html",
        &page,
        &site_key,
        BundlePolicy::new(false, false),
    )
    .unwrap()
    .unwrap();
    let budget = E0ParcelBudget::new(512, 10_000_000).unwrap();
    let link_rate = 4_800_u64;
    let estimate = bundle.estimate_e0_download(link_rate, budget).unwrap();
    let encoded = bundle.encode().unwrap();
    let expected_payload = u64::try_from(encoded.len()).unwrap();
    let expected_parcels =
        usize::try_from(expected_payload.div_ceil(u64::try_from(E0_MAX_PAYLOAD).unwrap())).unwrap();
    let expected_overhead = u64::try_from(expected_parcels * E0_PARCEL_OVERHEAD).unwrap();
    let expected_total = expected_payload + expected_overhead;
    let expected_ms = u64::try_from(
        u128::from(expected_total)
            .checked_mul(8)
            .unwrap()
            .checked_mul(1_000)
            .unwrap()
            .div_ceil(u128::from(link_rate)),
    )
    .unwrap();
    assert_eq!(estimate.bundle_bytes, expected_payload);
    assert_eq!(estimate.parcel_count, expected_parcels);
    assert_eq!(estimate.overhead_bytes, expected_overhead);
    assert_eq!(estimate.total_wire_bytes, expected_total);
    assert_eq!(estimate.link_rate_bps, link_rate);
    assert_eq!(estimate.estimated_ms, expected_ms);
    assert!(estimate.estimated_ms > 0);

    let plan = bundle.plan_e0_parcels(link_rate, budget).unwrap();
    assert_eq!(plan.estimate, estimate);
    assert_eq!(plan.encoded_bundle, encoded);
    assert_eq!(plan.chunks.len(), expected_parcels);
    let mut reassembled = Vec::new();
    for chunk in &plan.chunks {
        assert!(!chunk.is_empty());
        assert!(chunk.len() <= E0_MAX_PAYLOAD);
        reassembled.extend_from_slice(chunk);
    }
    assert_eq!(reassembled, encoded);
    assert_eq!(
        bundle.estimate_e0_download(0, budget),
        Err(WebError::InvalidConfig("E0 link rate must be non-zero"))
    );
    let tight_parcels = E0ParcelBudget::new(expected_parcels - 1, u64::MAX).unwrap();
    assert_eq!(
        bundle.estimate_e0_download(link_rate, tight_parcels),
        Err(WebError::FrameTooLarge)
    );
    let tight_bytes = E0ParcelBudget::new(expected_parcels, expected_total - 1).unwrap();
    assert_eq!(
        bundle.plan_e0_parcels(link_rate, tight_bytes),
        Err(WebError::FrameTooLarge)
    );
    assert!(E0ParcelBudget::new(0, 1).is_err());
    assert!(E0ParcelBudget::new(1, 0).is_err());

    let gateway = Gateway::new(SiteResolver::new(true));
    let e0_plan = gateway
        .plan_e0_site_bundle(&signed, &bundle, link_rate, budget, 1_048_576)
        .unwrap();
    assert_eq!(e0_plan.site, SiteId::Did(did(&site_key)));
    assert_eq!(e0_plan.manifest_digest, signed.digest().unwrap());
    assert_eq!(e0_plan.plaintext, page);
    assert_eq!(e0_plan.estimate, estimate);
    assert_eq!(e0_plan.plan, plan);

    let mut bad_cached = signed.clone();
    bad_cached.signature[0] ^= 0x01;
    assert_eq!(
        gateway.plan_e0_site_bundle(&bad_cached, &bundle, link_rate, budget, 1_048_576),
        Err(WebError::ManifestSignatureInvalid)
    );
    let mut bad_bundle_digest = bundle.clone();
    bad_bundle_digest.manifest_digest[0] ^= 0x01;
    assert!(matches!(
        gateway.plan_e0_site_bundle(&signed, &bad_bundle_digest, link_rate, budget, 1_048_576),
        Err(WebError::BundleInvalid(_))
    ));
    let mut bad_bundle_bytes = bundle.clone();
    bad_bundle_bytes.compressed_bytes[0] ^= 0x01;
    assert!(matches!(
        gateway.plan_e0_site_bundle(&signed, &bad_bundle_bytes, link_rate, budget, 1_048_576),
        Err(WebError::BundleInvalid(_))
    ));
    let mut wrong_site = bundle.clone();
    wrong_site.site = SiteId::Did(did(&key(9)));
    assert!(matches!(
        gateway.plan_e0_site_bundle(&signed, &wrong_site, link_rate, budget, 1_048_576),
        Err(WebError::ManifestMismatch(_))
    ));
    assert_eq!(
        gateway.plan_e0_site_bundle(&signed, &bundle, link_rate, budget, 100),
        Err(WebError::BundleInvalid("bundle decompression failed"))
    );
}

#[test]
fn ucan_write_policy_and_crdt_dynamic_table_convergence() {
    let owner_key = key(10);
    let writer_key = key(11);
    let writer_did = did(&writer_key);
    let table = TableSpec::new(
        "guestbook",
        "/tables/guestbook",
        vec![String::from("author"), String::from("message")],
    )
    .unwrap();
    let (signed, _) = asset_manifest(
        &owner_key,
        "/index.html",
        b"<html>tables</html>",
        "text/html",
        true,
        vec![table.clone()],
    );
    let lease = Lease::new(Some(100), 10_000).unwrap();
    let time = TimeConfidence::new(1_000, 10).unwrap();
    let revocations = RevocationState::new();
    let root = issue_owner_write_delegation(
        &owner_key,
        &signed,
        writer_did.clone(),
        "/tables/guestbook",
        lease,
    )
    .unwrap();
    assert_eq!(root.subject(), &did(&owner_key));
    assert_eq!(root.audience(), &writer_did);
    WritePolicy::authorize_write(
        &signed,
        core::slice::from_ref(&root),
        &time,
        &revocations,
        "/tables/guestbook",
    )
    .unwrap();
    WritePolicy::authorize_write(
        &signed,
        core::slice::from_ref(&root),
        &time,
        &revocations,
        "/tables/guestbook/row-1",
    )
    .unwrap();
    assert!(matches!(
        WritePolicy::authorize_write(
            &signed,
            core::slice::from_ref(&root),
            &time,
            &revocations,
            "/tables/other",
        ),
        Err(WebError::WriteUnauthorized(_))
    ));
    assert!(matches!(
        issue_owner_write_delegation(
            &writer_key,
            &signed,
            writer_did.clone(),
            "/tables/guestbook",
            lease,
        ),
        Err(WebError::WriteUnauthorized(_))
    ));

    let broad =
        issue_owner_write_delegation(&owner_key, &signed, writer_did.clone(), "/tables", lease)
            .unwrap();
    WritePolicy::authorize_write(&signed, &[broad], &time, &revocations, "/tables/guestbook")
        .unwrap();

    let expired_time = TimeConfidence::new(20_000, 10).unwrap();
    assert!(matches!(
        WritePolicy::authorize_write(
            &signed,
            core::slice::from_ref(&root),
            &expired_time,
            &revocations,
            "/tables/guestbook",
        ),
        Err(WebError::Auth(net_auth::AuthError::TokenExpired))
    ));
    let root_id = root.id().unwrap();
    let revocation_bundle = RevocationBundle::issue(&owner_key, 1, 900, vec![root_id]).unwrap();
    let mut revoked = RevocationState::new();
    revoked
        .apply_bundle(&revocation_bundle, &did(&owner_key), &time)
        .unwrap();
    assert!(matches!(
        WritePolicy::authorize_write(
            &signed,
            core::slice::from_ref(&root),
            &time,
            &revoked,
            "/tables/guestbook",
        ),
        Err(WebError::Auth(net_auth::AuthError::Revoked))
    ));

    let mut table_a = DynamicTable::open(signed.clone(), "guestbook", 1).unwrap();
    let mut table_b = DynamicTable::open(signed.clone(), "guestbook", 2).unwrap();
    assert_eq!(table_a.spec(), &table);
    assert!(DynamicTable::open(signed.clone(), "missing", 3).is_err());
    table_a
        .apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(1, "alice", "row-1", "message", "hello"),
        )
        .unwrap();
    table_b
        .apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(2, "bob", "row-1", "message", "world"),
        )
        .unwrap();
    table_a
        .apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(5, "zoe", "row-1", "author", "zoe"),
        )
        .unwrap();
    table_b
        .apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(5, "alice", "row-1", "author", "alice"),
        )
        .unwrap();
    assert!(matches!(
        table_a.apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(6, "alice", "row-1", "unknown", "x"),
        ),
        Err(WebError::InvalidEncoding(_))
    ));
    assert!(matches!(
        table_a.apply_write(
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &TableOp::new(6, "", "row-1", "message", "x"),
        ),
        Err(WebError::InvalidEncoding(_))
    ));
    assert!(matches!(
        table_a.apply_write(
            core::slice::from_ref(&root),
            &time,
            &revoked,
            &TableOp::new(6, "alice", "row-1", "message", "revoked"),
        ),
        Err(WebError::Auth(net_auth::AuthError::Revoked))
    ));

    let state_a = table_a.state_vector().unwrap();
    let state_b = table_b.state_vector().unwrap();
    let delta_a = table_a.delta_since(&state_b).unwrap();
    let delta_b = table_b.delta_since(&state_a).unwrap();
    table_a
        .apply_delta(core::slice::from_ref(&root), &time, &revocations, &delta_b)
        .unwrap();
    table_b
        .apply_delta(core::slice::from_ref(&root), &time, &revocations, &delta_a)
        .unwrap();
    let rows_a = table_a.rows().unwrap();
    let rows_b = table_b.rows().unwrap();
    assert_eq!(rows_a, rows_b);
    let row = rows_a.get("row-1").unwrap();
    assert_eq!(row.get("message").unwrap().value, "world");
    assert_eq!(row.get("author").unwrap().value, "zoe");
    assert_eq!(
        table_a.cell("row-1", "message").unwrap().unwrap().value,
        "world"
    );
    assert!(table_a.cell("missing", "message").unwrap().is_none());
    assert!(!table_a.ops().unwrap().is_empty());
    let persisted_snapshot = table_a.snapshot().unwrap();
    assert!(!persisted_snapshot.is_empty());
    let restored = DynamicTable::from_snapshot(
        signed.clone(),
        "guestbook",
        core::slice::from_ref(&root),
        &time,
        &revocations,
        &persisted_snapshot,
    )
    .unwrap();
    assert_eq!(restored.rows().unwrap(), rows_a);
    assert!(
        DynamicTable::from_snapshot(
            signed,
            "missing",
            core::slice::from_ref(&root),
            &time,
            &revocations,
            &persisted_snapshot,
        )
        .is_err()
    );
    assert!(TableOp::decode_line("bad").is_err());
    let op = TableOp::new(9, "a", "r", "c", "v");
    assert_eq!(TableOp::decode_line(&op.encode_line()).unwrap(), op);

    let wrong_owner_manifest = asset_manifest(
        &key(12),
        "/index.html",
        b"<html>other owner</html>",
        "text/html",
        true,
        vec![table],
    )
    .0;
    assert!(matches!(
        WritePolicy::authorize_write(
            &wrong_owner_manifest,
            &[root],
            &time,
            &revocations,
            "/tables/guestbook",
        ),
        Err(WebError::WriteUnauthorized(_))
    ));
}

#[test]
fn gateway_config_and_no_dns_source_guard() {
    let config = GatewayConfig::local_loopback(0).unwrap();
    assert!(config.bind.is_loopback());
    assert!(config.require_tls);
    assert_eq!(config.alpn(), b"quantlinks/web/1");
    assert_eq!(config.suite(), net_crypto::SuiteId::V1);
    assert!(GatewayConfig::new(IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1)), 4433, true).is_err());
    assert!(GatewayConfig::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 4433, false).is_err());

    let sources = [
        include_str!("../src/lib.rs"),
        include_str!("../src/url.rs"),
        include_str!("../src/alias.rs"),
        include_str!("../src/resolver.rs"),
        include_str!("../src/manifest.rs"),
        include_str!("../src/bundle.rs"),
        include_str!("../src/gateway.rs"),
        include_str!("../src/table.rs"),
    ];
    for source in sources {
        for forbidden in [
            "std::net",
            "ToSocketAddrs",
            "lookup_host",
            "getaddrinfo",
            "trust_dns",
            "hickory",
        ] {
            assert!(
                !source.contains(forbidden),
                "forbidden DNS/network API {forbidden} found in net-web source"
            );
        }
    }
}
