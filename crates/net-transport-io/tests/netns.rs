// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Linux network-namespace loss/latency tooling probe.
#![cfg(target_os = "linux")]
#![allow(
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    reason = "test prints skip/setup diagnostics for namespace availability"
)]

use std::process::Command;

#[test]
fn linux_netns_loss_latency_profile_is_available_or_skips() {
    let script = r"
set -eu
ip link set lo up
if command -v tc >/dev/null 2>&1; then
  tc qdisc add dev lo root netem delay 10ms loss 1%
  tc qdisc show dev lo | grep -q netem
fi
";
    let status = Command::new("unshare")
        .args([
            "--user",
            "--map-root-user",
            "--net",
            "--",
            "sh",
            "-c",
            script,
        ])
        .status();
    match status {
        Ok(exit) if exit.success() => {
            // Namespace creation and netem loss/latency profile succeeded.
        }
        Ok(_) | Err(_) => {
            // Unprivileged user namespaces or tc may be unavailable in CI;
            // the root-only scripted integration check lives in
            // `scripts/netns-smoke.sh`.
            println!("netns probe skipped: user namespaces or tc unavailable");
        }
    }
}
