#!/usr/bin/env bash
# Full-suite isolated system integration: real daemons, roles, CLI, update
# server, telemetry collector, support bundles, diagnostics, and optional UI.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

require() {
  if ! command -v "$1" >/dev/null 2>&1; then
    echo "error: $1 is required for system integration" >&2
    exit 1
  fi
}
require cargo
exe_suffix=""
case "$(uname -s)" in MINGW*|MSYS*|CYGWIN*) exe_suffix=".exe" ;; esac
if command -v python3 >/dev/null 2>&1; then
  python_bin="python3"
elif command -v python >/dev/null 2>&1; then
  python_bin="python"
else
  echo "error: python3 or python is required for system integration" >&2
  exit 1
fi

target_dir="${SYSTEM_TARGET_DIR:-$root/target/system-integration}"
artifacts="${SYSTEM_ARTIFACT_DIR:-$root/target/system-integration-artifacts}"
mkdir -p "$artifacts"
base_tmp="${SYSTEM_TMPDIR:-/tmp}"
work="$(mktemp -d "${base_tmp%/}/ql-si.XXXXXX")"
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

free_port() {
  "$python_bin" - <<'PY'
import socket
s = socket.socket()
s.bind(("127.0.0.1", 0))
print(s.getsockname()[1])
s.close()
PY
}

wait_http() {
  local url="$1"
  local label="$2"
  for _ in $(seq 1 150); do
    if "$python_bin" - "$url" <<'PY' >/dev/null 2>&1
import sys, urllib.request
with urllib.request.urlopen(sys.argv[1], timeout=0.5) as response:
    sys.exit(0 if response.status == 200 else 1)
PY
    then
      return 0
    fi
    sleep 0.1
  done
  echo "error: $label did not become ready at $url" >&2
  return 1
}

wait_file() {
  local path="$1"
  local label="$2"
  for _ in $(seq 1 150); do
    if [[ -s "$path" ]]; then
      return 0
    fi
    sleep 0.1
  done
  echo "error: $label did not write $path" >&2
  return 1
}

json_value() {
  "$python_bin" - "$@" <<'PY'
import json, sys
value = json.load(open(sys.argv[1], encoding="utf-8"))
for part in sys.argv[2].split("."):
    if isinstance(value, list):
        value = value[int(part)]
    else:
        value = value[part]
print(value)
PY
}

json_assert() {
  local file="$1"
  local expression="$2"
  local label="$3"
  "$python_bin" - "$file" "$expression" "$label" <<'PY'
import json, sys
value = json.load(open(sys.argv[1], encoding="utf-8"))
try:
    ok = bool(eval(sys.argv[2], {"v": value, "any": any, "isinstance": isinstance}, {}))
except Exception as error:
    ok = False
if not ok:
    print(f"system-integration: assertion failed: {sys.argv[3]}", file=sys.stderr)
    sys.exit(1)
PY
}

http_assert() {
  local url="$1"
  local expression="$2"
  local label="$3"
  "$python_bin" - "$url" "$expression" "$label" <<'PY'
import json, sys, urllib.request
with urllib.request.urlopen(sys.argv[1], timeout=5) as response:
    value = json.loads(response.read().decode("utf-8"))
try:
    ok = bool(eval(sys.argv[2], {"v": value}, {}))
except Exception:
    ok = False
if not ok:
    print(f"system-integration: HTTP assertion failed: {sys.argv[3]}", file=sys.stderr)
    sys.exit(1)
PY
}

echo "system-integration: building all runtime binaries and fixture"
cargo build --locked --target-dir "$target_dir" \
  -p node-daemon -p netctl -p net-release -p net-obs --bins --examples >/dev/null
debug_dir="$target_dir/debug"
netd="$debug_dir/netd${exe_suffix}"
netctl_bin="$debug_dir/netctl${exe_suffix}"
update_server_bin="$debug_dir/quantlinks-update-server${exe_suffix}"
collector_bin="$debug_dir/quantlinks-telemetry-collector${exe_suffix}"
fixture_bin="$debug_dir/examples/update_fixture${exe_suffix}"
for binary in "$netd" "$netctl_bin" "$update_server_bin" "$collector_bin" "$fixture_bin"; do
  if [[ ! -x "$binary" ]]; then
    echo "error: missing binary $binary" >&2
    exit 1
  fi
done

update_root="$work/update-root"
mkdir -p "$update_root"
"$fixture_bin" "$update_root"
update_port="$(free_port)"
collector_port="$(free_port)"
web_port="$(free_port)"
"$update_server_bin" --root "$update_root" --listen "127.0.0.1:$update_port" \
  > "$artifacts/update-server.log" 2>&1 &
pids+=("$!")
wait_http "http://127.0.0.1:$update_port/healthz" "update server"
"$collector_bin" --listen "127.0.0.1:$collector_port" \
  > "$artifacts/collector.log" 2>&1 &
pids+=("$!")
wait_http "http://127.0.0.1:$collector_port/healthz" "telemetry collector"

