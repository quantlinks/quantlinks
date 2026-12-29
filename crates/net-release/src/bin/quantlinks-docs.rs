// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-docs`: generate/check generated API and config references,
//! validate locale/policy/runbook assets, and build or verify the localized
//! static documentation site.

#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::shadow_reuse,
    reason = "docs CLI writes generated pages and diagnostics to terminal streams and parses small command flag sets"
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use net_release::{
    ReleaseError, check_docs_site, generated_access_docs, generated_api_reference,
    generated_config_reference, generated_config_schema_json, validate_docs_assets,
    write_docs_site,
};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(message) => {
            println!("{message}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("quantlinks-docs: {error}");
            ExitCode::from(if matches!(error, ReleaseError::Usage(_)) {
                2
            } else {
                1
            })
        }
    }
}

fn usage() -> String {
    String::from(
        "quantlinks-docs: localized docs site and generated reference pipeline\n\n\
         Usage:\n\
           quantlinks-docs build --root PATH --output PATH [--write|--check]\n\
           quantlinks-docs references --root PATH [--write|--check]\n",
    )
}

fn run(args: &[String]) -> Result<String, ReleaseError> {
    let Some(command) = args.first().map(String::as_str) else {
        return Err(ReleaseError::Usage(usage()));
    };
    let rest = args.get(1..).unwrap_or(&[]);
    match command {
        "build" => command_build(rest),
        "references" => command_references(rest),
        "-h" | "--help" | "help" => Ok(usage()),
        other => Err(ReleaseError::Usage(format!(
            "unknown command {other}\n{}",
            usage()
        ))),
    }
}

fn parse_args(args: &[String]) -> Result<(PathBuf, Option<PathBuf>, bool), ReleaseError> {
    let mut root = PathBuf::from(".");
    let mut output = None;
    let mut write = false;
    let mut check = false;
    let mut index = 0_usize;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--write" => {
                write = true;
                index = index.saturating_add(1);
            }
            "--check" => {
                check = true;
                index = index.saturating_add(1);
            }
            "--root" | "--output" => {
                let Some(value) = args.get(index.saturating_add(1)) else {
                    return Err(ReleaseError::Usage(format!("{arg} requires a value")));
                };
                if arg == "--root" {
                    root = PathBuf::from(value);
                } else {
                    output = Some(PathBuf::from(value));
                }
                index = index.saturating_add(2);
            }
            other => return Err(ReleaseError::Usage(format!("unknown argument {other}"))),
        }
    }
    if write && check {
        return Err(ReleaseError::Usage(String::from(
            "choose either --write or --check",
        )));
    }
    Ok((root, output, write))
}

fn command_build(args: &[String]) -> Result<String, ReleaseError> {
    let (root, output, write) = parse_args(args)?;
    let output = output.ok_or_else(|| ReleaseError::Usage(String::from("--output is required")))?;
    if write {
        write_docs_site(&root, &output)?;
        Ok(format!("wrote localized docs site to {}", output.display()))
    } else {
        check_docs_site(&root, &output)?;
        Ok(format!(
            "localized docs site {} matches repository sources",
            output.display()
        ))
    }
}

fn command_references(args: &[String]) -> Result<String, ReleaseError> {
    let (root, _output, write) = parse_args(args)?;
    let api = generated_api_reference();
    let schema = generated_config_schema_json()?;
    let config = generated_config_reference()?;
    if write {
        write_reference(&root, "docs/api-reference.md", &api)?;
        write_reference(&root, "docs/config-reference.md", &config)?;
        write_reference(&root, "docs/config-schema.json", &schema)?;
        for (relative, text) in generated_access_docs()? {
            write_reference(&root, relative, &text)?;
        }
        Ok(format!(
            "wrote generated API/config references under {}",
            root.join("docs").display()
        ))
    } else {
        validate_docs_assets(&root)?;
        Ok(String::from(
            "generated references and policy/assets validated",
        ))
    }
}

fn write_reference(root: &Path, relative: &str, text: &str) -> Result<(), ReleaseError> {
    let path = root.join(relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            ReleaseError::Io(format!("cannot create {}: {error}", parent.display()))
        })?;
    }
    fs::write(&path, text)
        .map_err(|error| ReleaseError::Io(format!("cannot write {}: {error}", path.display())))
}
