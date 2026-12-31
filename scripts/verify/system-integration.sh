#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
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
  local deadline=$((SECONDS + 30))
  while (( SECONDS < deadline )); do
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
  local deadline=$((SECONDS + 30))
  while (( SECONDS < deadline )); do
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
  -p quantlinks-node-daemon -p quantlinks-netctl -p quantlinks-net-release -p quantlinks-net-obs -p quantlinks-net-telemetry-collector \
  --bins --examples >/dev/null
debug_dir="$target_dir/debug"
netd="$debug_dir/netd${exe_suffix}"
netctl_bin="$debug_dir/netctl${exe_suffix}"
update_server_bin="$debug_dir/quantlinks-update-server${exe_suffix}"
collector_bin="$debug_dir/quantlinks-telemetry-collector${exe_suffix}"
ingest_bin="$debug_dir/quantlinks-telemetry-ingest${exe_suffix}"
fixture_bin="$debug_dir/examples/update_fixture${exe_suffix}"
policy_fixture_bin="$debug_dir/examples/policy_fixture${exe_suffix}"
support_fixture_bin="$debug_dir/examples/support_fixture${exe_suffix}"
plugin_fixture_bin="$debug_dir/examples/plugin_fixture${exe_suffix}"
for binary in "$netd" "$netctl_bin" "$update_server_bin" "$collector_bin" "$ingest_bin" "$fixture_bin" "$policy_fixture_bin" "$support_fixture_bin" "$plugin_fixture_bin"; do
  if [[ ! -x "$binary" ]]; then
    echo "error: missing binary $binary" >&2
    exit 1
  fi
done

echo "system-integration: corrupt configuration fails closed"
corrupt_state="$work/state-corrupt-config"
mkdir -p "$corrupt_state"
printf '[network\nmax_peers = not-a-number\n' > "$corrupt_state/config.toml"
if "$netd" --role desktop --state-dir "$corrupt_state" \
  --session-file "$work/corrupt-session.json" --once \
  > "$artifacts/corrupt-config.json" 2> "$artifacts/corrupt-config.err"; then
  echo "error: daemon accepted a corrupt config file" >&2
  exit 1
fi
grep -qiE "toml|config|parse|invalid" "$artifacts/corrupt-config.err"

update_root="$work/update-root"
mkdir -p "$update_root"
"$fixture_bin" "$update_root"
spectrum_policy="$work/spectrum-policy.json"
"$policy_fixture_bin" "$spectrum_policy"
update_port="$(free_port)"
collector_port="$(free_port)"
ingest_port="$(free_port)"
embedded_ingest_port="$(free_port)"
web_port="$(free_port)"
admin_token_file="$work/telemetry-admin-token.hex"
"$python_bin" - "$admin_token_file" <<'PY'
import sys
with open(sys.argv[1], "w", encoding="utf-8") as handle:
    handle.write("09" * 32)
PY
"$update_server_bin" --root "$update_root" --listen "127.0.0.1:$update_port" \
  > "$artifacts/update-server.log" 2>&1 &
pids+=("$!")
wait_http "http://127.0.0.1:$update_port/healthz" "update server"
"$collector_bin" --listen "127.0.0.1:$collector_port" \
  > "$artifacts/collector.log" 2>&1 &
pids+=("$!")
wait_http "http://127.0.0.1:$collector_port/healthz" "telemetry collector"
"$ingest_bin" --listen "127.0.0.1:$ingest_port" --window-ms 1000 --threshold 2 \
  --admin-token-file "$admin_token_file" > "$artifacts/telemetry-ingest.log" 2>&1 &
pids+=("$!")
wait_http "http://127.0.0.1:$ingest_port/healthz" "telemetry ingest service"

admin_token_config_file="$admin_token_file"
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    if command -v cygpath >/dev/null 2>&1; then
      admin_token_config_file="$(cygpath -m "$admin_token_file")"
    fi
    ;;
esac
state="$work/state-desktop"
session="$work/desktop-session.json"
mkdir -p "$state"
cat > "$state/config.toml" <<EOF
[telemetry]
ingest_enabled = true
ingest_listen = "127.0.0.1:${embedded_ingest_port}"
ingest_window_ms = 900000
ingest_threshold = 2
ingest_admin_token_file = "${admin_token_config_file}"
public_submit_url = "http://127.0.0.1:${ingest_port}"

[plugins]
enabled = true
EOF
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
    sleep 0.02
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
  'v["service"]["name"] == "netd" and v["service"]["telemetry_enabled"] and any(m["name"] == "host_cpu_count" for m in v["metrics"]) and any(m["name"] == "host_memory_total_bytes" for m in v["metrics"]) and any(m["name"] == "process_memory_bytes" for m in v["metrics"]) and v["telemetry_ingest"]["running"]' \
  "daemon diagnostics include telemetry, host, and process metrics with configured ingest"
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
ctl peers --json > "$artifacts/peers.json"
json_assert "$artifacts/peers.json" 'v["role"] == "desktop"' "peers view"
for view in transfers sites media plugins; do
  ctl "$view" --json > "$artifacts/$view.json"
  json_assert "$artifacts/$view.json" 'isinstance(v["workloads"], list)' "$view workload view"