state="$work/state-desktop"
session="$work/desktop-session.json"
mkdir -p "$state"
start_netd() {
  "$netd" --role desktop --state-dir "$state" --session-file "$session" \
    --web --web-port "$web_port" \
    --update-trust-root "$update_root/trust-root.json" --update-channel stable \
    --update-source "http://127.0.0.1:$update_port" \
    --otlp-endpoint "http://127.0.0.1:$collector_port/v1/otlp" \
    >> "$artifacts/netd.log" 2>&1 &
  netd_pid="$!"
  pids+=("$netd_pid")
  wait_file "$session" "netd session"
}
ctl() {
  "$netctl_bin" --state-dir "$state" --role desktop --session-file "$session" "$@"
}
wait_daemon() {
  for _ in $(seq 1 150); do
    if ctl status --json > "$artifacts/status.json" 2>/dev/null; then
      return 0
    fi
    sleep 0.1
  done
  echo "error: netd local API did not become ready" >&2
  return 1
}

echo "system-integration: starting desktop daemon with update source and OTLP"
: > "$artifacts/netd.log"
start_netd
wait_daemon
json_assert "$artifacts/status.json" 'v["role"] == "desktop"' "desktop role status"

echo "system-integration: config plan/apply, diagnostics, update fetch, support bundle, doctor"
ctl diagnostics --json > "$artifacts/diagnostics.json"
json_assert "$artifacts/diagnostics.json" \
  'v["service"]["name"] == "netd" and v["service"]["telemetry_enabled"] and any(m["name"] == "host_cpu_count" for m in v["metrics"]) and any(m["name"] == "host_memory_total_bytes" for m in v["metrics"]) and any(m["name"] == "process_memory_bytes" for m in v["metrics"])' \
  "daemon diagnostics include telemetry, host, and process metrics"
ctl config plan --expected-generation 0 --desired $'[network]\nmax_peers = 32\n' --json > "$artifacts/config-plan.json"
json_assert "$artifacts/config-plan.json" 'v["next_generation"] == 1' "config plan next generation"
ctl --confirm config apply --expected-generation 0 --desired $'[network]\nmax_peers = 32\n' --idempotency-key sysint-config --json > "$artifacts/config-apply.json"
json_assert "$artifacts/config-apply.json" 'v["generation"] == 1' "config apply generation"

ctl update plan --manifest-url "http://127.0.0.1:$update_port/signed-manifest.json" --json > "$artifacts/update-plan.json"
json_assert "$artifacts/update-plan.json" 'v["release_id"] == "v9.0.0" and v["proposed_counter"] == 9' "update plan via URL"
ctl update plan --manifest-url "http://127.0.0.1:1/outside.json" --json > "$artifacts/update-outside.json" 2> "$artifacts/update-outside.err" && {
  echo "error: unallowlisted update source URL was accepted" >&2
  exit 1
}
if ! grep -q "outside the configured update source" "$artifacts/update-outside.err"; then
  echo "error: unallowlisted URL error did not cite update source allowlist" >&2
  cat "$artifacts/update-outside.err" >&2
  exit 1
fi
ctl --confirm update apply --manifest-url "http://127.0.0.1:$update_port/signed-manifest.json" \
  --artifact-url "http://127.0.0.1:$update_port/artifact.bin" \
  --idempotency-key sysint-update-1 --json > "$artifacts/update-apply.json"
json_assert "$artifacts/update-apply.json" 'v["activated"] and v["stored_counter"] == 9 and v["release"]["release_id"] == "v9.0.0"' "update apply via URL"
test -f "$state/update/slots/slot-b/artifact.bin"

ctl support-bundle prepare --json > "$artifacts/support-preview.json"
json_assert "$artifacts/support-preview.json" 'v["ready_for_approval"] and len(v["artifact_names"]) >= 4' "support bundle preview"
digest="$(json_value "$artifacts/support-preview.json" digest_hex)"
ctl --confirm support-bundle write --reviewer sysint --expected-digest "$digest" --json > "$artifacts/support-written.json"
json_assert "$artifacts/support-written.json" 'v["reviewer"] == "sysint"' "support bundle write"
if [[ "$(json_value "$artifacts/support-written.json" digest_hex)" != "$digest" ]]; then
  echo "error: support bundle written digest did not match reviewed preview" >&2
  exit 1
fi
output_dir="$(json_value "$artifacts/support-written.json" output_dir)"
test -f "$output_dir/bundle-manifest.json"
test -f "$output_dir/service.json"
cp -R "$output_dir" "$artifacts/support-bundle"
ctl doctor --json > "$artifacts/doctor.json"
json_assert "$artifacts/doctor.json" 'v["healthy"]' "doctor healthy"
ctl logs --max-lines 20 --json > "$artifacts/logs.json"
json_assert "$artifacts/logs.json" 'len(v["lines"]) > 0' "bounded logs"
ctl events --after-sequence 0 --json > "$artifacts/events.json"
json_assert "$artifacts/events.json" 'isinstance(v, list)' "events list"

