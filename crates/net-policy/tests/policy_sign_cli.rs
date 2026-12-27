// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CLI round-trip tests for the offline `quantlinks-policy-sign` helper.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    clippy::panic,
    clippy::shadow_reuse,
    reason = "integration tests assert deterministic helper CLI behavior"
)]

use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quantlinks-policy-sign-{label}-{}",
        std::process::id()
    ));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_quantlinks-policy-sign")
}

#[test]
fn keygen_sign_verify_round_trip_and_issuer_pin() {
    let dir = temp_dir("round-trip");
    let key = dir.join("issuer.key");
    let signed = dir.join("spectrum-policy.json");

    let keygen_out = Command::new(bin())
        .args(["keygen", "--out", key.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(
        keygen_out.status.success(),
        "keygen failed: {}",
        String::from_utf8_lossy(&keygen_out.stderr)
    );
    let keygen_stdout = String::from_utf8_lossy(&keygen_out.stdout);
    let issuer = keygen_stdout
        .lines()
        .find_map(|line| line.strip_prefix("issuer: "))
        .unwrap()
        .to_string();
    assert!(issuer.starts_with("did:key:z"));

    let sign_out = Command::new(bin())
        .args([
            "sign",
            "--reference",
            "high-duty-cycle",
            "--key",
            key.to_str().unwrap(),
            "--out",
            signed.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(
        sign_out.status.success(),
        "sign failed: {}",
        String::from_utf8_lossy(&sign_out.stderr)
    );

    let verify = Command::new(bin())
        .args([
            "verify",
            "--input",
            signed.to_str().unwrap(),
            "--issuer",
            &issuer,
        ])
        .output()
        .unwrap();
    assert!(
        verify.status.success(),
        "verify failed: {}",
        String::from_utf8_lossy(&verify.stderr)
    );
    let text = String::from_utf8_lossy(&verify.stdout);
    assert!(text.contains("valid: true"));
    assert!(text.contains("bundle_id: reference-high-duty-cycle"));

    let wrong = Command::new(bin())
        .args([
            "verify",
            "--input",
            signed.to_str().unwrap(),
            "--issuer",
            "did:key:wrong",
        ])
        .output()
        .unwrap();
    assert!(!wrong.status.success());

    let original = fs::read_to_string(&signed).unwrap();
    fs::write(
        &signed,
        original.replace("high-duty-cycle", "tampered-bundle"),
    )
    .unwrap();
    let tampered = Command::new(bin())
        .args(["verify", "--input", signed.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(!tampered.status.success());

    drop(fs::remove_dir_all(&dir));
}

#[test]
fn sign_refuses_overwrite_without_force_and_rejects_open_key_permissions() {
    let dir = temp_dir("overwrite");
    let key = dir.join("issuer.key");
    let signed = dir.join("policy.json");
    let keygen = Command::new(bin())
        .args(["keygen", "--out", key.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(keygen.status.success());

    let args = [
        "sign",
        "--reference",
        "deep-space",
        "--key",
        key.to_str().unwrap(),
        "--out",
        signed.to_str().unwrap(),
    ];
    let first = Command::new(bin()).args(args).output().unwrap();
    assert!(first.status.success());
    let second = Command::new(bin()).args(args).output().unwrap();
    assert!(!second.status.success());
    assert!(String::from_utf8_lossy(&second.stderr).contains("already exists"));
    let forced = Command::new(bin())
        .args([args.as_slice(), &["--force"]].concat())
        .output()
        .unwrap();
    assert!(forced.status.success());

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&key, fs::Permissions::from_mode(0o644)).unwrap();
        let open = Command::new(bin())
            .args([
                "sign",
                "--reference",
                "deep-space",
                "--key",
                key.to_str().unwrap(),
                "--out",
                dir.join("other.json").to_str().unwrap(),
            ])
            .output()
            .unwrap();
        assert!(!open.status.success());
        assert!(String::from_utf8_lossy(&open.stderr).contains("chmod 600"));
    }

    drop(fs::remove_dir_all(&dir));
}

#[cfg(unix)]
#[test]
fn keygen_rejects_symlink_target_even_with_force() {
    let dir = temp_dir("symlink");
    let victim = dir.join("victim.txt");
    fs::write(&victim, "keep").unwrap();
    let link = dir.join("issuer.key");
    std::os::unix::fs::symlink(&victim, &link).unwrap();
    let output = Command::new(bin())
        .args(["keygen", "--out", link.to_str().unwrap(), "--force"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert_eq!(fs::read_to_string(&victim).unwrap(), "keep");
    drop(fs::remove_dir_all(&dir));
}
