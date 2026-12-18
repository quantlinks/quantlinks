#!/usr/bin/env bash
# Stages 4, 6, 7: deterministic qlog snapshots, virtual-time E0 DODAG/DTN/
# suite-migration simulations, media quality, policy conformance, and locale
# screenshots are covered by the Rust/UI suites invoked here.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

cargo test --locked -p net-obs --test phase20_obs qlog_snapshot_integration_hook_matches_insta_snapshot
cargo test --locked -p net-transport-proto --test transport
cargo run --quiet --locked -p net-envelope --bin check-wire-budgets
cargo run --quiet --locked -p net-air --bin check-airtime-gate
cargo test --locked -p net-air --test phase11_air
cargo test --locked -p net-constrained --test phase10_constrained virtual_time
cargo test --locked -p net-dtn --test phase12_dtn deep_space_simulator
cargo test --locked -p net-crypto --test phase2 suite_lifecycle
cargo test --locked -p net-media --test phase14_media
cargo test --locked -p net-policy --test policy
cargo test --locked -p net-verification --test commons
cargo test --locked -p net-verification --test conformance
python3 scripts/verify/check-country-branches.py
