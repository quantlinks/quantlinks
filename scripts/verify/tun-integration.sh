#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Privileged TUN lane: fail when the OS device cannot open and pass a packet.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

run_privileged() {
  case "$(uname -s)" in
    MINGW*|MSYS*|CYGWIN*)
      # GitHub's Windows runner is already elevated; there is no sudo.
      "$@"
      ;;
    *)
      if [[ "$(id -u)" -eq 0 ]]; then
        "$@"
      elif command -v sudo >/dev/null 2>&1; then
        sudo -n -- "$@"
      else
        echo "error: this TUN lane requires root or passwordless sudo ($*)" >&2
        exit 1
      fi
      ;;
  esac
}

case "$(uname -s)" in
  Linux)
    if [[ ! -c /dev/net/tun ]]; then
      echo "error: /dev/net/tun is unavailable; privileged TUN lane must fail" >&2
      exit 1
    fi
    build=(cargo test --locked -p quantlinks-net-vpn --test real_tun --no-run --message-format=json)
    ;;
  Darwin)
    build=(cargo test --locked -p quantlinks-net-vpn --test real_tun --no-run --message-format=json)
    ;;
  MINGW*|MSYS*|CYGWIN*)
    build=(cargo test --locked -p quantlinks-net-vpn --features wintun-embed --test real_tun --no-run --message-format=json)
    ;;
  *)
    echo "error: unsupported platform $(uname -s) for privileged TUN lane" >&2
    exit 1
    ;;
esac

binary="$("${build[@]}" | python3 -c 'import json,sys
binary = ""
for line in sys.stdin:
    try:
        m = json.loads(line)
    except json.JSONDecodeError:
        continue
    if not binary and m.get("executable") and m.get("target", {}).get("name") == "real_tun":
        binary = m["executable"]
if binary:
    print(binary)')"
[[ -x "$binary" ]] || { echo "error: real_tun test binary was not produced" >&2; exit 1; }
case "$(uname -s)" in
  MINGW*|MSYS*|CYGWIN*)
    dll="${WINTUN_DLL_PATH:-}"
    if [[ -z "$dll" || ! -f "$dll" ]]; then
      echo "error: WINTUN_DLL_PATH must point to an architecture-matched wintun.dll" >&2
      exit 1
    fi
    cp "$dll" "$(dirname "$binary")/wintun.dll"
    ;;
esac

output="$(run_privileged "$binary" --ignored --nocapture)" || {
  echo "$output" >&2
  exit 1
}
echo "$output"
grep -q "1 passed" <<<"$output" || { echo "error: real TUN packet test did not report success" >&2; exit 1; }
echo "tun-integration: real TUN device opened and passed packets"
