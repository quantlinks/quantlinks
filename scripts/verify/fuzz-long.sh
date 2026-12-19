#!/usr/bin/env bash
# Stage 3 scheduled long fuzzing with retained corpus artifacts.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

seconds="${FUZZ_SECONDS:-120}"
targets="${FUZZ_TARGETS:-mutate_transport mutate_quic_packets mutate_udp_datagrams decode_vpn_packets decode_sync_objects decode_update_objects decode_api_frames decode_air_framing decode_auth_objects decode_web_objects decode_plugin_inputs}"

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
