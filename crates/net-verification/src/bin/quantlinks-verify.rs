// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-verify`: run the published conformance vectors against the
//! reference implementation.
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::arbitrary_source_item_ordering,
    clippy::missing_docs_in_private_items,
    clippy::std_instead_of_core,
    reason = "verification CLI emits JSON/markdown reports to stdout/stderr"
)]

use std::path::PathBuf;
use std::process::ExitCode;

use net_verification::verify_vectors_dir;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) != Some("conformance") {
        eprintln!("Usage: quantlinks-verify conformance [--vectors DIR]");
        return ExitCode::from(2);
    }
    let mut directory = PathBuf::from("docs/vectors");
    let mut index = 1_usize;
    while let Some(arg) = args.get(index) {
        if arg == "--vectors" {
            let Some(value) = args.get(index.saturating_add(1)) else {
                eprintln!("error: --vectors requires a directory");
                return ExitCode::from(2);
            };
            directory = PathBuf::from(value);
            index = index.saturating_add(2);
        } else {
            eprintln!("error: unknown argument {arg}");
            return ExitCode::from(2);
        }
    }
    match verify_vectors_dir(&directory) {
        Ok(reports) => match serde_json::to_string_pretty(&reports) {
            Ok(text) => {
                println!("{text}");
                ExitCode::SUCCESS
            }
            Err(error) => {
                eprintln!("error: failed to serialize report: {error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            eprintln!("conformance failed: {error}");
            ExitCode::FAILURE
        }
    }
}
