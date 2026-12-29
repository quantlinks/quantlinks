#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Verify reproducible release builds by building twice with deterministic inputs.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

packages="${REPRO_PACKAGES:-quantlinks-netctl quantlinks-accessctl quantlinks-net-release quantlinks-node-daemon quantlinks-net-obs quantlinks-net-telemetry-collector quantlinks-net-policy}"
include_desktop="${REPRO_INCLUDE_DESKTOP:-1}"
source_date_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
repo_a="${CARGO_TARGET_DIR:-target}/repro/a"
repo_b="${CARGO_TARGET_DIR:-target}/repro/b"
export LC_ALL=C TZ=UTC CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH="$source_date_epoch"

base_rustflags="-C debuginfo=0 --remap-path-prefix=${root}=/workspace"

build_once() {
  local target_dir="$1"
  local log="$2"
  local -a args=(build --locked --release)
  local package
  for package in $packages; do
    args+=(-p "$package")
  done
  if ! CARGO_TARGET_DIR="$root/$target_dir" RUSTFLAGS="${RUSTFLAGS:-} ${base_rustflags}" \
    cargo "${args[@]}" > "$log" 2>&1; then
    cat "$log" >&2
    return 1
  fi
}

if [[ "$include_desktop" == "1" && ! -f crates/net-ui/web/dist/index.html ]]; then
  echo "error: desktop reproducibility requires crates/net-ui/web/dist/index.html; build the frontend first (cd crates/net-ui/web && pnpm install --frozen-lockfile && pnpm run build)" >&2
  exit 1
fi

echo "reproducibility: building $packages twice (SOURCE_DATE_EPOCH=$source_date_epoch)"
build_once "$repo_a" /tmp/quantlinks-repro-a.log
build_once "$repo_b" /tmp/quantlinks-repro-b.log
if [[ "$include_desktop" == "1" ]]; then
  if ! CARGO_TARGET_DIR="$root/${repo_a}/desktop-cargo" RUSTFLAGS="${RUSTFLAGS:-} ${base_rustflags}" \
    scripts/release/build-desktop.sh "" "$repo_a/desktop" > /tmp/quantlinks-repro-desktop-a.log 2>&1; then
    cat /tmp/quantlinks-repro-desktop-a.log >&2
    exit 1
  fi
  if ! CARGO_TARGET_DIR="$root/${repo_b}/desktop-cargo" RUSTFLAGS="${RUSTFLAGS:-} ${base_rustflags}" \
    scripts/release/build-desktop.sh "" "$repo_b/desktop" > /tmp/quantlinks-repro-desktop-b.log 2>&1; then
    cat /tmp/quantlinks-repro-desktop-b.log >&2
    exit 1
  fi
fi

status=0
compare_file() {
  local relative="$1"
  local left="$root/$2/$relative"
  local right="$root/$3/$relative"
  if [[ ! -f "$left" || ! -f "$right" ]]; then
    echo "reproducibility: missing $relative in one build" >&2
    status=1
    return
  fi
  local left_hash right_hash
  if command -v sha384sum >/dev/null 2>&1; then
    left_hash="$(sha384sum "$left" | awk '{print $1}')"
    right_hash="$(sha384sum "$right" | awk '{print $1}')"
  else
    left_hash="$(shasum -a 384 "$left" | awk '{print $1}')"
    right_hash="$(shasum -a 384 "$right" | awk '{print $1}')"
  fi
  if [[ "$left_hash" != "$right_hash" ]]; then
    echo "reproducibility: mismatch for $relative: $left_hash != $right_hash" >&2
    status=1
  else
    echo "reproducibility: $relative sha384=$left_hash"
  fi
}

for binary in netd netctl quantlinks-access net-release quantlinks-transport quantlinks-relay \
  quantlinks-gateway quantlinks-bootstrap quantlinks-propagation quantlinks-identity \
  quantlinks-update-server quantlinks-telemetry-collector quantlinks-telemetry-ingest quantlinks-policy-sign; do
  if [[ -f "$root/$repo_a/release/$binary" || -f "$root/$repo_b/release/$binary" ]]; then
    compare_file "release/$binary" "$repo_a" "$repo_b"
  fi
done
if [[ "$include_desktop" == "1" ]]; then
  compare_file "desktop/release/quantlinks-desktop" "$repo_a" "$repo_b"
fi

# The frontend bundle is embedded into net-ui; verify its files are unchanged.
if git rev-parse --is-inside-work-tree >/dev/null 2>&1; then
  if [[ -n "$(git status --porcelain -- crates/net-ui/web/dist)" ]]; then
    echo "reproducibility: frontend bundle changed during verification" >&2
    status=1
  fi
fi
if [[ "$status" -ne 0 ]]; then
  echo "reproducibility verification FAILED" >&2
  exit 1
fi
echo "reproducibility verification passed"
