//! Phase 36 Windows Authenticode credential and workflow checks.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "Windows signing test runs repository Python checks and CLI validation"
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
fn windows_signing_credentials_and_workflow_checks_pass() {
    let root = root();
    let output = Command::new("python3")
        .arg(root.join("scripts/verify/check-release-signing.py"))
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
        .arg(root.join("scripts/release/windows-signing.py"))
        .args(["validate", "--optional"])
        .current_dir(&root)
        .env_remove("WINDOWS_CERTIFICATE_PFX_BASE64")
        .env_remove("WINDOWS_CERTIFICATE_PASSWORD")
        .env_remove("WINDOWS_SIGNING_SUBJECT")
        .output()
        .expect("run windows signing validation");
    assert!(validate.status.success());
    assert!(String::from_utf8_lossy(&validate.stdout).contains("disabled"));

    let partial = Command::new("python3")
        .arg(root.join("scripts/release/windows-signing.py"))
        .args(["validate", "--optional"])
        .current_dir(&root)
        .env("WINDOWS_SIGNING_SUBJECT", "CN=Example")
        .env_remove("WINDOWS_CERTIFICATE_PFX_BASE64")
        .env_remove("WINDOWS_CERTIFICATE_PASSWORD")
        .output()
        .expect("run partial windows signing validation");
    assert!(
        !partial.status.success(),
        "partial Windows signing secrets must fail closed"
    );

    let build_script =
        std::fs::read_to_string(root.join("packaging/windows/build-release.ps1")).unwrap();
    for needle in [
        "Find-SignTool",
        "Sign-Executable",
        "Get-AuthenticodeSignature",
        "TimeStamperCertificate",
        "WINDOWS_SIGNING_ENABLED",
    ] {
        assert!(
            build_script.contains(needle),
            "build-release.ps1 missing {needle}"
        );
    }
}
