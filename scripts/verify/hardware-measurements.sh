#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Optional hardware-in-the-loop and ML-DSA-87 timing / energy measurement
# harness. Never enforces wall-clock thresholds in default CI; set
# QUANTLINKS_HARDWARE=1 on the named target hardware to collect evidence.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

out="${HARDWARE_OUT_DIR:-target/hardware}"
rm -rf "$out"
mkdir -p "$out"

python3 scripts/verify/hardware_report.py --output "$out/metadata.json"
if [[ "${QUANTLINKS_HARDWARE:-0}" != "1" ]]; then
  echo "hardware-measurements: metadata-only run (set QUANTLINKS_HARDWARE=1 on target hardware to execute serial/BLE and timing runs)"
  python3 scripts/verify/hardware_report.py --check --output "$out/metadata.json"
  exit 0
fi

echo "hardware-measurements: running ML-DSA-87 timing and energy-per-byte harnesses"
cargo run --quiet --locked -p quantlinks-net-crypto --example ml_dsa_timing -- "$out/ml_dsa_timing.json"
cargo run --quiet --locked -p quantlinks-net-release --example energy_harness -- "$out/energy_per_byte.json"

if [[ -n "${QUANTLINKS_SERIAL_DEVICE:-}" || -n "${QUANTLINKS_BLE_DEVICE:-}" ]]; then
  echo "hardware-measurements: running feature-gated hardware-in-loop serial/BLE test"
  cargo test --locked -p quantlinks-net-release --test phase29_hardware_loop -- --nocapture
else
  echo "hardware-measurements: no serial/BLE device configured; hardware-in-loop attachment skipped"
fi

python3 scripts/verify/hardware_report.py --check --output "$out/metadata.json"
echo "hardware-measurements: author-run evidence written to $out (threshold_enforced=false)"
