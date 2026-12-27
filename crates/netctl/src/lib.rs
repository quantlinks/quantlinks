// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `netctl`: thin unprivileged management CLI over the versioned `net-api`
//! local socket/Named Pipe surface, with schema-linked command coverage,
//! confirmation gates, structured JSON errors, and headless automation support.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::multiple_crate_versions,
    clippy::arithmetic_side_effects,
    clippy::integer_division_remainder_used,
    clippy::indexing_slicing,
    clippy::missing_errors_doc,
    clippy::missing_docs_in_private_items,
    clippy::too_many_lines,
    clippy::items_after_statements,
    clippy::format_push_string,
    clippy::missing_const_for_fn,
    clippy::shadow_unrelated,
    clippy::shadow_reuse,
    reason = "CLI commands group by API surface; human formatting uses small deterministic string builders; parser destructuring names are local; dependency duplicates are governed by cargo-deny"
)]

extern crate alloc;

pub mod client;
pub mod command;
pub mod completion;
pub mod credentials;
pub mod error;
pub mod execute;
pub mod format;

pub use client::{DaemonClient, LocalApiClient};
pub use command::{
    COMMAND_SPECS, Command, CommandSpec, GlobalOptions, MAX_DESIRED_TOML_BYTES, ParsedCli, Shell,
    parse_args, usage_text,
};
pub use credentials::SessionCredentials;
pub use error::{CliError, CliErrorKind};
pub use execute::{execute, render_local_command};
pub use format::{
    CommandOutput, filter_workloads, merge_log_tails, render_apply, render_config_explain,
    render_crypto, render_diagnostics, render_doctor, render_emergency_stop, render_events,
    render_filtered_explain, render_logs, render_network, render_operation, render_peers,
    render_plan, render_policy, render_status, render_support_preview, render_support_write,
    render_update_apply, render_update_plan, render_workloads,
};

use alloc::collections::BTreeSet;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::time::Duration;
use std::io::Write;

/// Runs `netctl` with provided args and output streams, returning an exit code.
pub fn run_with_args(args: &[String], out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    let wants_json = args.iter().any(|arg| arg == "--json");
    let parsed = match parse_args(args.to_vec()) {
        Ok(parsed) => parsed,
        Err(error) => {
            write_error(&error, wants_json, err);
            return error.exit_code();
        }
    };
    if let Some(output) = render_local_command(&parsed.command) {
        return match write_output(&output, &parsed.globals, out) {
            Ok(()) => 0,
            Err(error) => {
                write_error(&error, parsed.globals.json, err);
                error.exit_code()
            }
        };
    }
    let credentials_path = parsed.globals.credentials_path();
    let credentials = match SessionCredentials::load(&credentials_path) {
        Ok(credentials) => credentials,
        Err(error) => {
            write_error(&error, parsed.globals.json, err);
            return error.exit_code();
        }
    };
    let client = LocalApiClient::new(parsed.globals.endpoint(), credentials);
    if let Command::LogTail {
        max_lines,
        follow: true,
        follow_polls: None,
    } = &parsed.command
    {
        return match stream_logs(&client, *max_lines, &parsed.globals, out) {
            Ok(()) => 0,
            Err(error) => {
                write_error(&error, parsed.globals.json, err);
                error.exit_code()
            }
        };
    }
    match execute(&parsed.command, &client, &parsed.globals) {
        Ok(output) => match write_output(&output, &parsed.globals, out) {
            Ok(()) => 0,
            Err(error) => {
                write_error(&error, parsed.globals.json, err);
                error.exit_code()
            }
        },
        Err(error) => {
            write_error(&error, parsed.globals.json, err);
            error.exit_code()
        }
    }
}

fn write_output(
    output: &CommandOutput,
    globals: &GlobalOptions,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let text = if globals.json {
        serde_json::to_string_pretty(&output.payload)
            .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?
    } else {
        output.human.clone()
    };
    let mut bytes = text.into_bytes();
    if !bytes.ends_with(b"\n") {
        bytes.push(b'\n');
    }
    out.write_all(&bytes)
        .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))
}

fn write_error(error: &CliError, json: bool, err: &mut dyn Write) {
    let text = if json {
        error.to_json()
    } else {
        format!("netctl: {error}")
    };
    let mut bytes = text.into_bytes();
    bytes.push(b'\n');
    if let Err(_write_error) = err.write_all(&bytes) {}
}

/// Maximum retained sequence window for follow-mode deduplication.
const MAX_FOLLOW_SEEN: usize = 1_024;

fn stream_logs(
    client: &LocalApiClient,
    max_lines: u32,
    globals: &GlobalOptions,
    out: &mut dyn Write,
) -> Result<(), CliError> {
    let mut seen = BTreeSet::new();
    loop {
        let response = client.log_tail(max_lines)?;
        let new_lines: Vec<_> = response
            .lines
            .iter()
            .filter(|line| seen.insert(line.sequence))
            .cloned()
            .collect();
        while seen.len() > MAX_FOLLOW_SEEN {
            let Some(oldest) = seen.iter().next().copied() else {
                break;
            };
            let _removed = seen.remove(&oldest);
        }
        if globals.json {
            let payload = serde_json::json!({
                "lines": new_lines,
                "dropped_lines": response.dropped_lines,
            });
            let text = serde_json::to_string(&payload)
                .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?;
            out.write_all(text.as_bytes())
                .and_then(|()| out.write_all(b"\n"))
                .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?;
        } else {
            for line in &new_lines {
                let text = format!(
                    "{} {} {} {}\n",
                    line.sequence, line.timestamp_ms, line.level, line.message
                );
                out.write_all(text.as_bytes())
                    .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?;
            }
        }
        out.flush()
            .map_err(|error| CliError::new(CliErrorKind::Internal, error.to_string()))?;
        std::thread::sleep(Duration::from_millis(20));
    }
}
