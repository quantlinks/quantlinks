#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Launch two real netd --web loopback servers and run Playwright against the
# desktop node, including a cross-daemon browser workflow.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

netd="${NETD_BIN:-$root/target/debug/netd}"
if [[ ! -x "$netd" ]]; then
  cargo build --locked -p quantlinks-node-daemon --bin netd >/dev/null
fi
if [[ ! -f crates/net-ui/web/dist/index.html ]]; then
  echo "error: frontend bundle missing; run pnpm install --frozen-lockfile && pnpm run build in crates/net-ui/web" >&2
  exit 1
fi
if [[ ! -d crates/net-ui/web/node_modules ]]; then
  echo "error: node_modules missing; run pnpm install --frozen-lockfile in crates/net-ui/web" >&2
  exit 1
fi

free_port() {
  python3 - "$1" <<'PY'
import socket
import sys
kind = sys.argv[1]
sock = socket.socket(
    socket.AF_INET,
    socket.SOCK_STREAM if kind == "tcp" else socket.SOCK_DGRAM,
)
sock.bind(("127.0.0.1", 0))
print(sock.getsockname()[1])
sock.close()
PY
}

port="${QUANTLINKS_LIVE_E2E_PORT:-$(free_port tcp)}"
peer_web_port="${QUANTLINKS_LIVE_E2E_PEER_PORT:-$(free_port tcp)}"
if [[ "$peer_web_port" == "$port" ]]; then
  peer_web_port="$(free_port tcp)"
fi
udp_port_a="$(free_port udp)"
udp_port_b="$(free_port udp)"
while [[ "$udp_port_b" == "$udp_port_a" ]]; do
  udp_port_b="$(free_port udp)"
done

work="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-live-e2e.XXXXXX")"
artifacts_dir="${QUANTLINKS_LIVE_E2E_ARTIFACTS:-}"
state="$work/state"
session="$work/session.json"
peer_state="$work/peer-state"
peer_session="$work/peer-session.json"
pid=""
peer_pid=""
started_pid=""

cleanup() {
  local rc=$?
  trap - EXIT
  if [[ "$rc" -ne 0 && -n "$artifacts_dir" ]]; then
    mkdir -p "$artifacts_dir" || true
    for log in netd.log peer-netd.log; do
      if [[ -f "$work/$log" ]]; then
        cp "$work/$log" "$artifacts_dir/live-e2e-$log" || true
      fi
    done
  fi
  for node_pid in "$pid" "$peer_pid"; do
    if [[ -n "$node_pid" ]]; then
      kill "$node_pid" >/dev/null 2>&1 || true
      wait "$node_pid" 2>/dev/null || true
    fi
  done
  rm -rf "$work" || true
  exit "$rc"
}
trap cleanup EXIT

start_node() {
  local state_dir="$1"
  local socket_path="$2"
  local session_file="$3"
  local web_port="$4"
  local log_file="$5"
  "$netd" --role desktop --state-dir "$state_dir" --socket "$socket_path" \
    --session-file "$session_file" --web --web-port "$web_port" > "$log_file" 2>&1 &
  started_pid="$!"
}

stop_node() {
  local node_pid="$1"
  if [[ -n "$node_pid" ]]; then
    kill "$node_pid" >/dev/null 2>&1 || true
    wait "$node_pid" 2>/dev/null || true
  fi
}

session_token() {
  python3 - "$1" <<'PY'
import json
import sys
with open(sys.argv[1], encoding="utf-8") as handle:
    print(json.load(handle)["bearer_token"], end="")
PY
}

