#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 5: Linux network-namespace dual-envelope benchmarks and GSO/GRO/
# multi-flow smoke, with artifacts for the CI performance dashboard.
# Cargo builds run as the invoking user; sudo is used only for ip/tc netns.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

priv() {
  if [[ "$(id -u)" -eq 0 ]]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo -n -- "$@"
  else
    echo "error: $* requires root or sudo" >&2
    exit 1
  fi
}

out_dir="${BENCH_OUT_DIR:-target/benchmarks}"
direct_min="${BENCH_MIN_MBPS_DIRECT:-0}"
lossy_min="${BENCH_MIN_MBPS_LOSSY:-0}"

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: bench-netns.sh requires Linux" >&2
  exit 1
fi
for tool in ip tc iperf3 python3 cargo; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "error: $tool is required for netns benchmarks" >&2
    exit 1
  fi
done

rm -rf "$out_dir"
mkdir -p "$out_dir"

# Deterministic regression checks for wire budgets, sharding, and offload
# capability fallback run in the same job as the hardware benchmark.
cargo run --quiet --locked -p quantlinks-net-envelope --bin check-wire-budgets | tee "$out_dir/wire-budgets.log"
cargo test --locked -p quantlinks-net-transport-io --test phase6 | tee "$out_dir/phase6-offload-shard.log"
cargo build --locked --release -p quantlinks-net-transport-io --example netns_probe --example throughput_smoke
probe="$PWD/target/release/examples/netns_probe"
throughput="$PWD/target/release/examples/throughput_smoke"
"$throughput" | tee "$out_dir/throughput-smoke.log"

ns_a=ql-bench-a
ns_b=ql-bench-b
cleanup() {
  priv ip netns del "$ns_a" 2>/dev/null || true
  priv ip netns del "$ns_b" 2>/dev/null || true
}
trap cleanup EXIT
cleanup
priv ip netns add "$ns_a"
priv ip netns add "$ns_b"
priv ip link add veth-a netns "$ns_a" type veth peer name veth-b netns "$ns_b"
priv ip -n "$ns_a" link set lo up
priv ip -n "$ns_b" link set lo up
priv ip -n "$ns_a" addr add 10.98.0.1/24 dev veth-a
priv ip -n "$ns_b" addr add 10.98.0.2/24 dev veth-b
priv ip -n "$ns_a" link set veth-a up
priv ip -n "$ns_b" link set veth-b up

wait_for_listener() {
  local proto="$1" netns="$2" port="$3"
  local hex_port
  printf -v hex_port '%04X' "$port"
  local deadline=$((SECONDS + 15))
  while (( SECONDS < deadline )); do
    local table
    for table in "$proto" "${proto}6"; do
      if priv ip netns exec "$netns" grep -qiE ":${hex_port}[[:space:]]" "/proc/net/$table" 2>/dev/null; then
        return 0
      fi
    done
    sleep 0.05
  done
  echo "bench-netns: $proto service on port $port did not become ready" >&2
  return 1
}

run_profile() {
  local profile="$1"
  local iperf_extra="$2"
  local min_mbps="$3"
  priv tc -n "$ns_a" qdisc del dev veth-a root 2>/dev/null || true
  priv tc -n "$ns_b" qdisc del dev veth-b root 2>/dev/null || true
  if [[ "$profile" == "lossy-100mbit-200ms" ]]; then
    priv tc -n "$ns_a" qdisc add dev veth-a root netem rate 100mbit delay 200ms loss 0.1%
  fi

  priv ip netns exec "$ns_b" "$probe" server 10.98.0.2:9999 \
    > "$out_dir/${profile}-netns-probe-server.log" 2>&1 &
  local probe_pid=$!
  wait_for_listener udp "$ns_b" 9999
  priv ip netns exec "$ns_a" "$probe" client 10.98.0.2:9999 \
    > "$out_dir/${profile}-netns-probe-client.log" 2>&1
  wait "$probe_pid"

  # shellcheck disable=SC2086
  priv ip netns exec "$ns_b" iperf3 -s -1 > "$out_dir/${profile}-iperf3-server.log" 2>&1 &
  local iperf_pid=$!
  wait_for_listener tcp "$ns_b" 5201
  # shellcheck disable=SC2086
  priv ip netns exec "$ns_a" iperf3 -c 10.98.0.2 -t 2 -P 4 $iperf_extra -J \
    > "$out_dir/${profile}-iperf3.json"
  wait "$iperf_pid"

  python3 scripts/verify/summarize-benchmarks.py \
    --artifact-dir "$out_dir" --profile "$profile" --min-mbps "$min_mbps"
}

run_profile "direct" "" "$direct_min"
run_profile "lossy-100mbit-200ms" "-u -b 50M" "$lossy_min"

python3 scripts/verify/summarize-benchmarks.py \
  --artifact-dir "$out_dir" --write-dashboard --commit "${GITHUB_SHA:-local}"
echo "bench-netns: artifacts written to $out_dir"
