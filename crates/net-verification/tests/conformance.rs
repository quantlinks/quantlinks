//! Cross-role conformance vector verification.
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
    CONFORMANCE_SPEC, VECTOR_LICENSE, VECTOR_ROLES, verify_vector_file, verify_vectors_dir,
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
    assert_eq!(reports.len(), VECTOR_ROLES.len());
    let mut total = 0_usize;
    for report in &reports {
        assert!(report.passed);
        total += report.vectors_checked;
        assert!(report.vectors_checked > 0);
        let role = VECTOR_ROLES
            .iter()
            .find(|(role, _file)| *role == report.role)
            .unwrap();
        let text = std::fs::read_to_string(directory.join(role.1)).unwrap();
        let document: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(document["spec"], CONFORMANCE_SPEC);
        assert_eq!(document["license"], VECTOR_LICENSE);
    }
    assert!(total >= 15);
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
