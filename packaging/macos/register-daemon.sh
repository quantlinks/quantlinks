#!/usr/bin/env bash
# Registers or unregisters the bundled LaunchDaemon through SMAppService.
set -euo pipefail

helper_dir="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
registrar="$helper_dir/quantlinks-daemon-registrar"
action="${1:-register}"

if [[ ! -x "$registrar" ]]; then
  echo "error: missing SMAppService registrar helper at $registrar" >&2
  exit 1
fi

exec "$registrar" "$action"
