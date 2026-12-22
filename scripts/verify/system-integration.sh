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

echo "system-integration: explain views, leak test, telemetry consent, support inbox, messages, workloads"
ctl config explain --json > "$artifacts/config-explain.json"
json_assert "$artifacts/config-explain.json" \
  'any(e["key"] == "node.role" and len(e["layers"]) > 0 for e in v["entries"])' \
  "config explain provenance"
ctl policy explain --json > "$artifacts/policy-explain.json"
json_assert "$artifacts/policy-explain.json" \
  'isinstance(v, list) and all(isinstance(e["layers"], list) for e in v)' \
  "policy provenance"
ctl crypto status --json > "$artifacts/crypto-status.json"
json_assert "$artifacts/crypto-status.json" \
  'v["node_status"]["suite_id"] == 1 and any(e["key"].startswith("crypto.") for e in v["explain"]["entries"])' \
  "crypto status"
ctl resilience explain --json > "$artifacts/resilience-explain.json"
json_assert "$artifacts/resilience-explain.json" \
  'isinstance(v["entries"], list) and any(e["key"].startswith(("resilience.", "store_forward.")) for e in v["entries"])' \
  "resilience provenance"
ctl network --json > "$artifacts/network.json"
json_assert "$artifacts/network.json" \
  'v["node_status"]["role"] == "desktop" and isinstance(v["explain"]["entries"], list)' \
  "network view"
ctl radio status --json > "$artifacts/radio-status.json"
json_assert "$artifacts/radio-status.json" 'isinstance(v["metrics"], list) and "radio" in v' "radio status"
ctl leak-test --json > "$artifacts/leak-test.json"
json_assert "$artifacts/leak-test.json" 'v["passed"] and len(v["checks"]) >= 3' "leak test"
ctl requests --json > "$artifacts/requests.json"
json_assert "$artifacts/requests.json" 'isinstance(v["delegations"], list)' "delegation listing"

ctl --confirm telemetry grant --private-export --public-publish \
  --fields protocol_version,platform_family --expires-at-ms 2000000000000 \
  --step-up --authorization-expires-at-ms 2000000000000 --json > "$artifacts/telemetry-grant.json"
json_assert "$artifacts/telemetry-grant.json" \
  'v["active"] and v["private_export"] and v["public_publish"] and v["public_fields"] == ["protocol_version", "platform_family"]' \
  "telemetry consent grant"
ctl diagnostics --json > "$artifacts/diagnostics-telemetry.json"
json_assert "$artifacts/diagnostics-telemetry.json" \
  'v["telemetry_consent"]["active"] and v["telemetry_consent"]["digest_hex"]' \
  "diagnostics telemetry consent"
ctl telemetry revoke --json > "$artifacts/telemetry-revoke.json"
json_assert "$artifacts/telemetry-revoke.json" 'not v["active"]' "telemetry consent revoke"

support_recipient="aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
support_reader="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
ctl support-inbox invite --recipient "$support_recipient" --code 123456 \
  --ttl-seconds 86400 --json > "$artifacts/support-invite.json"
json_assert "$artifacts/support-invite.json" \
  'len(v["id"]) == 32 and v["inbox"]["active_invites"] >= 1' \
  "support inbox invite"
ctl support-inbox authorize-reader --reader "$support_reader" --scopes list,read \
  --ttl-seconds 86400 --json > "$artifacts/support-authorize.json"
json_assert "$artifacts/support-authorize.json" \
  'v["id"] == "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" and v["inbox"]["authorized_readers"] >= 1' \
  "support inbox authorize reader"
ctl support-inbox list-bundles --reader "$support_reader" --json > "$artifacts/support-list.json"
json_assert "$artifacts/support-list.json" 'isinstance(v["bundles"], list) and len(v["bundles"]) == 0' \
  "support inbox list bundles"
ctl support-inbox revoke-reader --reader "$support_reader" --json > "$artifacts/support-revoke.json"
json_assert "$artifacts/support-revoke.json" 'v["inbox"]["authorized_readers"] == 0' \
  "support inbox revoke reader"

ctl send-message --to moon --body "hello from system integration" --expires-in 3600 \
  --json > "$artifacts/message-send.json"
json_assert "$artifacts/message-send.json" 'v["envelope"] == "e3" and v["status"] == "queued" and v["fragments"] == 1' \
  "send message"
ctl messages --json > "$artifacts/messages.json"
json_assert "$artifacts/messages.json" \
  'any(m["body"] == "hello from system integration" and m["direction"] == "outbound" for m in v["messages"])' \
  "list messages"
ctl transmit-messages --max-frames 64 --json > "$artifacts/messages-transmit.json"
json_assert "$artifacts/messages-transmit.json" \
  'len(v["frames"]) >= 1 and any(f["destination"] == "moon" and f["envelope"] == "e3" for f in v["frames"])' \
  "transmit messages"
"$python_bin" - "$artifacts/messages-transmit.json" "$artifacts/messages-frames.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    payload = json.load(handle)
frames = payload.get("frames", [])
if not frames:
    raise SystemExit("expected at least one transmitted frame")
with open(sys.argv[2], "w", encoding="utf-8") as handle:
    json.dump(frames, handle, separators=(",", ":"))
