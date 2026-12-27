#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 1: AddressSanitizer run across unsafe platform FFI crates on Linux.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

target="${SANITIZER_TARGET:-x86_64-unknown-linux-gnu}"
if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: sanitizer run requires Linux (current host $(uname -s))" >&2
  exit 1
fi
if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is required" >&2
  exit 1
fi
if [[ "${SANITIZER_SKIP_TOOLCHECK:-0}" != "1" ]]; then
  if ! rustup run nightly rustc --version >/dev/null 2>&1; then
    echo "error: nightly toolchain is required for -Zsanitizer=address" >&2
    exit 1
  fi
fi
installed_targets="$(rustup target list --installed --toolchain nightly)"
if ! grep -Fqx "${target}" <<< "$installed_targets"; then
  echo "error: nightly target ${target} is not installed" >&2
  exit 1
fi

export RUSTFLAGS="${RUSTFLAGS:-} -Zsanitizer=address"
export ASAN_OPTIONS="${ASAN_OPTIONS:-detect_leaks=0:abort_on_error=1}"
export LSAN_OPTIONS="${LSAN_OPTIONS:-detect_leaks=0}"

# Instrument the workspace and std for the unsafe platform crates plus the
# loopback/netns test surfaces that exercise their FFI boundaries.
cargo +nightly test --locked -Zbuild-std --target "$target" \
  -p quantlinks-net-transport-io -p quantlinks-net-vpn -p quantlinks-net-air-iface --lib --tests
