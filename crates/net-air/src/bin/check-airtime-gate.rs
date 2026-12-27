// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! CI gate: virtual-time airtime duty-cycle, byte-budget, and 5 bps feasibility.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "command-line diagnostic output"
)]

fn main() {
    match net_air::simulator::check_airtime_gate() {
        Ok(report) => println!(
            "airtime gate passed: {} transmissions, {} bytes, {} ms airtime, duty {}/{} permille, 100 KiB at 5 bps = {} ms",
            report.transmissions,
            report.transmitted_bytes,
            report.airtime_ms,
            report.max_duty_cycle_permille_observed,
            report.duty_cycle_limit_permille,
            report.five_bps_feasibility_ms_100kib
        ),
        Err(error) => {
            eprintln!("airtime gate failed: {error}");
            std::process::exit(1);
        }
    }
}
