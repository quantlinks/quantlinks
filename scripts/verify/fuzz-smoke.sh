#!/usr/bin/env bash
# Stage 3: deterministic attack harnesses and fuzz-target smoke checks.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

cargo check --locked --manifest-path fuzz/Cargo.toml
RUSTFLAGS="${RUSTFLAGS:-} -C debug-assertions" cargo check --locked --release --manifest-path fuzz/Cargo.toml --bins
cargo test --locked -p net-transport-proto --test attack_harness
cargo test --locked -p net-transport-proto --test fuzz_smoke
cargo test --locked -p net-blobs --test fuzz_smoke
cargo test --locked -p net-constrained --test fuzz_smoke
cargo test --locked -p net-dtn --test fuzz_smoke
cargo test --locked -p net-media --test fuzz_smoke
cargo test --locked -p net-overlay --test fuzz_smoke
cargo test --locked -p net-resolver --test fuzz_smoke
cargo test --locked -p net-air-iface --test fuzz_smoke
cargo test --locked -p net-web --test fuzz_smoke
cargo test --locked -p net-plugins --test fuzz_smoke
cargo test --locked -p net-config --test fuzz_smoke
cargo test --locked -p net-vpn --test fuzz_smoke
cargo test --locked -p net-sync --test fuzz_smoke
cargo test --locked -p net-update --test fuzz_smoke
cargo test --locked -p net-api --test fuzz_smoke
