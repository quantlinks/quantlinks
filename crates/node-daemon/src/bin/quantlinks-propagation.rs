// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `quantlinks-propagation` self-hostable propagation role entrypoint.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "role binary delegates status/error output to shared role CLI"
)]

use std::process::ExitCode;

use node_daemon::{SelfHostRole, run_cli};

fn main() -> ExitCode {
    run_cli(SelfHostRole::Propagation)
}
