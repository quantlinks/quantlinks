// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-update-server` reference artifact server for signed releases.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::missing_docs_in_private_items,
    clippy::arithmetic_side_effects,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    reason = "server CLI writes startup/error diagnostics to terminal streams"
)]

use core::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

use net_release::update_server::UpdateServer;

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(message) => {
            eprintln!("quantlinks-update-server: {message}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<ExitCode, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut root = PathBuf::from("dist/update");
    let mut listen: SocketAddr = "127.0.0.1:8080"
        .parse()
        .map_err(|_| String::from("invalid default listen address"))?;
    let mut once = false;
    let mut smoke = false;
    let mut index = 0usize;
    while let Some(arg) = args.get(index) {
        match arg.as_str() {
            "--help" | "-h" => {
                println!(
                    "Usage: quantlinks-update-server [--root DIR] [--listen ADDR:PORT] [--once] [--smoke]\nServes signed update manifests and artifacts over local HTTP/static files. Run behind an operator-managed TLS reverse proxy for HTTPS publishing."
                );
                return Ok(ExitCode::SUCCESS);
            }
            "--root" => {
                index += 1;
                root = PathBuf::from(
                    args.get(index)
                        .ok_or_else(|| String::from("--root requires a directory"))?,
                );
            }
            "--smoke" => smoke = true,
            "--listen" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| String::from("--listen requires ADDR:PORT"))?;
                listen = value
                    .parse()
                    .map_err(|error| format!("invalid --listen address: {error}"))?;
            }
            "--once" => once = true,
            other => return Err(format!("unknown argument {other}")),
        }
        index += 1;
    }
    let smoke_root = if smoke {
        let temp = std::env::temp_dir().join(format!(
            "quantlinks-update-server-smoke-{}",
            std::process::id()
        ));
        let _created = std::fs::create_dir_all(&temp);
        root.clone_from(&temp);
        listen = "127.0.0.1:0"
            .parse()
            .map_err(|_| String::from("invalid smoke listen address"))?;
        Some(temp)
    } else {
        None
    };
    let server = UpdateServer::bind(&root, listen).map_err(|error| error.to_string())?;
    let addr = server.local_addr().map_err(|error| error.to_string())?;
    if smoke {
        println!(
            "{{\"role\":\"update-server\",\"status\":\"ready\",\"listen\":\"{addr}\",\"root\":\"{}\"}}",
            root.display()
        );
        if let Some(path) = smoke_root {
            let _removed = std::fs::remove_dir_all(path);
        }
        return Ok(ExitCode::SUCCESS);
    }
    println!(
        "quantlinks-update-server listening on http://{addr} root={}",
        root.display()
    );
    if once {
        server.serve_once().map_err(|error| error.to_string())?;
        let stats = server.stats();
        println!(
            "{{\"role\":\"update-server\",\"status\":\"served\",\"requests\":{},\"successful\":{},\"rejected\":{}}}",
            stats.requests, stats.successful, stats.rejected
        );
        return Ok(ExitCode::SUCCESS);
    }
    server.serve_forever().map_err(|error| error.to_string())?;
    Ok(ExitCode::SUCCESS)
}
