// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 23 tests: release SBOM/manifests, offline HSM key-index advancement,
//! CLI signing/verification, Phase 20 updater anti-rollback against real
//! produced artifacts, and localized docs-site validation/build behavior.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::arithmetic_side_effects,
    clippy::assert_is_empty,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::multiple_crate_versions,
    clippy::redundant_clone,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::std_instead_of_alloc,
    clippy::std_instead_of_core,
    clippy::too_many_lines,
    clippy::uninlined_format_args,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests drive deterministic release/docs fixtures and ephemeral test keys"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use net_crypto::{SignatureKeyPair, XmssSha256H10KeyPair, identity_from_seed};
use net_release::{
    FileKeyIndex, IndexedOfflineSigner, KeyIndexState, OfflineHsmBackend, ReleaseError,
    TrustRootDocument, assemble_signed_manifest, build_docs_site, build_manifest, check_docs_site,
    generated_api_reference, generated_config_reference, generated_config_schema_json,
    markdown_to_html, parse_manifest, parse_sbom, sbom_from_cargo_metadata, sha384_bytes,
    sign_manifest_with_hsm, validate_docs_assets, validate_site_locales, verify_release,
};
use net_update::{
    ApplyOutcome, InstalledRelease, MemoryCounterStore, MockHealthProbe, MockSlotManager,
    ReleaseManifest, ReleaseTrustRoot, SignedReleaseManifest, SlotId, StatefulScheme,
    UpdateChannel, UpdateEngine, UpdateError, verify_signed_manifest,
};
use serde_json::Value;

static NEXT_DIR: AtomicU64 = AtomicU64::new(0);

