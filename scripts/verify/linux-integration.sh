#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Privileged Linux integration lane: netns/veth loss-latency transfer, live
# loopback QUIC/TLS, resolver wiring, and TUN device checks where available.
# Cargo builds and tests run as the invoking user; sudo is used only for
# ip/netns commands so Swatinem/rust-cache never sees root-owned target files.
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

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: linux-integration.sh requires Linux" >&2
  exit 1
fi
for tool in ip tc python3 cargo setpriv; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "error: $tool is required for Linux privileged integration" >&2
    exit 1
  fi
done

access_ns=ql-access-peer
cleanup_access() {
  priv ip netns del "$access_ns" 2>/dev/null || true
}
trap cleanup_access EXIT

echo "linux-integration: running netns loss/latency transfer smoke"
priv ip netns list >/dev/null
./scripts/netns-smoke.sh

echo "linux-integration: live loopback QUIC/TLS and DoQ/resolver integration tests"
cargo test --locked -p quantlinks-net-transport-io --test phase26_live_transport
cargo test --locked -p quantlinks-net-resolver --test phase26_dns_wire
cargo test --locked -p quantlinks-net-transport-io --test phase26_doq

if [[ ! -c /dev/net/tun ]]; then
  echo "error: /dev/net/tun is unavailable; privileged Linux TUN lane must fail" >&2
  exit 1
fi
echo "linux-integration: /dev/net/tun present; running TUN compatibility and real packet tests"
cargo test --locked -p quantlinks-net-vpn --test phase26_wintun_wiring
cargo test --locked -p quantlinks-net-vpn --test tun_helper
tun_bin="$(cargo test --locked --quiet -p quantlinks-net-vpn --test real_tun --no-run --message-format=json |
  python3 -c 'import json,sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("executable") and m["target"]["name"] == "real_tun":
        print(m["executable"])')"
[[ -x "$tun_bin" ]] || { echo "error: real_tun test binary not found" >&2; exit 1; }
tun_output="$(priv "$tun_bin" --ignored --nocapture)" || { echo "$tun_output" >&2; exit 1; }
echo "$tun_output"
grep -q "1 passed" <<<"$tun_output" || { echo "error: real TUN packet test did not pass" >&2; exit 1; }

echo "linux-integration: remote access across isolated network namespaces"
access_bin="$(cargo test --locked --quiet -p quantlinks-node-daemon --test access_live --no-run --message-format=json |
  python3 -c 'import json,sys
for line in sys.stdin:
    m = json.loads(line)
    if m.get("executable") and m["target"]["name"] == "access_live":
        print(m["executable"])')"
[[ -x "$access_bin" ]] || { echo "error: access_live test binary not found" >&2; exit 1; }
cleanup_access
priv ip netns add "$access_ns"
priv ip link add ql-acc-host type veth peer name ql-acc-peer netns "$access_ns"
priv ip -n "$access_ns" link set lo up
priv ip addr add 10.98.0.1/24 dev ql-acc-host
priv ip -n "$access_ns" addr add 10.98.0.2/24 dev ql-acc-peer
priv ip link set ql-acc-host up
priv ip -n "$access_ns" link set ql-acc-peer up
priv tc -n "$access_ns" qdisc add dev ql-acc-peer root netem delay 5ms
enter="ip netns exec $access_ns"
if [[ "$(id -u)" -ne 0 ]]; then
  enter="sudo -n -- $enter setpriv --reuid=$(id -u) --regid=$(id -g) --init-groups"
fi
live_output="$(QL_ACCESS_NETNS_HOST=10.98.0.1 QL_ACCESS_NETNS_ENTER="$enter" \
  "$access_bin" --exact transport::a_separate_client_process_pairs_transfers_and_is_revoked)" || {
  echo "$live_output" >&2
  exit 1
}
grep -q "1 passed" <<<"$live_output" || { echo "$live_output" >&2; exit 1; }
cleanup_access

echo "linux-integration: privileged netns/TUN/resolver lane passed"
