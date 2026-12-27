// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CLI smoke tests for the authenticated public telemetry ingest service.
#![allow(
    clippy::unwrap_used,
    clippy::std_instead_of_core,
    reason = "CLI smoke tests invoke the built binary and parse fixed JSON output"
)]

use std::process::Command;

#[test]
fn smoke_and_help_report_ingest_service() {
    let binary = env!("CARGO_BIN_EXE_quantlinks-telemetry-ingest");
    let help = Command::new(binary).arg("--help").output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8_lossy(&help.stdout).contains("quantlinks-telemetry-ingest"));

    let smoke = Command::new(binary).arg("--smoke").output().unwrap();
    assert!(smoke.status.success());
    let stdout = String::from_utf8_lossy(&smoke.stdout);
    assert!(stdout.contains("\"role\":\"telemetry-ingest\""));
    assert!(stdout.contains("\"status\":\"ready\""));
    assert!(stdout.contains("\"admin_enabled\":false"));
}