fn temp_dir(tag: &str) -> PathBuf {
    let seq = NEXT_DIR.fetch_add(1, Ordering::Relaxed);
    let dir =
        std::env::temp_dir().join(format!("quantlinks-p23-{}-{seq}-{tag}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn cleanup(dir: &Path) {
    if fs::remove_dir_all(dir).is_err() {}
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        let destination = target.join(entry.file_name());
        if path.is_dir() {
            copy_tree(&path, &destination);
        } else {
            fs::copy(&path, &destination).unwrap();
        }
    }
}

fn ml_key(seed: u8) -> SignatureKeyPair {
    identity_from_seed(&[seed; 32]).unwrap()
}

fn xmss_key(seed: u8) -> XmssSha256H10KeyPair {
    XmssSha256H10KeyPair::from_seed(&[seed; 96]).unwrap()
}

fn trust_root(ml: &SignatureKeyPair, xmss: &XmssSha256H10KeyPair) -> ReleaseTrustRoot {
    ReleaseTrustRoot::new(
        ml.public_key().as_bytes().to_vec(),
        None,
        Some(xmss.verifying_key_bytes()),
    )
    .unwrap()
}

fn signed_with_keys(
    manifest: ReleaseManifest,
    ml: &SignatureKeyPair,
    xmss: &mut XmssSha256H10KeyPair,
) -> SignedReleaseManifest {
    let payload = manifest.signing_bytes().unwrap();
    let ml_signature = net_crypto::sign(ml.secret_key(), &payload)
        .unwrap()
        .as_bytes()
        .to_vec();
    let stateful_signature = xmss.sign_detached(&payload).unwrap();
    SignedReleaseManifest::new(
        manifest,
        ml_signature,
        net_update::StatefulSignature::new(StatefulScheme::XmssSha256H10, stateful_signature),
    )
}

struct TestHsm {
    ml: SignatureKeyPair,
    xmss: XmssSha256H10KeyPair,
    seen_indices: Vec<u64>,
    fail_next_stateful: Arc<AtomicBool>,
}

impl TestHsm {
    fn new() -> Self {
        Self {
            ml: ml_key(31),
            xmss: xmss_key(32),
            seen_indices: Vec::new(),
            fail_next_stateful: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl OfflineHsmBackend for TestHsm {
    fn scheme(&self) -> StatefulScheme {
        StatefulScheme::XmssSha256H10
    }

    fn sign_ml_dsa(&mut self, message: &[u8]) -> Result<Vec<u8>, ReleaseError> {
        Ok(net_crypto::sign(self.ml.secret_key(), message)
            .unwrap()
            .as_bytes()
            .to_vec())
    }

    fn sign_stateful(
        &mut self,
        message: &[u8],
        one_time_index: u64,
    ) -> Result<Vec<u8>, ReleaseError> {
        self.seen_indices.push(one_time_index);
        if self.fail_next_stateful.swap(false, Ordering::SeqCst) {
            return Err(ReleaseError::KeyIndex(String::from(
                "simulated HSM failure after index reservation",
            )));
        }
        self.xmss
            .sign_detached(message)
            .map_err(|error| ReleaseError::Crypto(error.to_string()))
    }
}

#[test]
fn sbom_is_deterministic_cyclonedx_and_verifies_against_manifest() {
    let metadata = r#"{
        "packages": [
            {"name": "zeta", "version": "1.0.0", "license": "MIT"},
            {"name": "alpha", "version": "2.0.0", "license": null},
            {"name": "alpha", "version": "2.0.0", "license": null}
        ]
    }"#;
    let sbom = sbom_from_cargo_metadata(metadata).unwrap();
    assert_eq!(sbom.bom_format, "CycloneDX");
    assert_eq!(sbom.spec_version, "1.5");
    assert_eq!(sbom.version, 1);
    assert_eq!(sbom.components.len(), 2);
    assert_eq!(sbom.components[0].name, "alpha");
    assert_eq!(sbom.components[0].licenses[0].id, "NOASSERTION");
    assert_eq!(sbom.components[1].name, "zeta");
    let first_digest = sbom.digest_sha384().unwrap();
    let second = sbom_from_cargo_metadata(metadata).unwrap();
    assert_eq!(first_digest, second.digest_sha384().unwrap());
    let json = serde_json::to_string(&sbom).unwrap();
    assert!(json.contains("\"bomFormat\":\"CycloneDX\""));
    assert!(json.contains("\"specVersion\":\"1.5\""));
    assert!(json.contains("\"type\":\"library\""));
    assert!(sbom_from_cargo_metadata("{\"packages\":[]}").is_err());
    assert!(sbom_from_cargo_metadata("not-json").is_err());

    let artifact = b"produced release artifact bytes";
    let manifest = build_manifest(artifact, &sbom, "v0.1.0", 1, UpdateChannel::Stable).unwrap();
    assert_eq!(
        manifest.sbom_sha384.as_ref(),
        Some(&first_digest),
        "manifest must carry the SBOM digest"
    );
    assert_eq!(manifest.artifact_sha384, sha384_bytes(artifact).unwrap());
    let sbom_roundtrip = parse_sbom(&serde_json::to_string(&sbom).unwrap()).unwrap();
    assert_eq!(sbom_roundtrip, sbom);
}

#[test]
fn offline_key_index_persists_advance_before_sign_and_never_reuses_index() {
    let dir = temp_dir("key-index");
    let index_path = dir.join("xmss-index.json");
    let mut hsm = TestHsm::new();
    let fail_flag = Arc::clone(&hsm.fail_next_stateful);
    let root = trust_root(&hsm.ml, &hsm.xmss);
    let sbom = sbom_from_cargo_metadata(
        r#"{"packages":[{"name":"netd","version":"0.1.0","license":"AGPL-3.0-only"}]}"#,
    )
    .unwrap();
    let manifest1 =
        build_manifest(b"artifact-one", &sbom, "v0.1.0", 1, UpdateChannel::Stable).unwrap();
    let manifest2 =
        build_manifest(b"artifact-two", &sbom, "v0.1.1", 2, UpdateChannel::Stable).unwrap();

    {
        let mut signer = IndexedOfflineSigner::open(&mut hsm, &index_path, 2).unwrap();
        let signed1 = sign_manifest_with_hsm(manifest1.clone(), &mut signer, &root).unwrap();
        verify_signed_manifest(&signed1, &root).unwrap();
        assert_eq!(signer.key_index().next_index().unwrap(), 1);
        let state: KeyIndexState = serde_json::from_slice(&fs::read(&index_path).unwrap()).unwrap();
        assert_eq!(state.next_index, 1);
        assert_eq!(state.max_index, 2);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&index_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        // A failed HSM operation burns the reserved index instead of reusing it.
        fail_flag.store(true, Ordering::SeqCst);
        let failed = sign_manifest_with_hsm(manifest2.clone(), &mut signer, &root);
        assert!(matches!(failed, Err(ReleaseError::Update(_))));
        assert_eq!(signer.key_index().next_index().unwrap(), 2);
    }
    assert_eq!(hsm.seen_indices, vec![0, 1]);

    // A fresh process reopens the persisted state, sees exhaustion, and refuses.
    let mut reopened = IndexedOfflineSigner::open(&mut hsm, &index_path, 2).unwrap();
    assert_eq!(reopened.key_index().remaining().unwrap(), 0);
    let manifest3 =
        build_manifest(b"artifact-three", &sbom, "v0.1.2", 3, UpdateChannel::Stable).unwrap();
    assert!(sign_manifest_with_hsm(manifest3, &mut reopened, &root).is_err());
    assert_eq!(hsm.seen_indices, vec![0, 1]);

    // Reusing an index file with a different scheme/max bound is rejected.
    assert!(FileKeyIndex::open(&index_path, StatefulScheme::LmsSha256, 2).is_err());
    assert!(FileKeyIndex::open(&index_path, StatefulScheme::XmssSha256H10, 3).is_err());

    cleanup(&dir);
}

#[test]
fn leftover_key_index_lock_file_does_not_block_reservation() {
    let dir = temp_dir("stale-key-lock");
    let index_path = dir.join("xmss-index.json");
    fs::write(index_path.with_extension("json.lock"), b"stale").unwrap();
    let mut index = FileKeyIndex::open(&index_path, StatefulScheme::XmssSha256H10, 2).unwrap();
    assert_eq!(index.reserve().unwrap(), 0);
    assert_eq!(index.next_index().unwrap(), 1);
    cleanup(&dir);
}

#[test]
fn signed_manifest_verifies_with_phase20_updater_and_anti_rollback_uses_real_files() {
    let dir = temp_dir("updater");
    let artifact_one = b"real-produced-artifact-one".to_vec();
    let artifact_two = b"real-produced-artifact-two".to_vec();
    let artifact_one_path = dir.join("quantlinks-one.tar.gz");
    let artifact_two_path = dir.join("quantlinks-two.tar.gz");
    fs::write(&artifact_one_path, &artifact_one).unwrap();
    fs::write(&artifact_two_path, &artifact_two).unwrap();
    let sbom = sbom_from_cargo_metadata(
        r#"{"packages":[{"name":"netd","version":"0.1.0","license":"AGPL-3.0-only"}]}"#,
    )
    .unwrap();
    let sbom_path = dir.join("sbom.cdx.json");
    fs::write(&sbom_path, serde_json::to_vec_pretty(&sbom).unwrap()).unwrap();

    let ml = ml_key(41);
    let mut xmss = xmss_key(42);
    let root = trust_root(&ml, &xmss);
    let manifest_one = build_manifest(
        &fs::read(&artifact_one_path).unwrap(),
        &parse_sbom(&fs::read_to_string(&sbom_path).unwrap()).unwrap(),
        "v0.1.0",
        1,
        UpdateChannel::Stable,
    )
    .unwrap();
    let signed_one = signed_with_keys(manifest_one, &ml, &mut xmss);
    verify_signed_manifest(&signed_one, &root).unwrap();
    let report = verify_release(
        &signed_one,
        &root,
        Some(UpdateChannel::Stable),
        &fs::read(&artifact_one_path).unwrap(),
        Some(&sbom),
    )
    .unwrap();
    assert_eq!(report.release_id, "v0.1.0");
    assert_eq!(report.counter, 1);
    assert!(report.sbom_verified);
    assert!(
        verify_release(
            &signed_one,
            &root,
            Some(UpdateChannel::Beta),
            &artifact_one,
            Some(&sbom)
        )
        .is_err()
    );
    assert!(verify_release(&signed_one, &root, None, b"tampered", Some(&sbom)).is_err());

    let base_hash = sha384_bytes(b"installed-base").unwrap();
    let slots = MockSlotManager::new().with_active(InstalledRelease::new(
        SlotId::A,
        "v0",
        0,
        base_hash.clone(),
        base_hash,
    ));
    let counter_store = MemoryCounterStore::new();
    let mut engine = UpdateEngine::new(
        root.clone(),
        UpdateChannel::Stable,
        Box::new(slots),
        Box::new(MockHealthProbe::new(true)),
        Box::new(counter_store.clone()),
        ml_key(49),
    );
    let outcome = engine.apply(&signed_one, &artifact_one).unwrap();
    assert!(matches!(outcome, ApplyOutcome::Activated { .. }));
    assert_eq!(engine.stored_counter().unwrap(), 1);

    // Replaying the same real produced manifest/artifact is rejected.
    assert!(matches!(
        engine.apply(&signed_one, &artifact_one),
        Err(UpdateError::RollbackRejected {
            proposed: 1,
            stored: 1
        })
    ));

    // A tampered artifact with a valid manifest is rejected before activation.
    let manifest_two = build_manifest(
        &fs::read(&artifact_two_path).unwrap(),
        &sbom,
        "v0.2.0",
        2,
        UpdateChannel::Stable,
    )
    .unwrap();
    let signed_two = signed_with_keys(manifest_two, &ml, &mut xmss);
    assert!(matches!(
        engine.apply(&signed_two, b"wrong-bytes"),
        Err(UpdateError::ArtifactMismatch(_))
    ));
    let outcome_two = engine
        .apply(&signed_two, &fs::read(&artifact_two_path).unwrap())
        .unwrap();
    assert!(matches!(outcome_two, ApplyOutcome::Activated { .. }));
    assert_eq!(engine.stored_counter().unwrap(), 2);

    // Old valid manifest stays rejected after the counter advanced.
    assert!(matches!(
        engine.plan(&signed_one),
        Err(UpdateError::RollbackRejected {
            proposed: 1,
            stored: 2
        })
    ));
    cleanup(&dir);
}

#[test]
fn net_release_cli_builds_sbom_manifests_assembles_signatures_and_verifies() {
    let dir = temp_dir("cli");
    let artifact_path = dir.join("artifact.tar.gz");
    fs::write(&artifact_path, b"cli produced artifact").unwrap();
    let metadata_path = dir.join("metadata.json");
    fs::write(
        &metadata_path,
        r#"{"packages":[{"name":"netd","version":"0.1.0","license":"AGPL-3.0-only"}]}"#,
    )
    .unwrap();
    let sbom_path = dir.join("sbom.cdx.json");
    let manifest_path = dir.join("manifest.json");
    let signing_bytes_path = dir.join("manifest.signing-bytes");
    let signed_path = dir.join("signed.json");
    let trust_root_path = dir.join("trust-root.json");
    let ml_sig_path = dir.join("ml.sig");
    let xmss_sig_path = dir.join("xmss.sig");
    let tool = env!("CARGO_BIN_EXE_net-release");

    let status = Command::new(tool)
        .args([
            "sbom",
            "--metadata",
            metadata_path.to_str().unwrap(),
            "--output",
            sbom_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());

    let status = Command::new(tool)
        .args([
            "manifest",
            "--artifact",
            artifact_path.to_str().unwrap(),
            "--sbom",
            sbom_path.to_str().unwrap(),
            "--release-id",
            "v0.3.0",
            "--counter",
            "7",
            "--channel",
            "beta",
            "--output",
            manifest_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let manifest = parse_manifest(&fs::read_to_string(&manifest_path).unwrap()).unwrap();
    assert_eq!(manifest.release_id, "v0.3.0");
    assert_eq!(manifest.counter, 7);
    assert_eq!(manifest.channel, UpdateChannel::Beta);

    let status = Command::new(tool)
        .args([
            "signing-bytes",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--output",
            signing_bytes_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let payload = fs::read(&signing_bytes_path).unwrap();
    assert_eq!(payload, manifest.signing_bytes().unwrap());

    let ml = ml_key(51);
    let mut xmss = xmss_key(52);
    let ml_signature = net_crypto::sign(ml.secret_key(), &payload)
        .unwrap()
        .as_bytes()
        .to_vec();
    let xmss_signature = xmss.sign_detached(&payload).unwrap();
    fs::write(&ml_sig_path, &ml_signature).unwrap();
    fs::write(&xmss_sig_path, &xmss_signature).unwrap();
    let root = trust_root(&ml, &xmss);
    fs::write(
        &trust_root_path,
        serde_json::to_string_pretty(&TrustRootDocument::from_root(&root)).unwrap(),
    )
    .unwrap();

    let status = Command::new(tool)
        .args([
            "assemble-signed",
            "--manifest",
            manifest_path.to_str().unwrap(),
            "--ml-dsa-signature",
            ml_sig_path.to_str().unwrap(),
            "--stateful-scheme",
            "xmss_sha256_h10",
            "--stateful-signature",
            xmss_sig_path.to_str().unwrap(),
            "--trust-root",
            trust_root_path.to_str().unwrap(),
            "--output",
            signed_path.to_str().unwrap(),
        ])
        .status()
        .unwrap();
    assert!(status.success());
    let signed: SignedReleaseManifest =
        serde_json::from_str(&fs::read_to_string(&signed_path).unwrap()).unwrap();
    verify_signed_manifest(&signed, &root).unwrap();

    let output = Command::new(tool)
        .args([
            "verify",
            "--signed",
            signed_path.to_str().unwrap(),
            "--trust-root",
            trust_root_path.to_str().unwrap(),
            "--artifact",
            artifact_path.to_str().unwrap(),
            "--sbom",
            sbom_path.to_str().unwrap(),
            "--channel",
            "beta",
        ])
        .output()
        .unwrap();
    assert!(output.status.success(), "{:?}", output);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["release_id"], "v0.3.0");
    assert_eq!(report["counter"], 7);
    assert_eq!(report["sbom_verified"], true);

    // Wrong channel and tampered artifact fail verification.
    let wrong_channel = Command::new(tool)
        .args([
            "verify",
            "--signed",
            signed_path.to_str().unwrap(),
            "--trust-root",
            trust_root_path.to_str().unwrap(),
            "--artifact",
            artifact_path.to_str().unwrap(),
            "--channel",
            "stable",
        ])
        .output()
        .unwrap();
    assert!(!wrong_channel.status.success());

    let tampered_path = dir.join("tampered.tar.gz");
    fs::write(&tampered_path, b"tampered artifact").unwrap();
    let tampered = Command::new(tool)
        .args([
            "verify",
            "--signed",
            signed_path.to_str().unwrap(),
            "--trust-root",
            trust_root_path.to_str().unwrap(),
            "--artifact",
            tampered_path.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(!tampered.status.success());

    // External signature assembly also accepts raw in-memory output from the
    // same signing path without exposing private keys to the tool.
    let assembled = assemble_signed_manifest(
        manifest.clone(),
        ml_signature,
        StatefulScheme::XmssSha256H10,
        xmss_signature,
        Some(&root),
    )
    .unwrap();
    assert_eq!(assembled.manifest.release_id, manifest.release_id);
    cleanup(&dir);
}

#[test]
fn docs_site_builds_all_locales_and_generated_references() {
    let root = repo_root();
    validate_docs_assets(&root).unwrap();
    let locales = validate_site_locales(&root).unwrap();
    assert_eq!(locales.len(), 5);
    assert_eq!(locales["ar"].direction, "rtl");
    assert!(locales["fr"].machine_generated);
    assert!(!locales["en"].machine_generated);

    let files = build_docs_site(&root).unwrap();
    assert!(files.contains_key("index.html"));
    assert!(files.contains_key("site.css"));
    assert!(files.contains_key("site.js"));
    assert!(files.contains_key("assets/logo.svg"));
    assert!(files.contains_key("en/search-index.js"));
    for locale in ["en", "fr", "zh-CN", "ar", "es"] {
        for page in [
            "index.html",
            "api-reference.html",
            "config-reference.html",
            "runbooks/relay-operation.html",
            "runbooks/identity-rotation.html",
            "runbooks/orphaned-route-recovery.html",
            "runbooks/incident-response.html",
            "ui-guide.html",
            "documentation-guide.html",
        ] {
            let expected = if page == "index.html" {
                format!("{locale}/index.html")
            } else {
                format!("{locale}/{page}")
            };
            assert!(files.contains_key(&expected), "missing {expected}");
        }
    }
    let arabic = String::from_utf8(files["ar/index.html"].clone()).unwrap();
    assert!(arabic.contains("lang=\"ar\""));
    assert!(arabic.contains("dir=\"rtl\""));
    assert!(arabic.contains("data-machine-translation=\"true\""));
    let chinese = String::from_utf8(files["zh-CN/index.html"].clone()).unwrap();
    assert!(chinese.contains("lang=\"zh-CN\""));
    assert!(chinese.contains("首页"));
    assert!(
        !files.keys().any(|path| path.starts_with("pseudo/")),
        "docs pseudo-locale must not be generated"
    );
    let english = String::from_utf8(files["en/index.html"].clone()).unwrap();
    assert!(english.contains(&format!(
        "quantlinks documentation version {}",
        env!("CARGO_PKG_VERSION")
    )));
    assert!(english.contains("<script defer src=\"../en/search-index.js\"></script>"));
    assert!(english.contains("<script defer src=\"../site.js\"></script>"));
    assert!(english.contains("Explore the stack"));
    assert!(!english.contains("Building the whitepaper"));
    assert!(!english.contains("id=\"layout\""));
    let docs_guide = String::from_utf8(files["en/documentation-guide.html"].clone()).unwrap();
    assert!(docs_guide.contains("Building the whitepaper"));
    assert!(docs_guide.contains("Documentation guide"));
    assert!(
        !english.contains("<script>"),
        "docs pages must not use inline scripts"
    );
    let api_page = String::from_utf8(files["en/api-reference.html"].clone()).unwrap();
    assert!(api_page.contains("GetNodeStatus"));
    let config_page = String::from_utf8(files["en/config-reference.html"].clone()).unwrap();
    assert!(config_page.contains("ConfigDocument"));
    assert!(config_page.contains("range 1-4096"));
    assert!(config_page.contains("Validation and cross-field rules"));
    assert!(api_page.contains("Authentication and scopes"));
    assert!(api_page.contains("Limits and mutation safety"));
    assert!(api_page.contains("session:config"));
    for page in [
        "programs.html",
        "features.html",
        "settings-reference.html",
        "networking-guide.html",
        "content-guide.html",
        "plugins-guide.html",
        "constrained-guide.html",
        "radio-hardware.html",
        "identity-guide.html",
        "observability-guide.html",
        "limits.html",
        "security.html",
        "verification.html",
    ] {
        assert!(
            files.contains_key(&format!("en/{page}")),
            "missing new documentation page {page}"
        );
    }
    let ui_page = String::from_utf8(files["en/ui-guide.html"].clone()).unwrap();
    assert!(ui_page.contains("pinned to the running UI build"));
    check_docs_site(&root, &root.join("docs/site")).unwrap();

    assert_eq!(
        fs::read_to_string(root.join("docs/api-reference.md")).unwrap(),
        generated_api_reference()
    );
    assert_eq!(
        fs::read_to_string(root.join("docs/config-reference.md")).unwrap(),
        generated_config_reference().unwrap()
    );
    assert_eq!(
        fs::read_to_string(root.join("docs/config-schema.json")).unwrap(),
        generated_config_schema_json().unwrap()
    );
}

#[test]
fn missing_locale_strings_policy_assets_or_unmarked_translations_fail_build() {
    let root = repo_root();
    let dir = temp_dir("missing-locale");
    let i18n_dir = dir.join("docs/i18n");
    copy_tree(&root.join("docs/i18n"), &i18n_dir);

    let fr_path = i18n_dir.join("fr.json");
    let mut fr: Value = serde_json::from_str(&fs::read_to_string(&fr_path).unwrap()).unwrap();
    let _removed = fr["strings"].as_object_mut().unwrap().remove("page-home");
    fs::write(&fr_path, serde_json::to_string_pretty(&fr).unwrap()).unwrap();
    let error = validate_site_locales(&dir).unwrap_err();
    assert!(
        error
            .to_string()
            .contains("missing required string page-home")
    );
    copy_tree(&root.join("docs/i18n"), &i18n_dir);

    let es_path = i18n_dir.join("es.json");
    let mut es: Value = serde_json::from_str(&fs::read_to_string(&es_path).unwrap()).unwrap();
    es["machine_generated"] = Value::Bool(false);
    fs::write(&es_path, serde_json::to_string_pretty(&es).unwrap()).unwrap();
    let error = validate_site_locales(&dir).unwrap_err();
    assert!(error.to_string().contains("must mark machine-generated"));
    copy_tree(&root.join("docs/i18n"), &i18n_dir);

    fs::remove_file(i18n_dir.join("ar.json")).unwrap();
    let error = validate_site_locales(&dir).unwrap_err();
    assert!(error.to_string().contains("ar.json"));
    cleanup(&dir);

    // Removing a required policy/runbook asset from a copy of the docs tree
    // must fail asset validation (release guard behavior).
    let asset_root = temp_dir("missing-asset");
    copy_tree(&root.join("docs"), &asset_root.join("docs"));
    copy_tree(
        &root.join("crates/net-ui/web/locales"),
        &asset_root.join("crates/net-ui/web/locales"),
    );
    fs::remove_file(asset_root.join("docs/runbooks/incident-response.md")).unwrap();
    let error = validate_docs_assets(&asset_root).unwrap_err();
    assert!(error.to_string().contains("incident-response.md"));
    cleanup(&asset_root);
}

#[test]
fn markdown_renderer_escapes_html_and_renders_structures() {
    let html = markdown_to_html(
        "# Title\n\nA **bold** and `code` [link](https://example.invalid) <script>x</script>\n\n- one\n- two\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n",
    );
    assert!(html.contains("<h1>Title</h1>"));
    assert!(html.contains("<strong>bold</strong>"));
    assert!(html.contains("<code>code</code>"));
    assert!(html.contains("&lt;script&gt;x&lt;/script&gt;"));
    assert!(html.contains("<ul>"));
    assert!(html.contains("<table>"));
    assert!(html.contains("<td>1</td>"));
}
