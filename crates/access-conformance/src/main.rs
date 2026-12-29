// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-conformance`: checks vectors and runs the reference scenario.

use std::io::Write as _;
use std::process::ExitCode;

/// Checks a vector file.
fn vectors(path: &str) -> Result<String, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let count = access_conformance::vectors::check(&bytes).map_err(|e| e.to_string())?;
    Ok(format!("{count} vectors passed\n"))
}

/// Runs the live scenario.
#[cfg(unix)]
fn scenario(path: &str) -> Result<String, String> {
    use core::fmt::Write as _;
    let steps =
        access_conformance::scenario::run(std::path::Path::new(path)).map_err(|e| e.to_string())?;
    let mut out = String::new();
    for step in steps {
        writeln!(out, "ok {step}").map_err(|e| e.to_string())?;
    }
    Ok(out)
}

/// Reports that no live carrier exists here.
#[cfg(not(unix))]
fn scenario(_: &str) -> Result<String, String> {
    Err(String::from("the live scenario needs Unix sockets"))
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.as_slice() {
        [command, path] if command == "vectors" => vectors(path),
        [command, path] if command == "scenario" => scenario(path),
        _ => Err(String::from(
            "usage: quantlinks-conformance vectors FILE | scenario NETD",
        )),
    };
    match result {
        Ok(text) if std::io::stdout().write_all(text.as_bytes()).is_ok() => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(error) => {
            drop(writeln!(std::io::stderr(), "{error}"));
            ExitCode::FAILURE
        }
    }
}
