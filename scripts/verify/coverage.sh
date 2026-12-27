#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Generate Linux code-coverage reports without enforcing a fixed threshold.
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if ! command -v cargo >/dev/null 2>&1; then
  echo "coverage: cargo is required" >&2
  exit 1
fi
if ! command -v cargo-llvm-cov >/dev/null 2>&1; then
  echo "coverage: cargo-llvm-cov is required; install with 'cargo install cargo-llvm-cov --locked'" >&2
  exit 1
fi

output_dir="${COVERAGE_OUTPUT_DIR:-target/coverage}"
mkdir -p "$output_dir"

select_args=("$@")
if (( ${#select_args[@]} == 0 )); then
  select_args=(--workspace)
fi

echo "coverage: running tests with instrumentation (${select_args[*]})"
if command -v cargo-nextest >/dev/null 2>&1; then
  cargo llvm-cov nextest --locked --no-fail-fast "${select_args[@]}" \
    --all-targets --all-features --profile ci --no-report
else
  echo "coverage: cargo-nextest not found; using cargo test" >&2
  cargo llvm-cov test --locked --no-fail-fast "${select_args[@]}" \
    --all-targets --all-features --no-report
fi

cargo llvm-cov report --lcov --output-path "$output_dir/lcov.info"
cargo llvm-cov report --html --output-dir "$output_dir/html"
cargo llvm-cov report --json --summary-only --output-path "$output_dir/summary.json"

python3 - "$output_dir/summary.json" "$output_dir/summary.txt" <<'PY'
import json
import pathlib
import sys

source = pathlib.Path(sys.argv[1])
target = pathlib.Path(sys.argv[2])
document = json.loads(source.read_text(encoding="utf-8"))
totals = document.get("data", [{}])[0].get("totals", {})
lines = []
for key in ("lines", "functions", "regions"):
    metric = totals.get(key, {})
    count = metric.get("count", 0)
    covered = metric.get("covered", 0)
    percent = metric.get("percent", 0.0)
    lines.append(f"{key}: {covered}/{count} ({percent:.2f}%)")
text = "\n".join(lines) + "\n"
target.write_text(text, encoding="utf-8")
print(text, end="")
PY

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
  {
    echo "## Code coverage (Linux)"
    echo
    echo '```text'
    cat "$output_dir/summary.txt"
    echo '```'
    echo
    echo "Artifacts: \`$output_dir\` (lcov.info, html, summary.json)"
  } >> "$GITHUB_STEP_SUMMARY"
fi

echo "coverage: reports written to $output_dir"
