#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Build the Tauri desktop shell against the shared shipped frontend bundle.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

target="${1:-}"
output_dir="${2:-target/desktop}"
source_date_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
export LC_ALL=C TZ=UTC CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH="$source_date_epoch"
export RUSTFLAGS="${RUSTFLAGS:-} -C debuginfo=0 --remap-path-prefix=${root}=/workspace"

if [[ ! -f crates/net-ui/web/dist/index.html ]]; then
  echo "error: missing shipped frontend bundle crates/net-ui/web/dist/index.html; run pnpm install --frozen-lockfile && pnpm run build in crates/net-ui/web" >&2
  exit 1
fi
manifest="crates/net-ui/src-tauri/Cargo.toml"
if [[ "${USE_CARGO_AUDITABLE:-0}" == "1" ]]; then
  if ! command -v cargo-auditable >/dev/null 2>&1; then
    echo "error: USE_CARGO_AUDITABLE=1 requires cargo-auditable" >&2
    exit 1
  fi
  args=(auditable build --locked --release --manifest-path "$manifest")
else
  args=(build --locked --release --manifest-path "$manifest")
fi
if [[ -n "$target" ]]; then
  args+=(--target "$target")
fi
case "$output_dir" in
  /*) desktop_target_dir="$output_dir" ;;
  *) desktop_target_dir="$root/$output_dir" ;;
esac
CARGO_TARGET_DIR="$desktop_target_dir" cargo "${args[@]}"
if [[ -n "$target" ]]; then
  echo "$desktop_target_dir/$target/release/quantlinks-desktop"
else
  echo "$desktop_target_dir/release/quantlinks-desktop"
fi
