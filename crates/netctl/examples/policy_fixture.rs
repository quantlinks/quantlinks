// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Deterministic signed spectrum policy fixture for the system integration harness.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration fixture writes a deterministic signed test policy bundle"
)]

use std::path::PathBuf;
use std::process::ExitCode;

use net_crypto::identity_from_seed;
use net_policy::{PolicyBundle, SignedPolicyBundle, SpectrumPolicy};

fn main() -> ExitCode {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Usage: policy_fixture OUTPUT_PATH");
        return ExitCode::from(2);
    };
    if let Err(error) = run(&PathBuf::from(path)) {
        eprintln!("policy_fixture: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}

fn run(path: &PathBuf) -> Result<(), String> {
    let mut bundle = PolicyBundle {
        bundle_id: String::from("system-integration-spectrum"),
        constraint_class: Some(String::from("constrained-field")),
        suite_floor: Some(1),
        ..PolicyBundle::default()
    };
    bundle.spectrum = Some(SpectrumPolicy {
        allowed_bands: Some(vec![String::from("field-e0")]),
        max_duty_cycle_permille: Some(1_000),
        max_dwell_time_ms: Some(4_000_000),
        max_tx_power_dbm: Some(20),
        lbt_required: Some(false),
        max_channel_width_khz: Some(125),
    });
    let issuer = identity_from_seed(&[90_u8; 32]).map_err(|error| error.to_string())?;
    let signed = SignedPolicyBundle::sign(bundle, &issuer).map_err(|error| error.to_string())?;
    let json = serde_json::to_string_pretty(&signed).map_err(|error| error.to_string())?;
    std::fs::write(path, json).map_err(|error| error.to_string())
}
