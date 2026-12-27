#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Self-contained two-node walkthrough: start two local nodes, send one message,
# hand the transport frame to the second node, and print the delivered record.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

exe_suffix=""
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) exe_suffix=".exe" ;;
esac

target_dir="${CARGO_TARGET_DIR:-$root/target}"
default_dist="${QUANTLINKS_DIST_DIR:-$root/dist/linux/bin}"

resolve_binary() {
  local override="$1"
  local name="$2"
  if [[ -n "$override" ]]; then
    printf '%s' "$override"
    return 0
  fi
  if command -v "$name" >/dev/null 2>&1; then
    command -v "$name"
    return 0
  fi
  for candidate in \
    "$default_dist/$name$exe_suffix" \
    "$root/dist/bin/$name$exe_suffix" \
    "$target_dir/release/$name$exe_suffix" \
    "$target_dir/debug/$name$exe_suffix"; do
    if [[ -x "$candidate" ]]; then
      printf '%s' "$candidate"
      return 0
    fi
  done
  return 1
}

netd_bin="$(resolve_binary "${NETD_BIN:-}" netd || true)"
netctl_bin="$(resolve_binary "${NETCTL_BIN:-}" netctl || true)"

missing=0
for binary in "$netd_bin" "$netctl_bin"; do
  if [[ -z "$binary" || ! -x "$binary" ]]; then
    echo "error: missing ${binary:-netd/netctl} binary" >&2
    missing=1
  fi
done
if [[ "$missing" == "1" ]]; then
  echo "error: install a release package or build production artifacts with packaging/*/build-release.*; set NETD_BIN and NETCTL_BIN to use an unpacked archive" >&2
  exit 1
fi

if command -v python3 >/dev/null 2>&1; then
  python_bin="python3"
elif command -v python >/dev/null 2>&1; then
  python_bin="python"
else
  echo "error: python3 or python is required for the demo script" >&2
  exit 1
fi

work="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-demo.XXXXXX")"
pids=()

cleanup() {
  for pid in "${pids[@]:-}"; do
    if [[ -n "$pid" ]]; then
      kill "$pid" >/dev/null 2>&1 || true
      wait "$pid" 2>/dev/null || true
    fi
  done
  rm -rf "$work"
}
trap cleanup EXIT

mkdir -p "$work/alpha" "$work/beta"
printf '[node]\ndisplay_name = "alpha"\n' > "$work/alpha/config.toml"
printf '[node]\ndisplay_name = "beta"\n' > "$work/beta/config.toml"

"$netd_bin" --role desktop --state-dir "$work/alpha" > "$work/alpha.log" 2>&1 &
pids+=("$!")
"$netd_bin" --role desktop --state-dir "$work/beta" > "$work/beta.log" 2>&1 &
pids+=("$!")

wait_ready() {
  local peer="$1"
  local state="$work/$peer"
  local session="$state/netd-session.json"
  local deadline=$((SECONDS + 30))
  while (( SECONDS < deadline )); do
    if [[ -s "$session" ]] && "$netctl_bin" --state-dir "$state" --role desktop \
      status --json >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  echo "error: node $peer did not become ready" >&2
  cat "$work/$peer.log" >&2 2>/dev/null || true
  return 1
}

wait_ready alpha
wait_ready beta

echo "demo: sending a message from alpha to beta"
"$netctl_bin" --state-dir "$work/alpha" --role desktop \
  send-message --to beta --body "hello from alpha" --expires-in 3600 --json \
  > "$work/send.json"
"$netctl_bin" --state-dir "$work/alpha" --role desktop \
  transmit-messages --max-frames 64 --json > "$work/transmit.json"

"$python_bin" - "$work/transmit.json" "$work/frames.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as handle:
    payload = json.load(handle)
frames = payload.get("frames", [])
if not frames:
    raise SystemExit("no outbound frames were produced; the message was not queued")
with open(sys.argv[2], "w", encoding="utf-8") as handle:
    json.dump(frames, handle, separators=(",", ":"))
PY

"$netctl_bin" --state-dir "$work/beta" --role desktop \
  ingest-message-frames --frames-json "$(cat "$work/frames.json")" --json \
  > "$work/ingest.json"
"$netctl_bin" --state-dir "$work/beta" --role desktop messages --json \
  > "$work/messages.json"

"$python_bin" - "$work/messages.json" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as handle:
    payload = json.load(handle)
records = [
    record
    for record in payload.get("messages", [])
    if record.get("direction") == "inbound" and record.get("body") == "hello from alpha"
]
if not records:
    raise SystemExit("message was not delivered to beta's inbox")
for record in records:
    print(
        "demo: delivered "
        f"source={record.get('source')} destination={record.get('destination')} "
        f"envelope={record.get('envelope')} body={record.get('body')!r}"
    )
PY
