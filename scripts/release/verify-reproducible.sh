#!/usr/bin/env bash
# Verify reproducible release builds by building twice with deterministic inputs.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

packages="${REPRO_PACKAGES:-netctl net-release node-daemon}"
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
  CARGO_TARGET_DIR="$root/$target_dir" RUSTFLAGS="${RUSTFLAGS:-} ${base_rustflags}" \
    cargo "${args[@]}" > "$log" 2>&1
}

echo "reproducibility: building $packages twice (SOURCE_DATE_EPOCH=$source_date_epoch)"
build_once "$repo_a" /tmp/quantlinks-repro-a.log
build_once "$repo_b" /tmp/quantlinks-repro-b.log

status=0
compare_file() {
  local relative="$1"
  local left="$root/$repo_a/release/$relative"
  local right="$root/$repo_b/release/$relative"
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

for binary in netd netctl net-release; do
  if [[ -f "$root/$repo_a/release/$binary" || -f "$root/$repo_b/release/$binary" ]]; then
    compare_file "$binary"
  fi
done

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