done
ctl help > "$artifacts/help.txt"
grep -q "config plan" "$artifacts/help.txt"
"$netctl_bin" completion bash > "$artifacts/completion.bash"
grep -q "netctl" "$artifacts/completion.bash"
ctl radio status --json > "$artifacts/radio-status.json"
json_assert "$artifacts/radio-status.json" 'isinstance(v["metrics"], list) and "radio" in v' "radio status"
ctl leak-test --json > "$artifacts/leak-test.json"
json_assert "$artifacts/leak-test.json" 'v["passed"] and len(v["checks"]) >= 3' "leak test"
ctl requests --json > "$artifacts/requests.json"
json_assert "$artifacts/requests.json" 'isinstance(v["delegations"], list)' "delegation listing"
ctl --confirm revoke-delegation missing-delegation --idempotency-key sysint-revoke-1 \
  --json > "$artifacts/revoke-delegation.json"
json_assert "$artifacts/revoke-delegation.json" \
  'v["delegation_id"] == "missing-delegation" and v["revoked"] == False' \
  "revoke missing delegation"
cat > "$artifacts/delegation-record.json" <<'EOF'
{
  "id": "sysint-delegation",
  "requester": "did:key:zSysintRequester",
  "gender": "",
  "effect": {"action": "message.send", "resource": "peer", "expires_at_ms": 2000000000000},
  "provenance": [{"role": "root", "signer": "did:key:zRoot"}],
  "scopes": ["message:send"],
  "disclosure": {"encoding": "base64", "cid": "bafy", "byte_range": "0-10"}
}
EOF
ctl enqueue-delegation --record-file "$artifacts/delegation-record.json" --json \
  > "$artifacts/enqueue-delegation.json"
json_assert "$artifacts/enqueue-delegation.json" \
  'v["enqueued"] and v["id"] == "sysint-delegation"' \
  "delegation enqueue"
ctl enqueue-delegation --record-file "$artifacts/delegation-record.json" --json \
  > "$artifacts/enqueue-delegation-duplicate.json"
json_assert "$artifacts/enqueue-delegation-duplicate.json" 'not v["enqueued"]' \
  "delegation enqueue idempotent duplicate"
ctl requests --json > "$artifacts/requests-with-enqueued.json"
json_assert "$artifacts/requests-with-enqueued.json" \
  'any(d["id"] == "sysint-delegation" for d in v["delegations"])' \
  "enqueued delegation listed"
ctl --confirm revoke-delegation sysint-delegation --idempotency-key sysint-revoke-2 --json \
  > "$artifacts/revoke-enqueued-delegation.json"
json_assert "$artifacts/revoke-enqueued-delegation.json" \
  'v["delegation_id"] == "sysint-delegation" and v["revoked"]' \
  "revoke enqueued delegation"

echo "system-integration: workspace contacts/profiles/pause/extras/share-read/sync and DNS policy"
ctl workspace contact upsert sysint-peer --petname "Sysint Peer" --claimed-name "claimed" \
  --idempotency-key sysint-contact-1 --json > "$artifacts/workspace-contact.json"
json_assert "$artifacts/workspace-contact.json" \
  'v["changed"] and any(c["peer"] == "sysint-peer" and c["petname"] == "Sysint Peer" for c in v["contacts"])' \
  "workspace contact upsert"
ctl workspace profile save sysint-profile --description "Sysint profile" \
  --toml $'[network]\nmax_peers = 2\n' --idempotency-key sysint-profile-1 --json \
  > "$artifacts/workspace-profile.json"
json_assert "$artifacts/workspace-profile.json" \
  'any(p["name"] == "sysint-profile" for p in v["profiles"])' \
  "workspace profile save"
ctl workspace contact remove sysint-peer --idempotency-key sysint-contact-remove --json \
  > "$artifacts/workspace-contact-remove.json"
json_assert "$artifacts/workspace-contact-remove.json" \
  'all(c["peer"] != "sysint-peer" for c in v["contacts"])' \
  "workspace contact remove"
ctl workspace profile delete sysint-profile --idempotency-key sysint-profile-delete --json \
  > "$artifacts/workspace-profile-delete.json"
json_assert "$artifacts/workspace-profile-delete.json" \
  'all(p["name"] != "sysint-profile" for p in v["profiles"])' \
  "workspace profile delete"
ctl workspace pause --reason sysint-maintenance --idempotency-key sysint-pause-1 --json \
  > "$artifacts/workspace-pause.json"
json_assert "$artifacts/workspace-pause.json" 'v["paused"]' "workspace pause"
ctl workspace --json > "$artifacts/workspace-paused.json"
json_assert "$artifacts/workspace-paused.json" \
  'v["connectivity"]["paused"] and v["connectivity"]["reason"] == "sysint-maintenance"' \
  "workspace pause persisted"
ctl workspace resume --idempotency-key sysint-resume-1 --json > "$artifacts/workspace-resume.json"
json_assert "$artifacts/workspace-resume.json" 'not v["paused"]' "workspace resume"
printf 'sysint shared content' > "$artifacts/shared.txt"
ctl workspace extras --action share_create --kind file --target "$artifacts/shared.txt" \
  --label "Sysint share" --idempotency-key sysint-share-1 --json > "$artifacts/share-create.json"
