#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 3 scheduled long fuzzing with retained corpus artifacts.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

seconds="${FUZZ_SECONDS:-120}"
if [[ -n "${FUZZ_TARGETS:-}" ]]; then
  targets="$FUZZ_TARGETS"
else
  targets="$(python3 -c '
import pathlib, tomllib
bins = tomllib.loads(pathlib.Path("fuzz/Cargo.toml").read_text(encoding="utf-8")).get("bin", [])
print(" ".join(item["name"] for item in bins))
')"
fi

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is required" >&2
  exit 1
fi
if ! cargo +nightly fuzz --help >/dev/null 2>&1; then
  echo "error: cargo-fuzz and nightly Rust are required for long fuzz runs" >&2
  exit 1
fi
mkdir -p fuzz/corpus fuzz/artifacts
python3 scripts/verify/seed-fuzz-corpus.py --out fuzz/corpus
for target in $targets; do
  echo "fuzz-long: running ${target} for ${seconds}s"
  cargo +nightly fuzz run "$target" -- -max_total_time="$seconds" -timeout=5
done
