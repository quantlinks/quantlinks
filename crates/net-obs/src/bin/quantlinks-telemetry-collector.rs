// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-telemetry-collector` minimal opt-in OTLP/HTTP JSON receiver.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    reason = "collector CLI writes startup/error diagnostics to terminal streams"
)]

use core::net::SocketAddr;
use std::process::ExitCode;

use net_obs::{CollectorConfig, TelemetryCollector};

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("quantlinks-telemetry-collector: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut listen: SocketAddr = "127.0.0.1:4318"
        .parse()
        .map_err(|_| String::from("invalid default listen address"))?;
    let mut config = CollectorConfig::default();
    let mut once = false;
    let mut smoke = false;
    let mut index = 0usize;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "Usage: quantlinks-telemetry-collector [--listen ADDR:PORT] [--max-body-bytes N] [--once] [--smoke]\nReceives opt-in OTLP/HTTP JSON posts, defensively redacts payloads, and never enables telemetry by itself."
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
            "--max-body-bytes" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--max-body-bytes requires a number"))?;
                config.max_body_bytes = value
                    .parse::<usize>()
                    .map_err(|error| format!("invalid --max-body-bytes: {error}"))?;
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
    let collector = TelemetryCollector::bind(listen, config).map_err(|error| error.to_string())?;
    let addr = collector.local_addr().map_err(|error| error.to_string())?;
    if smoke {
        println!("{{\"role\":\"telemetry-collector\",\"status\":\"ready\",\"listen\":\"{addr}\"}}");
        return Ok(ExitCode::SUCCESS);
    }
    println!("quantlinks-telemetry-collector listening on http://{addr}");
    if once {
        collector.serve_once().map_err(|error| error.to_string())?;
        println!(
            "{{\"role\":\"telemetry-collector\",\"status\":\"served\",\"received\":{},\"requests\":{}}}",
            collector.received().len(),
            collector.request_count()
        );
        return Ok(ExitCode::SUCCESS);
    }
    collector
        .serve_forever()
        .map_err(|error| error.to_string())?;
    Ok(ExitCode::SUCCESS)
}