wait_web_ready() {
  local web_port="$1"
  local session_file="$2"
  local label="$3"
  local log_file="$4"
  for _attempt in $(seq 1 200); do
    if [[ -s "$session_file" ]] && python3 - "$web_port" "$session_file" <<'PY' >/dev/null 2>&1
import json
import sys
import urllib.request
port = int(sys.argv[1])
with open(sys.argv[2], encoding="utf-8") as handle:
    token = json.load(handle)["bearer_token"]
for method in ("status", "diagnostics"):
    req = urllib.request.Request(
        f"http://127.0.0.1:{port}/api/{method}",
        data=b"{}",
        method="POST",
        headers={
            "Origin": f"http://127.0.0.1:{port}",
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
        },
    )
    with urllib.request.urlopen(req, timeout=10.0) as response:
        if response.status != 200:
            sys.exit(1)
sys.exit(0)
PY
    then
      return 0
    fi
    if [[ -n "$log_file" && -f "$log_file" ]] && ! kill -0 "$started_pid" >/dev/null 2>&1; then
      echo "error: $label exited before its API became ready" >&2
      cat "$log_file" >&2
      exit 1
    fi
    sleep 0.02
  done
  echo "error: $label API did not become ready" >&2
  if [[ -n "$log_file" && -f "$log_file" ]]; then
    cat "$log_file" >&2
  fi
  exit 1
}

api_status() {
  local web_port="$1"
  local token="$2"
  python3 - "$web_port" "$token" <<'PY'
import json
import sys
import urllib.request
port = int(sys.argv[1])
token = sys.argv[2]
req = urllib.request.Request(
    f"http://127.0.0.1:{port}/api/status",
    data=b"{}",
    method="POST",
    headers={
        "Origin": f"http://127.0.0.1:{port}",
        "Authorization": f"Bearer {token}",
        "Content-Type": "application/json",
    },
)
with urllib.request.urlopen(req, timeout=10.0) as response:
    payload = json.load(response)
if not payload.get("ok"):
    raise SystemExit(payload.get("error", "status failed"))
print(json.dumps(payload["result"], separators=(",", ":")))
PY
}

endpoint_for() {
  python3 -c 'import json,sys; print(json.load(sys.stdin)["local_endpoint_hex"])'
}

mkdir -p "$state" "$peer_state"
cat > "$state/config.toml" <<EOF
[node]
display_name = "live-desktop"

[messaging]
udp_bind = "127.0.0.1:${udp_port_a}"
poll_interval_ms = 10
EOF
cat > "$peer_state/config.toml" <<EOF
[node]
display_name = "live-peer"

[messaging]
udp_bind = "127.0.0.1:${udp_port_b}"
poll_interval_ms = 10
EOF

# Bootstrap both identities so each node can be configured with the other's
# endpoint and UDP port before the real session starts.
start_node "$state" "$work/live.sock" "$session" "$port" "$work/netd-bootstrap.log"
pid="$started_pid"
wait_web_ready "$port" "$session" "desktop bootstrap" "$work/netd-bootstrap.log"
bootstrap_token="$(session_token "$session")"
endpoint_a="$(api_status "$port" "$bootstrap_token" | endpoint_for)"
stop_node "$pid"
pid=""
rm -f "$session"

start_node "$peer_state" "$work/peer.sock" "$peer_session" "$peer_web_port" "$work/peer-netd-bootstrap.log"
peer_pid="$started_pid"
wait_web_ready "$peer_web_port" "$peer_session" "peer bootstrap" "$work/peer-netd-bootstrap.log"
bootstrap_peer_token="$(session_token "$peer_session")"
endpoint_b="$(api_status "$peer_web_port" "$bootstrap_peer_token" | endpoint_for)"
stop_node "$peer_pid"
peer_pid=""
rm -f "$peer_session"

if [[ ! "$endpoint_a" =~ ^[0-9a-f]{32}$ || ! "$endpoint_b" =~ ^[0-9a-f]{32}$ ]]; then
  echo "error: node identities were not established during bootstrap" >&2
  exit 1
fi

cat > "$state/config.toml" <<EOF
[node]
display_name = "live-desktop"

[messaging]
udp_bind = "127.0.0.1:${udp_port_a}"
poll_interval_ms = 10
udp_peers = ["127.0.0.1:${udp_port_b}"]
udp_peer_ids = ["${endpoint_b}"]
EOF
cat > "$peer_state/config.toml" <<EOF
[node]
display_name = "live-peer"

