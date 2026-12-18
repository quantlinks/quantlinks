#!/usr/bin/env bash
# Stage 3 scheduled long fuzzing with retained corpus artifacts.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

seconds="${FUZZ_SECONDS:-120}"
targets="${FUZZ_TARGETS:-mutate_transport mutate_quic_packets mutate_udp_datagrams decode_auth_objects decode_blob_manifest decode_merkle_proof decode_parcel_frame}"

if ! command -v cargo >/dev/null 2>&1; then
  echo "error: cargo is required" >&2
  exit 1
fi
if ! cargo +nightly fuzz --help >/dev/null 2>&1; then
  echo "error: cargo-fuzz and nightly Rust are required for long fuzz runs" >&2
  exit 1
fi
mkdir -p fuzz/corpus fuzz/artifacts
for target in $targets; do
  echo "fuzz-long: running ${target} for ${seconds}s"
  cargo +nightly fuzz run "$target" -- -max_total_time="$seconds" -timeout=5
done