json_assert "$artifacts/share-create.json" \
  'v["changed"] and len(v["share_links"]) >= 1' "workspace share create"
share_id="$(json_value "$artifacts/share-create.json" share_links.0.id)"
ctl workspace read-link --id "$share_id" --json > "$artifacts/share-read.json"
json_assert "$artifacts/share-read.json" \
  "v[\"id\"] == \"$share_id\" and v[\"size_bytes\"] == 21 and v[\"content\"] == \"c3lzaW50IHNoYXJlZCBjb250ZW50\"" \
  "workspace share read served bounded content"
mkdir -p "$artifacts/sync-folder"
ctl workspace extras --action sync_add --name "Sysint Notes" --target "$artifacts/sync-folder" \
  --conflict-policy prompt --idempotency-key sysint-sync-add --json > "$artifacts/sync-add.json"
json_assert "$artifacts/sync-add.json" \
  'v["changed"] and any(f["name"] == "Sysint Notes" for f in v["sync_folders"])' \
  "workspace sync folder add"
sync_folder="$(json_value "$artifacts/sync-add.json" sync_folders.0.id)"
ctl workspace sync-exchange --folder "$sync_folder" --action create_document \
  --document notes-main --idempotency-key sysint-sync-doc --json > "$artifacts/sync-doc.json"
json_assert "$artifacts/sync-doc.json" \
  'v["changed"] and v["document_id"] == "notes-main"' "workspace sync document create"
ctl workspace sync-exchange --folder "$sync_folder" --action append_text \
  --document notes-main --index 0 --text "hello sysint sync" --idempotency-key sysint-sync-append --json \
  > "$artifacts/sync-append.json"
json_assert "$artifacts/sync-append.json" \
  'v["changed"] and v["text"] == "hello sysint sync"' "workspace sync append text"
ctl dns update --blocklist $'ads.example\ngood.example\n' --allowlist $'good.example\n' \
  --idempotency-key sysint-dns-1 --json > "$artifacts/dns-update.json"
json_assert "$artifacts/dns-update.json" \
  'v["updated"] and v["status"]["blocked_entries"] == 2 and v["status"]["allowed_entries"] == 1' \
  "dns policy update"
ctl dns status --json > "$artifacts/dns-status.json"
json_assert "$artifacts/dns-status.json" \
  'v["blocklist_text"].splitlines() == ["ads.example", "good.example"] and v["status"]["blocked_entries"] == 2' \
  "dns policy persisted"

echo "system-integration: live signed plugin install and workspace status"
plugin_dir="$artifacts/plugin-fixture"
"$plugin_fixture_bin" "$plugin_dir"
plugin_token="$(cat "$plugin_dir/token.hex")"
ctl --confirm plugins install --manifest "$plugin_dir/manifest.json" \
  --wasm "$plugin_dir/plugin.wasm" --token-chain "$plugin_token" \
  --idempotency-key sysint-plugin-install --json > "$artifacts/plugin-install.json"
json_assert "$artifacts/plugin-install.json" \
  'v["plugin_id"] == "sysint-plugin" and v["started"]' \
  "plugin install and start"
ctl workspace --json > "$artifacts/workspace-plugin.json"
json_assert "$artifacts/workspace-plugin.json" \
  'any(p["plugin_id"] == "sysint-plugin" and p["status"] == "running" for p in v["installed_plugins"])' \
  "installed plugin listed in workspace"

