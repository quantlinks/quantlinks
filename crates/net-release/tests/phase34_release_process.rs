// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 34 release process helpers, dry-run cutting, and release notes checks.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "release process test invokes repository release scripts and asserts CLI output"
)]

use std::path::PathBuf;
use std::process::Command;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

fn run_python(script: &str, args: &[&str]) -> std::process::Output {
    let root = root();
    Command::new("python3")
        .arg(root.join(script))
        .args(args)
        .current_dir(&root)
        .output()
        .expect("failed to run release process script")
}

#[test]
fn release_process_self_tests_and_cut_release_dry_runs_pass() {
    let self_test = run_python("scripts/verify/check-release-process.py", &[]);
    assert!(
        self_test.status.success(),
        "release process self-test failed: {}",
        String::from_utf8_lossy(&self_test.stderr)
    );
    assert!(String::from_utf8_lossy(&self_test.stdout).contains("release-process:"));
    let version = run_python("scripts/release/cut-release.py", &["--print-version"]);
    assert!(version.status.success());
    let version_text = String::from_utf8_lossy(&version.stdout);
    let trimmed = version_text.trim();
    assert_eq!(trimmed.split('.').count(), 3);
    assert!(trimmed.chars().all(|ch| ch.is_ascii_digit() || ch == '.'));

    for bump in ["auto", "patch", "minor", "major"] {
        let preview = run_python(
            "scripts/release/cut-release.py",
            &["--bump", bump, "--dry-run"],
        );
        assert!(
            preview.status.success(),
            "dry-run {bump} failed: {}",
            String::from_utf8_lossy(&preview.stderr)
        );
        assert!(String::from_utf8_lossy(&preview.stdout).contains("preview"));
    }
    let notes_help = run_python("scripts/release/generate-release-notes.py", &["--help"]);
    assert!(notes_help.status.success());
}
