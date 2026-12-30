// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Minimal privileged TUN helper hosted by the installed system service.
//!
//! It opens one TUN device per authorized local user, assigns the requested
//! overlay address and routes, and relays validated packets. It performs no
//! control-plane logic and grants no authority beyond opening and relaying.

#![forbid(unsafe_code)]
#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::std_instead_of_alloc,
    reason = "CLI helper prints usage and diagnostics to standard streams"
)]

use std::sync::Arc;

use net_vpn::helper::{Allowed, Backend, DEFAULT_ENDPOINT, Helper, HostBackend};

/// Command-line usage text.
const USAGE: &str = "Usage: quantlinks-tun-helper [--endpoint PATH] [--allow USER]... [--allow-file PATH] [--help]\n";

fn main() {
    let mut endpoint = String::from(DEFAULT_ENDPOINT);
    let mut allowed = Allowed::default();
    let mut file = String::from("/etc/quantlinks/tun-helper.users");
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--help" | "-h" => {
                print!("{USAGE}");
                return;
            }
            "--endpoint" => {
                let Some(value) = args.next() else {
                    eprintln!("quantlinks-tun-helper: --endpoint requires a value");
                    std::process::exit(2);
                };
                endpoint = value;
            }
            "--allow" => {
                let Some(value) = args.next() else {
                    eprintln!("quantlinks-tun-helper: --allow requires a value");
                    std::process::exit(2);
                };
                allowed.users.push(value);
            }
            "--allow-file" => {
                let Some(value) = args.next() else {
                    eprintln!("quantlinks-tun-helper: --allow-file requires a value");
                    std::process::exit(2);
                };
                file = value;
            }
            other => {
                eprintln!("quantlinks-tun-helper: unknown argument {other}\n{USAGE}");
                std::process::exit(2);
            }
        }
    }
    if allowed.users.is_empty()
        && let Ok(text) = std::fs::read_to_string(&file)
    {
        allowed = Allowed::parse(&text);
    }
    allowed.console_user = cfg!(target_os = "macos");
    let backend: Arc<dyn Backend> = Arc::new(HostBackend);
    let _helper = match Helper::start(&endpoint, allowed, backend) {
        Ok(helper) => helper,
        Err(error) => {
            eprintln!("quantlinks-tun-helper: cannot serve {endpoint}: {error}");
            std::process::exit(1);
        }
    };
    loop {
        std::thread::park();
    }
}