ctl config apply --expected-generation 1 --desired $'[network]\nmax_peers = 33\n' \
  --idempotency-key sysint-missing-confirm --json \
  > "$artifacts/negative-config-confirm.json" 2> "$artifacts/negative-config-confirm.err" && {
  echo "error: config apply without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-config-confirm.err"
ctl --confirm config apply --expected-generation 0 --desired $'[network]\nmax_peers = 33\n' \
  --idempotency-key sysint-stale-generation --json \
  > "$artifacts/negative-config-stale.json" 2> "$artifacts/negative-config-stale.err" && {
  echo "error: stale config generation was accepted" >&2
  exit 1
}
grep -qi "generation" "$artifacts/negative-config-stale.err"
ctl workload-action blob-store restart --idempotency-key sysint-missing-confirm-workload \
  --json > "$artifacts/negative-workload-confirm.json" 2> "$artifacts/negative-workload-confirm.err" && {
  echo "error: workload action without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-workload-confirm.err"

ctl telemetry grant --private-export --public-publish \
  --fields protocol_version --expires-at-ms 2000000000000 \
  --step-up --authorization-expires-at-ms 2000000000000 --json \
  > "$artifacts/negative-telemetry-confirm.json" 2> "$artifacts/negative-telemetry-confirm.err" && {
  echo "error: telemetry grant without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-telemetry-confirm.err"
telemetry_passphrase="system-integration-passphrase"
ctl workflow telemetry.enroll \
  --args "{\"passphrase\":\"$telemetry_passphrase\"}" --json \
  > "$artifacts/telemetry-enroll.json"
json_assert "$artifacts/telemetry-enroll.json" \
  'v["result"]["passphrase_enrolled"]' "telemetry step-up passphrase enroll"
ctl workflow telemetry.step_up \
  --args "{\"passphrase\":\"$telemetry_passphrase\",\"private_export\":true,\"public_publish\":true,\"public_fields\":[\"protocol_version\"],\"duration_secs\":86400}" --json \
  > "$artifacts/telemetry-step-up.json"
json_assert "$artifacts/telemetry-step-up.json" \
  'v["result"]["approved"] and v["result"]["private_export"] and v["result"]["public_publish"]' \
  "telemetry step-up verification"
ctl --confirm telemetry grant --private-export --public-publish \
  --fields protocol_version --expires-at-ms 2000000000000 \
  --step-up --authorization-expires-at-ms 2000000000000 --json \
  > "$artifacts/telemetry-grant-cli.json"
json_assert "$artifacts/telemetry-grant-cli.json" \
  'v["active"] and v["private_export"] and v["public_publish"]' \
  "telemetry CLI grant"
ctl telemetry revoke --json > "$artifacts/telemetry-revoke-cli.json"
json_assert "$artifacts/telemetry-revoke-cli.json" 'not v["active"]' \
  "telemetry CLI revoke"
ctl workflow telemetry.grant \
  --args "{\"passphrase\":\"$telemetry_passphrase\",\"private_export\":true,\"public_publish\":true,\"public_fields\":[\"protocol_version\",\"platform_family\"],\"duration_secs\":86400}" --json \
  > "$artifacts/telemetry-grant.json"
json_assert "$artifacts/telemetry-grant.json" \
  'v["result"]["active"] and v["result"]["private_export"] and v["result"]["public_publish"] and v["result"]["public_fields"] == ["protocol_version", "platform_family"]' \
  "telemetry consent grant"
ctl diagnostics --json > "$artifacts/diagnostics-telemetry.json"
json_assert "$artifacts/diagnostics-telemetry.json" \
  'v["telemetry_consent"]["active"] and v["telemetry_consent"]["digest_hex"]' \
  "diagnostics telemetry consent"
ctl telemetry ingest-status --json > "$artifacts/telemetry-ingest-status.json"
json_assert "$artifacts/telemetry-ingest-status.json" \
  'v["running"] and v["window_ms"] == 900000 and v["threshold"] == 2' \
  "telemetry ingest status CLI"
ctl telemetry revoke --json > "$artifacts/telemetry-revoke.json"
json_assert "$artifacts/telemetry-revoke.json" 'not v["active"]' "telemetry consent revoke"

support_reader="bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"
ctl support-inbox invite --recipient "$support_reader" --code 123456 \
  --ttl-seconds 86400 --json > "$artifacts/support-invite.json"
json_assert "$artifacts/support-invite.json" \
  'len(v["id"]) == 32 and v["inbox"]["active_invites"] >= 1 and len(v["invite_message_hex"]) > 200' \
  "support inbox invite"
"$python_bin" - "$artifacts/support-invite.json" "$artifacts/support-invite.hex" <<'PY'
import json, sys
payload = json.load(open(sys.argv[1], encoding="utf-8"))
with open(sys.argv[2], "w", encoding="utf-8") as handle:
    handle.write(payload["invite_message_hex"])
PY
ctl support-inbox authorize-reader --reader "$support_reader" --scopes list,read \
  --ttl-seconds 86400 --json > "$artifacts/support-authorize.json"
json_assert "$artifacts/support-authorize.json" \
  'v["id"] == "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb" and v["inbox"]["authorized_readers"] >= 1' \
  "support inbox authorize reader"
ctl support-inbox list-bundles --reader "$support_reader" --json > "$artifacts/support-list.json"
json_assert "$artifacts/support-list.json" 'isinstance(v["bundles"], list) and len(v["bundles"]) == 0' \
  "support inbox list bundles"
ctl support-inbox read-bundle --reader "$support_reader" --bundle \
  00000000000000000000000000000000 --json \
  > "$artifacts/support-read-agent.json" 2> "$artifacts/support-read-agent.err" && {
  echo "error: unknown support bundle read was accepted" >&2
  exit 1
}
ctl support-inbox share --invite-file "$artifacts/support-invite.hex" --recipient-kem \
  "placeholder" --json > "$artifacts/negative-support-share.json" 2> "$artifacts/negative-support-share.err" && {
  echo "error: support share with malformed recipient KEM was accepted" >&2
  exit 1
}
grep -qiE "recipient_kem|support|invalid" "$artifacts/negative-support-share.err"

ctl send-message --to moon --body "hello from system integration" --expires-in 3600 \
  --json > "$artifacts/message-send.json"
json_assert "$artifacts/message-send.json" 'v["envelope"] == "e3" and v["status"] == "queued" and v["fragments"] == 1' \
  "send message"
ctl messages --json > "$artifacts/messages.json"
json_assert "$artifacts/messages.json" \
  'any(m["body"] == "hello from system integration" and m["direction"] == "outbound" for m in v["messages"])' \
  "list messages"
message_id="$("$python_bin" - "$artifacts/messages.json" <<'PY'
import json, sys
payload = json.load(open(sys.argv[1], encoding="utf-8"))
for message in payload.get("messages", []):
    if message.get("body") == "hello from system integration":
        print(message["id"])
        break
else:
    raise SystemExit("expected the system-integration message id")
PY
)"
ctl mark-messages-read --id "$message_id" --json > "$artifacts/messages-mark-read.json"
json_assert "$artifacts/messages-mark-read.json" 'isinstance(v["marked"], int) and v["marked"] >= 0' \
  "mark messages read"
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

ctl fastpath-rendezvous begin --candidate 127.0.0.1:4444 --relay 127.0.0.1:4444 --json \
  > "$artifacts/fastpath-begin.json"
json_assert "$artifacts/fastpath-begin.json" \
  'len(v["session_id_hex"]) == 32 and not v["relay_available"] and len(v["offer_message_hex"]) > 20' \
  "fastpath rendezvous begin offer"
"$python_bin" - "$artifacts/fastpath-begin.json" "$artifacts/fastpath-answer.hex" \
  "$artifacts/fastpath-allocated.hex" <<'PY_FP'
import json, socket, struct, sys
payload = json.load(open(sys.argv[1], encoding="utf-8"))
offer = bytes.fromhex(payload["offer_message_hex"])
answer = bytearray(b"QFP1")
answer.append(2)
answer.extend(offer[5:21])
answer.append(0)
answer.append(1)
answer.append(4)
answer.extend(struct.pack(">H", 4444))
answer.extend(socket.inet_aton("127.0.0.1"))
answer.extend(b"\x00\x00")
with open(sys.argv[2], "w", encoding="utf-8") as handle:
    handle.write(answer.hex())
allocated = bytearray(b"QFP1")
allocated.append(3)
allocated.extend(offer[5:21])
allocated.append(0)
allocated.append(1)
allocated.append(4)
allocated.extend(struct.pack(">H", 4444))
allocated.extend(socket.inet_aton("127.0.0.1"))
allocated.extend(b"\x00\x00")
with open(sys.argv[3], "w", encoding="utf-8") as handle:
    handle.write(allocated.hex())
PY_FP
ctl fastpath-rendezvous apply --session "$(json_value "$artifacts/fastpath-begin.json" session_id_hex)" \
  --message-file "$artifacts/fastpath-answer.hex" --local-bind 127.0.0.1:0 --json \
  > "$artifacts/fastpath-apply-answer.json"
json_assert "$artifacts/fastpath-apply-answer.json" \
  'v["selected_path"] == "unavailable" and not v["relay_available"]' \
  "fastpath rendezvous answer awaits relay allocation"
ctl fastpath-rendezvous apply --session "$(json_value "$artifacts/fastpath-begin.json" session_id_hex)" \
  --message-file "$artifacts/fastpath-allocated.hex" --local-bind 127.0.0.1:0 --json \
  > "$artifacts/fastpath-apply.json"
json_assert "$artifacts/fastpath-apply.json" \
  'v["selected_path"] == "relay" and v["relay_available"]' \
  "fastpath rendezvous relay fallback"
ctl resource-transfer --to 11111111111111111111111111111111 --data "hello" --json \
  > "$artifacts/resource-transfer.json"
json_assert "$artifacts/resource-transfer.json" \
  'v["bytes"] == 5 and len(v["resource_id"]) == 32' \
  "resource transfer api"
ctl workflow system.status --json > "$artifacts/workflow-status.json"
json_assert "$artifacts/workflow-status.json" \
  'isinstance(v["result"], dict) and "system" in v["result"]["features"] and v["payload_bytes"] == 0' \
  "workflow call api"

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
ctl --confirm workload-action blob-store restart --idempotency-key sysint-workload-1 \
  --json > "$artifacts/workload-action-replay.json"
json_assert "$artifacts/workload-action-replay.json" \
  'v["operation_id"] == "'"$workload_operation"'" and v["state"] == "completed"' \
  "workload action idempotent replay"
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
ctl update apply --manifest-url "http://127.0.0.1:$update_port/signed-manifest.json" \
  --artifact-url "http://127.0.0.1:$update_port/artifact.bin" \
  --idempotency-key sysint-missing-confirm-update --json \
  > "$artifacts/negative-update-confirm.json" 2> "$artifacts/negative-update-confirm.err" && {
  echo "error: update apply without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-update-confirm.err"
ctl --confirm update apply --manifest-url "http://127.0.0.1:$update_port/signed-manifest.json" \
  --artifact-url "http://127.0.0.1:$update_port/artifact.bin" \
  --idempotency-key sysint-update-1 --json > "$artifacts/update-apply.json"
json_assert "$artifacts/update-apply.json" 'v["activated"] and v["stored_counter"] == 9 and v["release"]["release_id"] == "v9.0.0"' "update apply via URL"
test -f "$state/update/slots/slot-b/artifact.bin"

ctl support-bundle prepare --json > "$artifacts/support-preview.json"
json_assert "$artifacts/support-preview.json" 'v["ready_for_approval"] and len(v["artifact_names"]) >= 4' "support bundle preview"
"$support_fixture_bin" > "$artifacts/support-recipient-kem.hex"
ctl workflow support.status --json > "$artifacts/support-status.json"
support_code="$("$python_bin" - "$artifacts/support-status.json" <<'CODE'
import json, sys
payload = json.load(open(sys.argv[1], encoding="utf-8"))
print(payload["result"]["verification_code"])
CODE
)"
ctl support-inbox share --invite-file "$artifacts/support-invite.hex" --recipient-kem \
  "$(cat "$artifacts/support-recipient-kem.hex")" --json > "$artifacts/support-share.json"
json_assert "$artifacts/support-share.json" \
  "len(v[\"bundle_id\"]) == 32 and v[\"verification_code\"] == $support_code and v[\"package_size\"] > 0 and len(v[\"transport_message_hex\"]) > 100" \
  "support share package sealing"
"$python_bin" - "$artifacts/support-share.json" "$artifacts/support-message.hex" <<'PY'
import json, sys
payload = json.load(open(sys.argv[1], encoding="utf-8"))
with open(sys.argv[2], "w", encoding="utf-8") as handle:
    handle.write(payload["transport_message_hex"])
PY
ctl support-inbox submit --message-file "$artifacts/support-message.hex" --json \
  > "$artifacts/support-submit.json"
json_assert "$artifacts/support-submit.json" \
  'v["accepted"] and v["status"] == "accepted" and len(v["bundle_id"]) == 32' \
  "support submission admission"
ctl support-inbox list-bundles --reader "$support_reader" --json > "$artifacts/support-list-bundles.json"
json_assert "$artifacts/support-list-bundles.json" \
  'len(v["bundles"]) == 1 and not v["bundles"][0]["read"]' \
  "support inbox bundled submission listed"
support_bundle_id="$(json_value "$artifacts/support-share.json" bundle_id)"
ctl support-inbox read-bundle --reader "$support_reader" --bundle "$support_bundle_id" --json \
  > "$artifacts/support-read-agent.json"
json_assert "$artifacts/support-read-agent.json" \
  'v["content_untrusted"] and not v["tool_calls_allowed"] and v["read_consumed"]' \
  "support inbox authorized agent read consumes one-time grant"
ctl support-inbox read-bundle --reader "$support_reader" --bundle "$support_bundle_id" --json \
  > "$artifacts/negative-support-reread.json" 2> "$artifacts/negative-support-reread.err" && {
  echo "error: one-time support bundle read was accepted twice" >&2
  exit 1
}
ctl support-inbox revoke-reader --reader "$support_reader" --json > "$artifacts/support-revoke.json"
json_assert "$artifacts/support-revoke.json" 'v["inbox"]["authorized_readers"] == 0' \
  "support inbox revoke reader"
digest="$(json_value "$artifacts/support-preview.json" digest_hex)"
ctl support-bundle write --reviewer sysint --expected-digest "$digest" --json \
  > "$artifacts/negative-support-confirm.json" 2> "$artifacts/negative-support-confirm.err" && {
  echo "error: support bundle write without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-support-confirm.err"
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
ctl --confirm doctor --repair --json > "$artifacts/doctor-repair.json"
json_assert "$artifacts/doctor-repair.json" 'v["healthy"]' "doctor repair idempotent on clean journal"
ctl logs --max-lines 20 --json > "$artifacts/logs.json"
json_assert "$artifacts/logs.json" 'len(v["lines"]) > 0' "bounded logs"
ctl events --after-sequence 0 --json > "$artifacts/events.json"
json_assert "$artifacts/events.json" 'isinstance(v, list)' "events list"

ctl emergency-stop --reason "missing confirmation" --idempotency-key sysint-missing-confirm-stop \
  --json > "$artifacts/negative-emergency-confirm.json" 2> "$artifacts/negative-emergency-confirm.err" && {
  echo "error: emergency stop without --confirm was accepted" >&2
  exit 1
}
grep -qi "confirm" "$artifacts/negative-emergency-confirm.err"
ctl --confirm emergency-stop --reason sysint --idempotency-key sysint-emergency-1 \
  --json > "$artifacts/emergency-stop.json"
json_assert "$artifacts/emergency-stop.json" \
  'v["completed"] and v["identity_preserved"] and v["ledger_preserved"] and len(v["steps"]) >= 1' \
  "emergency stop"

echo "system-integration: checking update server, collector, ingest service, and role metrics"
http_assert "http://127.0.0.1:$update_port/healthz" 'v["role"] == "update-server" and v["status"] == "ok"' "update server health"
http_assert "http://127.0.0.1:$update_port/metrics" 'v["stats"]["requests"] >= 4 and any(m["name"] == "host_cpu_count" for m in v["metrics"])' "update server metrics"
http_assert "http://127.0.0.1:$collector_port/healthz" 'v["role"] == "telemetry-collector" and v["requests"] >= 2' "collector health"
http_assert "http://127.0.0.1:$collector_port/metrics" 'any(m["name"] == "host_cpu_count" for m in v["metrics"])' "collector metrics"
http_assert "http://127.0.0.1:$ingest_port/healthz" \
  'v["status"] == "ok" and v["admin_enabled"] and v["accepted"] == 0' \
  "telemetry ingest health"
"$python_bin" - "$ingest_port" "$admin_token_file" "$state" <<'PY'
import glob, json, sys, urllib.error, urllib.request
port = int(sys.argv[1])
token = open(sys.argv[2], encoding="utf-8").read().strip()
state = sys.argv[3]
base = f"http://127.0.0.1:{port}"

metadata_files = glob.glob(f"{state}/keystore-fallback/*/__ql_keystore_meta")
if not metadata_files:
    raise SystemExit("missing fallback keystore metadata for telemetry enrollment key")
records = json.load(open(metadata_files[0], encoding="utf-8"))
node_record = next(record for record in records if record.get("key_id") == "node")
public_key_hex = bytes(node_record["public_key"]).hex()

def request(method, path, body=None, headers=None):
    data = None if body is None else body.encode("utf-8")
    req = urllib.request.Request(base + path, data=data, method=method)
    req.add_header("Content-Type", "application/json")
    for key, value in (headers or {}).items():
        req.add_header(key, value)
    try:
        with urllib.request.urlopen(req, timeout=5) as response:
            return response.status, response.read().decode("utf-8")
    except urllib.error.HTTPError as error:
        return error.code, error.read().decode("utf-8")

enroll = json.dumps({"public_key_hex": public_key_hex, "expires_at_ms": 2000000000000})
status, _ = request("POST", "/v1/admin/enroll", enroll)
assert status == 401, f"enroll without admin token returned {status}"
status, _ = request("POST", "/v1/admin/enroll", enroll, {"x-quantlinks-admin-token": "00"})
assert status == 401, f"enroll with wrong admin token returned {status}"
status, _ = request("POST", "/v1/telemetry/submissions", "{not json")
assert status == 400, f"malformed submission returned {status}"
status, _ = request("POST", "/v1/telemetry/submissions", json.dumps({
    "credential_id": [],
    "sequence": 1,
    "submitted_at_ms": 1,
    "observations": [],
    "signature": [],
}))
assert status in (400, 401), f"unauthenticated submission returned {status}"
status, _ = request("GET", "/v1/telemetry/public/not-a-number")
assert status == 400, f"invalid public window returned {status}"
status, body = request(
    "POST",
    "/v1/admin/enroll",
    enroll,
    {"x-quantlinks-admin-token": token},
)
assert status == 201, f"valid admin enrollment returned {status}: {body}"
credential_id = json.loads(body)["credential_id"]
status, body = request(
    "POST",
    "/v1/admin/revoke",
    json.dumps({"credential_id": credential_id}),
    {"x-quantlinks-admin-token": token},
)
assert status == 200, f"valid admin revocation returned {status}: {body}"
PY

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
  sleep 0.02
done
json_assert "$artifacts/relay-diagnostics.json" \
  'v["service"]["role"] == "headless-relay" and any(m["name"] == "host_cpu_count" for m in v["metrics"])' \
  "role daemon diagnostics"
kill "$relay_pid" >/dev/null 2>&1 || true
wait "$relay_pid" 2>/dev/null || true

echo "system-integration: live field-relay role refusal matrix"
field_state="$work/state-field-relay"
field_session="$work/field-relay-session.json"
mkdir -p "$field_state"
cat > "$field_state/config.toml" <<'EOF'
[node]
role = "field-relay"
preset = "field"

[routing]
default_profile = "constrained-parcel"

[network]
allowed_routing_profiles = ["constrained-parcel"]
EOF
"$netd" --role field-relay --state-dir "$field_state" --session-file "$field_session" \
  --policy-bundle "$spectrum_policy" > "$artifacts/field-relay.log" 2>&1 &
field_pid="$!"
pids+=("$field_pid")
wait_file "$field_session" "field-relay session"
field_ready=0
for _ in $(seq 1 150); do
  if "$netctl_bin" --state-dir "$field_state" --role field-relay \
    --session-file "$field_session" workloads --json \
    > "$artifacts/field-relay-workloads.json" 2>/dev/null; then
    field_ready=1
    break
  fi
  if ! kill -0 "$field_pid" >/dev/null 2>&1; then
    echo "error: field-relay exited early" >&2
    cat "$artifacts/field-relay.log" >&2
    exit 1
  fi
  sleep 0.02
done
if [[ "$field_ready" != "1" ]]; then
  echo "error: field-relay daemon did not become ready" >&2
  cat "$artifacts/field-relay.log" >&2
  exit 1
fi
json_assert "$artifacts/field-relay-workloads.json" \
  'sorted(w["id"] for w in v["workloads"]) == ["control-plane", "dtn-custody"]' \
  "field-relay workload scope"
if "$netctl_bin" --state-dir "$field_state" --role field-relay \
  --session-file "$field_session" --confirm workload-action plugin-host start \
  --idempotency-key sysint-field-deny --json \
  > "$artifacts/field-relay-deny.json" 2> "$artifacts/field-relay-deny.err"; then
  echo "error: field-relay started a refused plugin workload" >&2
  exit 1
fi
kill "$field_pid" >/dev/null 2>&1 || true
wait "$field_pid" 2>/dev/null || true

for role in transport gateway bootstrap propagation identity; do
  output="$("$debug_dir/quantlinks-$role${exe_suffix}" --smoke)"
  if [[ "$output" != *"\"role\": \"$role\""* || "$output" != *"\"status\": \"ready\""* ]]; then
    echo "error: quantlinks-$role --smoke output invalid" >&2
    exit 1
  fi
  printf '%s\n' "$output" > "$artifacts/role-$role-smoke.json"
done

echo "system-integration: restart persistence, crash recovery, and replay rejection"
desktop_token="$(python3 -c 'import json,sys; print(json.load(open(sys.argv[1]))["bearer_token"])' "$session")"
if grep -q "$desktop_token" "$artifacts/netd.log"; then
  echo "error: launch bearer token leaked into netd log" >&2
  exit 1
fi
if grep -R -q "$desktop_token" "$artifacts/support-bundle"; then
  echo "error: launch bearer token leaked into support bundle" >&2
  exit 1
fi
if "$netd" --role desktop --state-dir "$state" --session-file "$work/second-session.json" --once \
  > "$artifacts/duplicate-daemon.json" 2> "$artifacts/duplicate-daemon.err"; then
  echo "error: second daemon acquired an already-locked state directory" >&2
  exit 1
fi
kill -9 "$netd_pid" >/dev/null 2>&1 || true
wait "$netd_pid" 2>/dev/null || true
start_netd
wait_daemon
ctl diagnostics --json > "$artifacts/diagnostics-restart.json"
json_assert "$artifacts/diagnostics-restart.json" \
  'v["update"]["active_release_id"] == "v9.0.0" and v["update"]["stored_counter"] == 9 and v["config_generation"] == 1' \
  "restart persistence after crash"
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
endpoint_id_for_state() {
  "$python_bin" - "$1" <<'PY'
import glob, hashlib, json, sys
state = sys.argv[1]
files = glob.glob(f"{state}/keystore-fallback/*/__ql_keystore_meta")
if not files:
    raise SystemExit(f"missing keystore metadata under {state}")
records = json.load(open(files[0], encoding="utf-8"))
node = next(record for record in records if record.get("key_id") == "node")
public_key = bytes(node["public_key"])
print(hashlib.sha384(b"quantlinks.mesh.endpoint.v1" + public_key).hexdigest()[:32])
PY
}
for peer in alpha beta; do
  if [[ "$peer" == "alpha" ]]; then
    peer_state="$work/state-alpha"
    peer_session="$work/alpha-bootstrap-session.json"
  else
    peer_state="$work/state-beta"
    peer_session="$work/beta-bootstrap-session.json"
  fi
  mkdir -p "$peer_state"
  cat > "$peer_state/config.toml" <<EOF
[node]
display_name = "${peer}"
EOF
  "$netd" --role desktop --state-dir "$peer_state" --session-file "$peer_session" \
    --time-unix 1800000000 >> "$artifacts/${peer}-peer.log" 2>&1 &
  bootstrap_pid=$!
  wait_file "$peer_session" "${peer} bootstrap session"
  kill "$bootstrap_pid" >/dev/null 2>&1 || true
  wait "$bootstrap_pid" 2>/dev/null || true
  peer_id="$(endpoint_id_for_state "$peer_state")"
  if [[ "$peer" == "alpha" ]]; then
    alpha_id="$peer_id"
  else
    beta_id="$peer_id"
  fi
done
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
udp_peer_ids = ["${beta_id}"]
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
udp_peer_ids = ["${alpha_id}"]
poll_interval_ms = 20
max_frames_per_poll = 256
EOF
  fi
  "$netd" --role desktop --state-dir "$peer_state" --session-file "$peer_session" \
    --time-unix 1800000000 >> "$artifacts/${peer}-peer.log" 2>&1 &
  if [[ "$peer" == "beta" ]]; then
    beta_pid="$!"
  fi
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
    sleep 0.02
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
  sleep 0.02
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

echo "system-integration: restart beta peer and verify message history persistence"
kill -9 "$beta_pid" >/dev/null 2>&1 || true
wait "$beta_pid" 2>/dev/null || true
"$netd" --role desktop --state-dir "$work/state-beta" \
  --session-file "$work/beta-session.json" --time-unix 1800000000 \
  >> "$artifacts/beta-peer.log" 2>&1 &
beta_pid="$!"
pids+=("$beta_pid")
beta_ready=0
for _ in $(seq 1 150); do
  if "$netctl_bin" --state-dir "$work/state-beta" --role desktop \
    --session-file "$work/beta-session.json" messages --json \
    > "$artifacts/beta-messages-restart.json" 2>/dev/null \
    && "$python_bin" - "$artifacts/beta-messages-restart.json" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as handle:
    data = json.load(handle)
records = data.get("messages", [])
sys.exit(0 if any(
    record.get("direction") == "inbound"
    and record.get("source") == "alpha"
    and record.get("body") == "live process hello"
    for record in records
) else 1)
PY
  then
    beta_ready=1
    break
  fi
  sleep 0.02
done
if [[ "$beta_ready" != "1" ]]; then
  echo "error: beta peer did not retain inbound message after crash restart" >&2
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
  if ! NETD_BIN="$netd" QUANTLINKS_LIVE_E2E_ARTIFACTS="$artifacts/live-e2e" ./scripts/release/live-e2e.sh; then
    mkdir -p "$artifacts/live-e2e"
    for dir in test-results playwright-report; do
      if [[ -d "$root/crates/net-ui/web/$dir" ]]; then
        rm -rf "$artifacts/live-e2e/$dir"
        cp -R "$root/crates/net-ui/web/$dir" "$artifacts/live-e2e/$dir"
      fi
    done
    exit 1
  fi
fi

echo "system-integration: all applications and services passed"

# workspace command coverage: ctl workspace
