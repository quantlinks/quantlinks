#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Scheduled advisory/licence/ban review with pinned-upstream check, policy
# gate, and optional artifact diff against a previous baseline.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

out="${SUPPLY_CHAIN_OUT_DIR:-target/supply-chain}"
mkdir -p "$out"
python3 scripts/verify/check-upstream-pins.py --output "$out/upstream-pins.json"
python3 scripts/verify/cargo-policy.py > "$out/cargo-policy.txt"
python3 scripts/verify/check-lockfiles.py > "$out/lockfiles.txt"
python3 scripts/verify/check-release-signing.py > "$out/release-signing.txt"
python3 scripts/verify/upstream-upgrade-plan.py --pins docs/supply-chain-pins.json --output "$out/upgrade-plan.md"

if command -v cargo-deny >/dev/null 2>&1; then
  cargo deny check advisories bans licenses sources > "$out/cargo-deny.txt" 2>&1
else
  echo "error: cargo-deny is required for supply-chain review" >&2
  exit 1
fi
if command -v osv-scanner >/dev/null 2>&1; then
  ./scripts/verify/check-osv.sh > "$out/osv-scanner.txt" 2>&1 || {
    cat "$out/osv-scanner.txt"
    exit 1
  }
else
  echo "error: osv-scanner is required for supply-chain review" >&2
  exit 1
fi
baseline="${SUPPLY_CHAIN_BASELINE:-}"
if [[ -n "$baseline" && ! -f "$baseline" ]]; then
  echo "supply-chain-review: baseline artifact not found ($baseline); recording undiffed output"
  baseline=""
fi
python3 scripts/verify/supply-chain-diff.py \
  --current "$out/cargo-deny.txt" \
  ${baseline:+--baseline "$baseline"} \
  --output "$out/advisory-license-ban.diff"
echo "supply-chain-review: artifacts written to $out (advisories, licences, bans, sources, pins, lockfiles)"
