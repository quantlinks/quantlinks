// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-telemetry-ingest` authenticated public telemetry service.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "ingest CLI writes startup/error diagnostics to terminal streams"
)]

use core::net::SocketAddr;
use std::process::ExitCode;

use net_telemetry_collector::{
    CollectorServer, CollectorServiceConfig, DEFAULT_MAX_SERVICE_BODY_BYTES,
    DEFAULT_PUBLIC_THRESHOLD, DEFAULT_PUBLIC_WINDOW_MS, TelemetryCollector, decode_admin_token_hex,
};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("quantlinks-telemetry-ingest: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut listen: SocketAddr = "127.0.0.1:4319"
        .parse()
        .map_err(|_| String::from("invalid default listen address"))?;
    let mut window_ms = DEFAULT_PUBLIC_WINDOW_MS;
    let mut threshold = DEFAULT_PUBLIC_THRESHOLD;
    let mut max_body_bytes = DEFAULT_MAX_SERVICE_BODY_BYTES;
    let mut admin_token_file: Option<String> = None;
    let mut once = false;
    let mut smoke = false;
    let mut index = 0_usize;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "Usage: quantlinks-telemetry-ingest [--listen ADDR:PORT] [--window-ms N] [--threshold N] [--max-body-bytes N] [--admin-token-file PATH] [--once] [--smoke]\nServes authenticated public telemetry submissions, threshold-suppressed public datasets, and authenticated admin enrollment/revocation."
                );
                return Ok(ExitCode::SUCCESS);
            }
            "--listen" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--listen requires ADDR:PORT"))?;
                listen = value
                    .parse()
                    .map_err(|error| format!("invalid --listen address: {error}"))?;
            }
            "--window-ms" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--window-ms requires a number"))?;
                window_ms = value
                    .parse::<u64>()
                    .map_err(|error| format!("invalid --window-ms: {error}"))?;
            }
            "--threshold" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--threshold requires a number"))?;
                threshold = value
                    .parse::<u32>()
                    .map_err(|error| format!("invalid --threshold: {error}"))?;
            }
            "--max-body-bytes" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--max-body-bytes requires a number"))?;
                max_body_bytes = value
                    .parse::<usize>()
                    .map_err(|error| format!("invalid --max-body-bytes: {error}"))?;
            }
            "--admin-token-file" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--admin-token-file requires PATH"))?;
                admin_token_file = Some(value.clone());
            }
            "--once" => once = true,
            "--smoke" => smoke = true,
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    if smoke {
        listen = "127.0.0.1:0"
            .parse()
            .map_err(|_| String::from("invalid smoke listen address"))?;
    }
    let admin_token = match admin_token_file {
        Some(path) => {
            let text = std::fs::read_to_string(&path)
                .map_err(|error| format!("cannot read admin token file: {error}"))?;
            Some(
                decode_admin_token_hex(&text)
                    .map_err(|_| String::from("admin token file must contain 64 hex chars"))?,
            )
        }
        None => None,
    };
    let collector = TelemetryCollector::new(window_ms, threshold)
        .map_err(|error| format!("invalid collector bounds: {error}"))?;
    let server = CollectorServer::bind(
        listen,
        collector,
        CollectorServiceConfig {
            max_body_bytes,
            admin_token,
        },
    )
    .map_err(|error| error.to_string())?;
    let addr = server.local_addr().map_err(|error| error.to_string())?;
    if smoke {
        println!(
            "{{\"role\":\"telemetry-ingest\",\"status\":\"ready\",\"listen\":\"{addr}\",\"admin_enabled\":{}}}",
            admin_token.is_some()
        );
        return Ok(ExitCode::SUCCESS);
    }
    println!("quantlinks-telemetry-ingest listening on http://{addr}");
    if once {
        server.serve_once().map_err(|error| error.to_string())?;
        println!(
            "{{\"role\":\"telemetry-ingest\",\"status\":\"served\",\"requests\":{},\"accepted\":{},\"rejected\":{}}}",
            server.request_count(),
            server.accepted_count(),
            server.rejected_count()
        );
        return Ok(ExitCode::SUCCESS);
    }
    server.serve_forever().map_err(|error| error.to_string())?;
    Ok(ExitCode::SUCCESS)
}
