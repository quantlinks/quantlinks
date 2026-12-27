#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Linux netns integration smoke with loss/latency profile. Cargo runs as the
# invoking user; sudo is used only for ip/tc network-namespace commands.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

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

if ! command -v ip >/dev/null 2>&1 || ! command -v tc >/dev/null 2>&1; then
  echo "error: iproute2 (ip, tc) is required" >&2
  exit 1
fi

ns_a=ql-io-a
ns_b=ql-io-b
tmpdir=""
cleanup() {
  priv ip netns del "$ns_a" 2>/dev/null || true
  priv ip netns del "$ns_b" 2>/dev/null || true
  if [[ -n "$tmpdir" ]]; then
    rm -rf -- "$tmpdir"
  fi
}
trap cleanup EXIT

cleanup
tmpdir="$(mktemp -d)"
priv ip netns add "$ns_a"
priv ip netns add "$ns_b"
priv ip link add veth-a netns "$ns_a" type veth peer name veth-b netns "$ns_b"
priv ip -n "$ns_a" link set lo up
priv ip -n "$ns_b" link set lo up
priv ip -n "$ns_a" addr add 10.99.0.1/24 dev veth-a
priv ip -n "$ns_b" addr add 10.99.0.2/24 dev veth-b
priv ip -n "$ns_a" link set veth-a up
priv ip -n "$ns_b" link set veth-b up
priv tc -n "$ns_a" qdisc add dev veth-a root netem delay 20ms loss 2%

cargo build --quiet --release -p quantlinks-net-transport-io --example netns_probe
bin="$PWD/target/release/examples/netns_probe"

priv ip netns exec "$ns_b" "$bin" server 10.99.0.2:9999 > "$tmpdir/server.log" 2>&1 &
server_pid=$!
wait_for_udp_listener() {
  local netns="$1" port="$2"
  local hex_port
  printf -v hex_port '%04X' "$port"
  local deadline=$((SECONDS + 15))
  while (( SECONDS < deadline )); do
    if ! kill -0 "$server_pid" 2>/dev/null; then
      echo "error: netns_probe server exited before listening" >&2
      return 1
    fi
    if priv ip netns exec "$netns" grep -qiE ":${hex_port}[[:space:]]" /proc/net/udp 2>/dev/null; then
      return 0
    fi
    sleep 0.05
  done
  echo "error: netns_probe UDP server on port $port did not become ready" >&2
  return 1
}
wait_for_udp_listener "$ns_b" 9999
priv ip netns exec "$ns_a" "$bin" client 10.99.0.2:9999
wait "$server_pid"
cat "$tmpdir/server.log"
echo "netns-smoke: loss/latency profile transfer passed"
