//! `quantlinks-identity` self-hostable identity role entrypoint.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "role binary delegates status/error output to shared role CLI"
)]

use std::process::ExitCode;

use node_daemon::{SelfHostRole, run_cli};

fn main() -> ExitCode {
    run_cli(SelfHostRole::Identity)
}