[messaging]
udp_bind = "127.0.0.1:${udp_port_b}"
poll_interval_ms = 10
udp_peers = ["127.0.0.1:${udp_port_a}"]
udp_peer_ids = ["${endpoint_a}"]
EOF

: > "$work/peer-netd.log"
start_node "$peer_state" "$work/peer.sock" "$peer_session" "$peer_web_port" "$work/peer-netd.log"
peer_pid="$started_pid"
wait_web_ready "$peer_web_port" "$peer_session" "live peer" "$work/peer-netd.log"
peer_token="$(session_token "$peer_session")"

: > "$work/netd.log"
start_node "$state" "$work/live.sock" "$session" "$port" "$work/netd.log"
pid="$started_pid"
wait_web_ready "$port" "$session" "live desktop" "$work/netd.log"
token="$(session_token "$session")"

if [[ -z "$token" || -z "$peer_token" ]]; then
  echo "error: missing launch token in netd session file" >&2
  exit 1
fi

python3 - "$port" "$token" "$endpoint_b" <<'PY'
import json
import sys
import time
import urllib.request
port = int(sys.argv[1])
token = sys.argv[2]
peer = sys.argv[3]
deadline = time.time() + 30
last = ""
while time.time() < deadline:
    try:
        req = urllib.request.Request(
            f"http://127.0.0.1:{port}/api/workflow_call",
            data=json.dumps({
                "operation": "system.status",
                "args": {},
                "payload_hex": "",
                "idempotency_key": "live-e2e-peer-status",
            }).encode(),
            method="POST",
            headers={
                "Origin": f"http://127.0.0.1:{port}",
                "Authorization": f"Bearer {token}",
                "Content-Type": "application/json",
            },
        )
        with urllib.request.urlopen(req, timeout=5.0) as response:
            payload = json.load(response)
        last = json.dumps(payload)
        if payload.get("ok"):
            peers = payload["result"]["result"].get("peers", [])
            if any(item.get("peer") == peer and item.get("state") == "online" for item in peers):
                sys.exit(0)
    except Exception as error:
        last = str(error)
    time.sleep(0.1)
print(f"error: desktop daemon did not see peer {peer} online; last={last}", file=sys.stderr)
sys.exit(1)
PY

python3 - "$peer_web_port" "$peer_token" "$endpoint_a" <<'PY'
import json
import sys
import urllib.request
port = int(sys.argv[1])
token = sys.argv[2]
endpoint = sys.argv[3]
req = urllib.request.Request(
    f"http://127.0.0.1:{port}/api/workflow_call",
    data=json.dumps({
        "operation": "contacts.add",
        "args": {"endpoint": endpoint, "petname": "Desktop"},
        "payload_hex": "",
        "idempotency_key": "live-e2e-peer-contact",
    }).encode(),
    method="POST",
    headers={
        "Origin": f"http://127.0.0.1:{port}",
        "Authorization": f"Bearer {token}",
        "Content-Type": "application/json",
    },
)
with urllib.request.urlopen(req, timeout=10.0) as response:
    payload = json.load(response)
if not payload.get("ok"):
    raise SystemExit(payload.get("error", "peer contact setup failed"))
PY

(
  cd crates/net-ui/web
  QUANTLINKS_LIVE_URL="http://127.0.0.1:${port}" \
  QUANTLINKS_LIVE_TOKEN="$token" \
  QUANTLINKS_LIVE_ROLE="desktop" \
  QUANTLINKS_LIVE_PEER_URL="http://127.0.0.1:${peer_web_port}" \
  QUANTLINKS_LIVE_PEER_TOKEN="$peer_token" \
  QUANTLINKS_LIVE_PEER_ENDPOINT="$endpoint_b" \
  QUANTLINKS_LIVE_ENDPOINT="$endpoint_a" \
    pnpm exec playwright test --config playwright.live.config.ts tests/live-e2e.spec.ts
)
