// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CI gate: fails when compiled E0/E3 wire-cost declarations exceed baseline.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "command-line diagnostic output"
)]

use net_envelope::budgets::{baseline_costs, check_budgets, parse_baseline};

/// Committed baseline JSON document.
const BASELINE_JSON: &str = include_str!("../../budgets/baseline.json");

fn main() {
    let baseline = match parse_baseline(BASELINE_JSON) {
        Ok(baseline) => baseline,
        Err(error) => {
            eprintln!("wire-budget baseline invalid: {error}");
            std::process::exit(1);
        }
    };
    let current = baseline_costs();
    match check_budgets(&current, &baseline) {
        Ok(()) => println!("wire-budget check passed ({} declarations)", current.len()),
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    }
}
