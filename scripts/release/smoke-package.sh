#!/usr/bin/env bash
# Smoke-test staged packages without requiring network access or privileges.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: scripts/release/smoke-package.sh <dist-dir>" >&2
  exit 2
fi

dist="$1"
binary_dir="$dist/bin"
for binary in netd netctl net-release; do
  if [[ ! -x "$binary_dir/$binary" ]]; then
    echo "error: missing executable $binary_dir/$binary" >&2
    exit 1
  fi
done
"$binary_dir/netd" --help >/dev/null
"$binary_dir/netctl" help >/dev/null
"$binary_dir/net-release" --help >/dev/null
help_text="$("$binary_dir/netctl" help)"
if [[ "$help_text" != *"Usage:"* ]]; then
  echo "error: netctl help output missing usage" >&2
  exit 1
fi
if command -v readelf >/dev/null 2>&1; then
  sections="$(readelf -S "$binary_dir/netd")"
  if [[ "$sections" != *"dep-v0"* ]]; then
    echo "error: netd lacks cargo-auditable .dep-v0 metadata section" >&2
    exit 1
  fi
fi
echo "package smoke test passed for $dist"
