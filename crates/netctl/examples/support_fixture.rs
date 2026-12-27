// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Prints a fresh ML-KEM-1024 recipient public key in lowercase hex for
//! support-sharing system-integration fixtures.

#![allow(
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::format_collect,
    clippy::missing_docs_in_private_items,
    reason = "integration fixture prints a deterministic test ML-KEM public key to stdout"
)]

use net_crypto::provider::Provider;
use net_crypto::{AwsLcProvider, Suite};

fn main() {
    let Ok(kem) = AwsLcProvider::new().kem_generate(&Suite::V1) else {
        eprintln!("support_fixture: failed to generate ML-KEM key");
        std::process::exit(1);
    };
    let hex: String = kem
        .public_key()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!("{hex}");
}
