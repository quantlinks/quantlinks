// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 35 release signing and evidence verifier checks.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "release signing test runs repository Python checks and CLI validation"
)]

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

#[test]
fn release_signing_and_evidence_checks_pass() {
    let root = root();
    let script = root.join("scripts/verify/check-release-signing.py");
    let output = Command::new("python3")
        .arg(&script)
        .current_dir(&root)
        .output()
        .expect("run release signing checks");
    assert!(
        output.status.success(),
        "release signing checks failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(String::from_utf8_lossy(&output.stdout).contains("release-signing:"));

    let validate = Command::new("python3")
        .arg(root.join("scripts/release/macos-signing.py"))
        .args(["validate", "--optional"])
        .current_dir(&root)
        .env_remove("MACOS_CERTIFICATE_P12_BASE64")
        .env_remove("MACOS_CERTIFICATE_PASSWORD")
        .env_remove("MACOS_SIGN_IDENTITY")
        .env_remove("APPLE_ID")
        .env_remove("APPLE_TEAM_ID")
        .env_remove("APPLE_APP_PASSWORD")
        .output()
        .expect("run macos signing validation");
    assert!(validate.status.success());
    assert!(String::from_utf8_lossy(&validate.stdout).contains("disabled"));

    let partial = Command::new("python3")
        .arg(root.join("scripts/release/macos-signing.py"))
        .args(["validate", "--optional"])
        .current_dir(&root)
        .env("MACOS_SIGN_IDENTITY", "Developer ID Application: Example")
        .env_remove("MACOS_CERTIFICATE_P12_BASE64")
        .env_remove("MACOS_CERTIFICATE_PASSWORD")
        .env_remove("APPLE_ID")
        .env_remove("APPLE_TEAM_ID")
        .env_remove("APPLE_APP_PASSWORD")
        .output()
        .expect("run partial macos signing validation");
    assert!(
        !partial.status.success(),
        "partial macOS signing secrets must fail closed"
    );
}
