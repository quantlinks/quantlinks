// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 33 dependency lockfile, Dependabot coverage, and advisory floor checks.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "dependency policy test invokes the repository lockfile checker and asserts exit status"
)]

use std::path::PathBuf;
use std::process::Command;

#[test]
fn lockfile_dependabot_coverage_and_advisory_floors_pass() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let script = root.join("scripts/verify/check-lockfiles.py");
    assert!(script.is_file(), "missing lockfile policy script");
    let output = Command::new("python3")
        .arg(&script)
        .current_dir(&root)
        .output()
        .expect("run lockfile policy check");
    assert!(
        output.status.success(),
        "lockfile policy check failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("advisory floors pass"));
    let dependabot = std::fs::read_to_string(root.join(".github/dependabot.yml")).unwrap();
    for directory in [
        "directory: /",
        "directory: /crates/net-ui/src-tauri",
        "directory: /crates/net-ui/web",
        "directory: /fuzz",
        "directory: /property-tests",
    ] {
        assert!(
            dependabot.contains(directory),
            "dependabot missing {directory}"
        );
    }
    let tauri_lock =
        std::fs::read_to_string(root.join("crates/net-ui/src-tauri/Cargo.lock")).unwrap();
    assert!(tauri_lock.contains("name = \"glib\""));
    assert!(!tauri_lock.contains("version = \"0.18.5\""));
}
