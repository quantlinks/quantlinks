// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-access` owner authority CLI.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "the CLI binary writes human-readable command output and errors"
)]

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
            // The returned text contains only public status, SAS, and public keys; owner key material never leaves the keystore.
            // codeql[rust/cleartext-logging]
            // lgtm[rust/cleartext-logging]
            println!("{output}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quantlinks-access: {error}");
            ExitCode::from(2)
        }
    }
}
