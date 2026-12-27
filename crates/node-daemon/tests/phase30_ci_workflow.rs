// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Phase 30 workflow preflight: ensures scheduled CI prerequisites and local
//! script references are valid before workflows run remotely.
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "workflow preflight test invokes repository checker and asserts exit status"
)]

use std::path::PathBuf;
use std::process::Command;

#[test]
fn workflow_preflight_script_passes_on_repository() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap();
    let script = root.join("scripts/verify/check-workflows.py");
    assert!(script.is_file(), "missing workflow preflight script");
    let output = Command::new("python3")
        .arg(&script)
        .current_dir(&root)
        .output()
        .expect("run workflow preflight");
    assert!(
        output.status.success(),
        "workflow preflight failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("workflow-preflight: validated"));
}
