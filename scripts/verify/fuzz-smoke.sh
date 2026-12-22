#!/usr/bin/env bash
# Stage 3: deterministic attack harnesses and fuzz-target smoke checks.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

cargo check --locked --manifest-path fuzz/Cargo.toml
RUSTFLAGS="${RUSTFLAGS:-} -C debug-assertions" cargo check --locked --release --manifest-path fuzz/Cargo.toml --bins
cargo test --locked -p net-transport-proto --test attack_harness
smoke_packages=(
  net-transport-proto
  net-blobs
  net-constrained
  net-dtn
  net-media
  net-overlay
  net-resolver
  net-air-iface
  net-web
  net-plugins
  net-config
  net-vpn
  net-sync
  net-update
  net-api
)
smoke_args=()
for package in "${smoke_packages[@]}"; do
  smoke_args+=(-p "$package")
done
if command -v cargo-nextest >/dev/null 2>&1; then
  cargo nextest run --locked --no-fail-fast "${smoke_args[@]}" --test fuzz_smoke
else
  cargo test --locked --no-fail-fast "${smoke_args[@]}" --test fuzz_smoke
fi
