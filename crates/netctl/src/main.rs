// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Thin `netctl` command-line entry point.

#![allow(
    clippy::multiple_crate_versions,
    reason = "dependency duplicates are governed by workspace cargo-deny"
)]

use std::process::ExitCode;

/// Entry point.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();
    let mut out = stdout.lock();
    let mut err = stderr.lock();
    let code = netctl::run_with_args(&args, &mut out, &mut err);
    ExitCode::from(code)
}
