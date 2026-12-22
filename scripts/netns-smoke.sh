#!/usr/bin/env bash
# Linux netns integration smoke with loss/latency profile (requires root).
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

if [[ "$(id -u)" -ne 0 ]]; then
  echo "error: netns-smoke.sh requires root (use sudo)" >&2
  exit 1
fi
if ! command -v ip >/dev/null 2>&1 || ! command -v tc >/dev/null 2>&1; then
  echo "error: iproute2 (ip, tc) is required" >&2
  exit 1
fi

ns_a=ql-io-a
ns_b=ql-io-b
tmpdir=""
cleanup() {
  ip netns del "$ns_a" 2>/dev/null || true
  ip netns del "$ns_b" 2>/dev/null || true
  if [[ -n "$tmpdir" ]]; then
    rm -rf -- "$tmpdir"
  fi
}
trap cleanup EXIT

cleanup
tmpdir="$(mktemp -d)"
ip netns add "$ns_a"
ip netns add "$ns_b"
ip link add veth-a netns "$ns_a" type veth peer name veth-b netns "$ns_b"
ip -n "$ns_a" link set lo up
ip -n "$ns_b" link set lo up
ip -n "$ns_a" addr add 10.99.0.1/24 dev veth-a
ip -n "$ns_b" addr add 10.99.0.2/24 dev veth-b
ip -n "$ns_a" link set veth-a up
ip -n "$ns_b" link set veth-b up
tc -n "$ns_a" qdisc add dev veth-a root netem delay 20ms loss 2%

cargo build --quiet --release -p net-transport-io --example netns_probe
bin="$PWD/target/release/examples/netns_probe"

ip netns exec "$ns_b" "$bin" server 10.99.0.2:9999 > "$tmpdir/server.log" 2>&1 &
server_pid=$!
for _ in $(seq 1 100); do
  if ip netns exec "$ns_a" python3 - <<'PY' >/dev/null 2>&1
import socket
with socket.create_connection(("10.99.0.2", 9999), timeout=0.1):
    pass
PY
  then
    break
  fi
  sleep 0.02
done
ip netns exec "$ns_a" "$bin" client 10.99.0.2:9999
wait "$server_pid"
cat "$tmpdir/server.log"
echo "netns-smoke: loss/latency profile transfer passed"