PY
ctl ingest-message-frames --frames-json "$(cat "$artifacts/messages-frames.json")" --json \
  > "$artifacts/messages-ingest.json"
json_assert "$artifacts/messages-ingest.json" 'v["accepted"] >= 1 and v["rejected"] == 0' \
  "ingest transmitted frame"

ctl workloads --json > "$artifacts/workloads.json"
json_assert "$artifacts/workloads.json" \
  'all(any(w["id"] == expected and w["state"] == "running" for w in v["workloads"]) for expected in ("blob-store", "site-gateway", "sync-room", "media-engine", "plugin-host", "dtn-custody"))' \
  "workload listing"
ctl --confirm workload-action blob-store restart --idempotency-key sysint-workload-1 \
  --json > "$artifacts/workload-action.json"
json_assert "$artifacts/workload-action.json" \
  'v["state"] == "completed" and "restart:blob-store" == v["kind"]' \
  "workload action"
workload_operation="$(json_value "$artifacts/workload-action.json" operation_id)"
ctl operation "$workload_operation" --json > "$artifacts/workload-operation.json"
json_assert "$artifacts/workload-operation.json" \
  'v["operation_id"] == "'"$workload_operation"'" and v["state"] == "completed"' \
  "operation handle"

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

echo "system-integration: two real netd processes exchange a live UDP message"
alpha_port="$(free_port)"
beta_port="$(free_port)"
for peer in alpha beta; do
  if [[ "$peer" == "alpha" ]]; then
    peer_state="$work/state-alpha"
    peer_session="$work/alpha-session.json"
  else
    peer_state="$work/state-beta"
    peer_session="$work/beta-session.json"
  fi
  mkdir -p "$peer_state"
  if [[ "$peer" == "alpha" ]]; then
    cat > "$peer_state/config.toml" <<EOF
[node]
display_name = "alpha"

[messaging]
udp_bind = "127.0.0.1:${alpha_port}"
udp_peers = ["127.0.0.1:${beta_port}"]
poll_interval_ms = 20
max_frames_per_poll = 256
EOF
  else
    cat > "$peer_state/config.toml" <<EOF
[node]
display_name = "beta"

[messaging]
udp_bind = "127.0.0.1:${beta_port}"
udp_peers = ["127.0.0.1:${alpha_port}"]
poll_interval_ms = 20
max_frames_per_poll = 256
EOF
  fi
  "$netd" --role desktop --state-dir "$peer_state" --session-file "$peer_session" \
    --time-unix 1800000000 >> "$artifacts/${peer}-peer.log" 2>&1 &
  pids+=("$!")
done
for peer in alpha beta; do
  if [[ "$peer" == "alpha" ]]; then
    peer_state="$work/state-alpha"
    peer_session="$work/alpha-session.json"
  else
    peer_state="$work/state-beta"
    peer_session="$work/beta-session.json"
  fi
  ready=0
  for _ in $(seq 1 150); do
    if "$netctl_bin" --state-dir "$peer_state" --role desktop \
      --session-file "$peer_session" status --json >/dev/null 2>&1; then
      ready=1
      break
    fi
    sleep 0.1
  done
  if [[ "$ready" != "1" ]]; then
    echo "error: peer daemon $peer did not become ready" >&2
    exit 1
  fi
done
"$netctl_bin" --state-dir "$work/state-alpha" --role desktop \
  --session-file "$work/alpha-session.json" send-message --to beta \
  --body "live process hello" --expires-in 3600 --json \
  > "$artifacts/alpha-send.json"
json_assert "$artifacts/alpha-send.json" \
  'v["envelope"] == "e3" and v["status"] == "queued" and v["local_id"] == "alpha"' \
  "alpha sends message to beta"
delivered=0
for _ in $(seq 1 100); do
  if "$netctl_bin" --state-dir "$work/state-beta" --role desktop \
    --session-file "$work/beta-session.json" messages --json \
    > "$artifacts/beta-messages.json" 2>/dev/null \
    && "$python_bin" - "$artifacts/beta-messages.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    data = json.load(handle)
records = data.get("messages", [])
sys.exit(0 if any(
    record.get("direction") == "inbound"
    and record.get("source") == "alpha"
    and record.get("body") == "live process hello"
    and record.get("envelope") == "e3"
    for record in records
) else 1)
PY
  then
    delivered=1
    break
  fi
  sleep 0.1
done
if [[ "$delivered" != "1" ]]; then
  echo "error: two-process UDP message was not delivered to beta" >&2
  cat "$artifacts/alpha-peer.log" "$artifacts/beta-peer.log" >&2 || true
  exit 1
fi
for peer in alpha beta; do
  if [[ "$peer" == "alpha" ]]; then
    peer_state="$work/state-alpha"
    peer_session="$work/alpha-session.json"
  else
    peer_state="$work/state-beta"
    peer_session="$work/beta-session.json"
  fi
  "$netctl_bin" --state-dir "$peer_state" --role desktop \
    --session-file "$peer_session" diagnostics --json \
    > "$artifacts/${peer}-peer-diagnostics.json"
  json_assert "$artifacts/${peer}-peer-diagnostics.json" \
    'any(s["name"] == "frame-transport" for s in v["subsystems"])' \
    "${peer} frame transport diagnostics"
done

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
