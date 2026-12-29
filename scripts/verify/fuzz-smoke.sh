#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 3: deterministic attack harnesses and fuzz-target smoke checks.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

cargo check --locked --manifest-path fuzz/Cargo.toml
RUSTFLAGS="${RUSTFLAGS:-} -C debug-assertions" cargo check --locked --release --manifest-path fuzz/Cargo.toml --bins
cargo test --locked -p quantlinks-net-transport-proto --test attack_harness
smoke_packages=(
  quantlinks-net-access
  quantlinks-net-transport-proto
  quantlinks-net-blobs
  quantlinks-net-constrained
  quantlinks-net-dtn
  quantlinks-net-media
  quantlinks-net-overlay
  quantlinks-net-resolver
  quantlinks-net-air-iface
  quantlinks-net-web
  quantlinks-net-plugins
  quantlinks-net-config
  quantlinks-net-vpn
  quantlinks-net-sync
  quantlinks-net-update
  quantlinks-net-api
  quantlinks-net-auth
  quantlinks-net-crypto
  quantlinks-net-policy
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
