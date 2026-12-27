#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Launch the real netd --web loopback server and run Playwright against it.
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

port="${QUANTLINKS_LIVE_E2E_PORT:-$(python3 - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
)}"
work="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-live-e2e.XXXXXX")"
artifacts_dir="${QUANTLINKS_LIVE_E2E_ARTIFACTS:-}"
pid=""
cleanup() {
  local rc=$?
  trap - EXIT
  if [[ "$rc" -ne 0 && -n "$artifacts_dir" && -f "$work/netd.log" ]]; then
    mkdir -p "$artifacts_dir" || true
    cp "$work/netd.log" "$artifacts_dir/live-e2e-netd.log" || true
  fi
  if [[ -n "$pid" ]]; then
    kill "$pid" >/dev/null 2>&1 || true
    wait "$pid" 2>/dev/null || true
  fi
  rm -rf "$work" || true
  exit "$rc"
}
trap cleanup EXIT

state="$work/state"
session="$work/session.json"
mkdir -p "$state"
"$netd" --role desktop --state-dir "$state" --socket "$work/live.sock" \
  --session-file "$session" --web --web-port "$port" > "$work/netd.log" 2>&1 &
pid="$!"
for _attempt in $(seq 1 100); do
  if [[ -s "$session" ]] && python3 - "$port" <<'PY' >/dev/null 2>&1
import sys, urllib.request
port = int(sys.argv[1])
with urllib.request.urlopen(f"http://127.0.0.1:{port}/", timeout=0.5) as response:
    sys.exit(0 if response.status == 200 else 1)
PY
  then
    break
  fi
  if ! kill -0 "$pid" >/dev/null 2>&1; then
    echo "error: netd --web exited before live E2E became ready" >&2
    cat "$work/netd.log" >&2
    exit 1
  fi
  sleep 0.02
done
if [[ ! -s "$session" ]]; then
  echo "error: netd session file was not written" >&2
  exit 1
fi
token="$(python3 - "$session" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    print(json.load(handle)["bearer_token"], end="")
PY
)"
if [[ -z "$token" ]]; then
  echo "error: missing launch token in netd session file" >&2
  exit 1
fi
api_ready=0
for _attempt in $(seq 1 100); do
  if python3 - "$port" "$token" <<'PY' >/dev/null 2>&1
import sys, urllib.request
port = int(sys.argv[1])
token = sys.argv[2]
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
    api_ready=1
    break
  fi
  if ! kill -0 "$pid" >/dev/null 2>&1; then
    echo "error: netd --web exited before its API became ready" >&2
    cat "$work/netd.log" >&2
    exit 1
  fi
  sleep 0.02
done
if [[ "$api_ready" != "1" ]]; then
  echo "error: netd --web API did not become ready" >&2
  cat "$work/netd.log" >&2
  exit 1
fi
(
  cd crates/net-ui/web
  QUANTLINKS_LIVE_URL="http://127.0.0.1:${port}" \
  QUANTLINKS_LIVE_TOKEN="$token" \
  QUANTLINKS_LIVE_ROLE="desktop" \
    pnpm exec playwright test --config playwright.live.config.ts tests/live-e2e.spec.ts
)
