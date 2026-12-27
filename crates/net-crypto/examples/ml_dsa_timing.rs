// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! ML-DSA-87 timing-variance harness for optional target-hardware runs.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_lossless,
    clippy::disallowed_methods,
    clippy::integer_division_remainder_used,
    clippy::missing_docs_in_private_items,
    clippy::print_stdout,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "measurement example emits author-run timing metadata and never enforces a CI threshold"
)]

use std::time::Instant;

use net_crypto::{identity_from_seed, sign, verify};

fn main() {
    let output = std::env::args().nth(1);
    let iterations = std::env::var("QUANTLINKS_TIMING_ITERATIONS")
        .ok()
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(8)
        .clamp(1, 512);
    let key = identity_from_seed(&[0x55_u8; 32]).expect("deterministic identity");
    let message = b"quantlinks phase29 ML-DSA-87 timing variance harness";
    let mut min_ns = u64::MAX;
    let mut max_ns = 0_u64;
    let mut total_ns = 0_u64;
    for _ in 0..iterations {
        let start = Instant::now();
        let signature = sign(key.secret_key(), message).expect("ML-DSA-87 sign succeeds");
        verify(key.public_key(), message, &signature).expect("ML-DSA-87 verify succeeds");
        let elapsed = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        min_ns = min_ns.min(elapsed);
        max_ns = max_ns.max(elapsed);
        total_ns = total_ns.saturating_add(elapsed);
    }
    let mean_ns = total_ns / u64::from(iterations);
    let variance_proxy_ns2 = total_ns.saturating_mul(total_ns) / u64::from(iterations);
    let json = format!(
        "{{\n  \"schema\": \"quantlinks-ml-dsa-87-timing-v1\",\n  \"author_run\": true,\n  \"threshold_enforced\": false,\n  \"algorithm\": \"ML-DSA-87\",\n  \"iterations\": {iterations},\n  \"sign_plus_verify_ns\": {{\"min\": {min_ns}, \"max\": {max_ns}, \"mean\": {mean_ns}, \"sum\": {total_ns}, \"variance_proxy\": {variance_proxy_ns2}}},\n  \"note\": \"HOST-DEPENDENT AUTHOR RUN; NOT A UNIVERSAL THROUGHPUT OR LATENCY SLA\"\n}}\n"
    );
    if let Some(path) = output {
        std::fs::write(path, json).expect("write timing report");
    } else {
        print!("{json}");
    }
}