echo "system-integration: checking update server, collector, and role metrics"
http_assert "http://127.0.0.1:$update_port/healthz" 'v["role"] == "update-server" and v["status"] == "ok"' "update server health"
http_assert "http://127.0.0.1:$update_port/metrics" 'v["stats"]["requests"] >= 4 and any(m["name"] == "host_cpu_count" for m in v["metrics"])' "update server metrics"
http_assert "http://127.0.0.1:$collector_port/healthz" 'v["role"] == "telemetry-collector" and v["requests"] >= 2' "collector health"
http_assert "http://127.0.0.1:$collector_port/metrics" 'any(m["name"] == "host_cpu_count" for m in v["metrics"])' "collector metrics"

role_state="$work/state-relay"
role_session="$work/relay-session.json"
mkdir -p "$role_state"
"$debug_dir/quantlinks-relay${exe_suffix}" --state-dir "$role_state" --session-file "$role_session" \
  > "$artifacts/relay.log" 2>&1 &
relay_pid="$!"
pids+=("$relay_pid")
wait_file "$role_session" "relay session"
for _ in $(seq 1 100); do
  if "$netctl_bin" --state-dir "$role_state" --role headless-relay --session-file "$role_session" \
    diagnostics --json > "$artifacts/relay-diagnostics.json" 2>/dev/null; then
    break
  fi
  sleep 0.1
done
json_assert "$artifacts/relay-diagnostics.json" \
  'v["service"]["role"] == "headless-relay" and any(m["name"] == "host_cpu_count" for m in v["metrics"])' \
  "role daemon diagnostics"
kill "$relay_pid" >/dev/null 2>&1 || true
wait "$relay_pid" 2>/dev/null || true

for role in transport gateway bootstrap propagation identity; do
  output="$("$debug_dir/quantlinks-$role${exe_suffix}" --smoke)"
  if [[ "$output" != *"\"role\": \"$role\""* || "$output" != *"\"status\": \"ready\""* ]]; then
    echo "error: quantlinks-$role --smoke output invalid" >&2
    exit 1
  fi
  printf '%s\n' "$output" > "$artifacts/role-$role-smoke.json"
done

echo "system-integration: restart persistence and replay rejection"
kill "$netd_pid" >/dev/null 2>&1 || true
wait "$netd_pid" 2>/dev/null || true
# SIGTERM bypasses Rust Drop, so remove the stale single-instance lock/socket files.
rm -f "$state/netd.lock" "$state/netd-desktop.sock"
: > "$artifacts/netd-restart.log"
start_netd
wait_daemon
ctl diagnostics --json > "$artifacts/diagnostics-restart.json"
json_assert "$artifacts/diagnostics-restart.json" \
  'v["update"]["active_release_id"] == "v9.0.0" and v["update"]["stored_counter"] == 9 and v["config_generation"] == 1' \
  "restart persistence"
if ctl update plan --manifest-url "http://127.0.0.1:$update_port/signed-manifest.json" --json > "$artifacts/replay.json" 2> "$artifacts/replay.err"; then
  echo "error: replayed update manifest was accepted after restart" >&2
  exit 1
fi
if ! grep -q "rollback/replay rejected" "$artifacts/replay.err"; then
  echo "error: replay rejection did not cite rollback/replay" >&2
  cat "$artifacts/replay.err" >&2
  exit 1
fi

if [[ -n "${QUANTLINKS_DESKTOP_BIN:-}" ]]; then
  if [[ ! -x "$QUANTLINKS_DESKTOP_BIN" ]]; then
    echo "error: QUANTLINKS_DESKTOP_BIN is not executable" >&2
    exit 1
  fi
  "$QUANTLINKS_DESKTOP_BIN" --state-dir "$state" --role desktop --session-file "$session" \
    --diagnostics-url "update-server=http://127.0.0.1:$update_port/metrics" \
    --diagnostics-url "collector=http://127.0.0.1:$collector_port/metrics" \
    --diagnostics-smoke > "$artifacts/desktop-diagnostics.json"
  json_assert "$artifacts/desktop-diagnostics.json" \
    'v["ok"] and v["shell"]["name"] == "quantlinks-desktop" and v["daemon"]["service"]["role"] == "desktop" and len(v["probes"]) == 2 and all(p["ok"] for p in v["probes"])' \
    "desktop shell diagnostics smoke and service probes"
fi

kill "$netd_pid" >/dev/null 2>&1 || true
wait "$netd_pid" 2>/dev/null || true

if [[ "${SYSTEM_SKIP_UI:-0}" != "1" && -d "$root/crates/net-ui/web/node_modules" && -f "$root/crates/net-ui/web/dist/index.html" ]]; then
  echo "system-integration: running live netd --web Playwright smoke"
  NETD_BIN="$netd" ./scripts/release/live-e2e.sh >/dev/null
fi

echo "system-integration: all applications and services passed"
