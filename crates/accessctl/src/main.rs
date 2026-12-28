// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-access` owner authority CLI.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the CLI binary writes human-readable command output and errors"
)]

use std::io::Write as _;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args
        .first()
        .is_some_and(|value| value == "--help" || value == "-h")
    {
        print!("{}", net_accessctl::usage());
        return ExitCode::SUCCESS;
    }
    match net_accessctl::run(&args) {
        Ok(output) => {
            if output.is_empty() {
                return ExitCode::SUCCESS;
            }
            // The returned text contains only public status, SAS, and public keys; owner key material never leaves the keystore.
            let mut stdout = std::io::stdout().lock();
            if stdout
                .write_all(output.as_bytes())
                .and_then(|()| stdout.write_all(b"\n"))
                .is_err()
            {
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quantlinks-access: {error}");
            ExitCode::from(2)
        }
    }
}
