// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Cross-role conformance vector verification (v1 role + v2 service boundaries).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::std_instead_of_core,
    reason = "integration tests assert published deterministic conformance vectors"
)]

use std::path::PathBuf;

use net_verification::{
    CONFORMANCE_SPEC, CONFORMANCE_SPEC_V2, VECTOR_LICENSE, VECTOR_ROLES, VECTOR_ROLES_V2,
    VECTOR_SCHEMA_V2, verify_vector_file, verify_vectors_dir,
};

fn vectors_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/vectors")
        .canonicalize()
        .unwrap()
}

#[test]
fn published_vectors_cover_all_roles_and_pass_reference_implementation() {
    let directory = vectors_dir();
    let reports = verify_vectors_dir(&directory).unwrap();
    assert_eq!(reports.len(), VECTOR_ROLES.len() + VECTOR_ROLES_V2.len());
    let mut total = 0_usize;
    for report in &reports {
        assert!(report.passed);
        total += report.vectors_checked;
        assert!(report.vectors_checked > 0);
        let v1_role = VECTOR_ROLES
            .iter()
            .find(|(role, _file)| *role == report.role);
        let v2_role = VECTOR_ROLES_V2
            .iter()
            .find(|(role, _file)| *role == report.role);
        let file = v1_role
            .or(v2_role)
            .map(|(_role, file)| *file)
            .expect("report role must be published");
        let text = std::fs::read_to_string(directory.join(file)).unwrap();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(document["license"], VECTOR_LICENSE);
        if v1_role.is_some() {
            assert_eq!(document["spec"], CONFORMANCE_SPEC);
            assert_eq!(document["version"], 1);
        } else {
            assert_eq!(document["spec"], CONFORMANCE_SPEC_V2);
            assert_eq!(document["version"], 2);
            assert_eq!(document["schema"], VECTOR_SCHEMA_V2);
        }
    }
    assert!(total >= 49);
}

#[test]
fn wrong_expectation_or_missing_license_is_rejected() {
    let directory = vectors_dir();
    let text = std::fs::read_to_string(directory.join("relay.json")).unwrap();
    let tampered = text.replace("010000000100000003", "010000000100000004");
    assert!(verify_vector_file("relay", "relay.json", &tampered).is_err());
    let unlicensed = text.replace("\"license\": \"CC-BY-4.0\"", "\"license\": \"proprietary\"");
    assert!(verify_vector_file("relay", "relay.json", &unlicensed).is_err());
    let missing = verify_vectors_dir(&directory.join("does-not-exist"));
    assert!(missing.is_err());
}

#[test]
fn v2_service_vectors_require_schema_and_reject_tampered_expectations() {
    let directory = vectors_dir();
    let text = std::fs::read_to_string(directory.join("services-v2.json")).unwrap();
    assert!(verify_vector_file("services", "services-v2.json", &text).is_ok());
    let tampered = text.replacen("\"status\": 404", "\"status\": 403", 1);
    assert_ne!(tampered, text);
    assert!(verify_vector_file("services", "services-v2.json", &tampered).is_err());
    let no_schema = text.replace("\"schema\": \"schema-v2.json\",", "");
    assert!(verify_vector_file("services", "services-v2.json", &no_schema).is_err());
    let wrong_schema = text.replace("\"schema-v2.json\"", "\"schema-v1.json\"");
    assert!(verify_vector_file("services", "services-v2.json", &wrong_schema).is_err());
    let unlicensed = text.replace("\"license\": \"CC-BY-4.0\"", "\"license\": \"proprietary\"");
    assert!(verify_vector_file("services", "services-v2.json", &unlicensed).is_err());
    let schema_text = std::fs::read_to_string(directory.join("schema-v2.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&schema_text).unwrap();
    assert_eq!(schema["properties"]["spec"]["const"], CONFORMANCE_SPEC_V2);
    assert_eq!(schema["properties"]["version"]["const"], 2);
    assert_eq!(schema["properties"]["license"]["const"], VECTOR_LICENSE);
}
