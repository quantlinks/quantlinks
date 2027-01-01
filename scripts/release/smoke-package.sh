#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Smoke-test staged packages without requiring network access or privileges.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: scripts/release/smoke-package.sh <dist-dir>" >&2
  exit 2
fi

dist="$1"
binary_dir="$dist/bin"
binaries=(
  netd netctl quantlinks-access net-release quantlinks-desktop
  quantlinks-transport quantlinks-relay quantlinks-gateway quantlinks-bootstrap
  quantlinks-propagation quantlinks-identity quantlinks-update-server
  quantlinks-telemetry-collector quantlinks-telemetry-ingest quantlinks-policy-sign
  quantlinks-media quantlinks-tun-helper
)
for binary in "${binaries[@]}"; do
  if [[ ! -x "$binary_dir/$binary" ]]; then
    echo "error: missing executable $binary_dir/$binary" >&2
    exit 1
  fi
  if [[ "$binary" == "netctl" ]]; then
    "$binary_dir/$binary" help >/dev/null
  else
    "$binary_dir/$binary" --help >/dev/null
  fi
done
help_text="$("$binary_dir/netctl" help)"
if [[ "$help_text" != *"Usage:"* ]]; then
  echo "error: netctl help output missing usage" >&2
  exit 1
fi
for role in transport relay gateway bootstrap propagation identity; do
  role_out="$("$binary_dir/quantlinks-$role" --smoke)"
  if ! python3 -c 'import json, sys
data = json.loads(sys.argv[1])
raise SystemExit(0 if data.get("role") == sys.argv[2] and data.get("status") == "ready" else 1)' "$role_out" "$role"; then
    echo "error: quantlinks-$role --smoke output invalid: $role_out" >&2
    exit 1
  fi
done
for service_role in update-server telemetry-collector telemetry-ingest; do
  service_out="$("$binary_dir/quantlinks-$service_role" --smoke)"
  if ! python3 -c 'import json, sys
data = json.loads(sys.argv[1])
raise SystemExit(0 if data.get("role") == sys.argv[2] and data.get("status") == "ready" else 1)' "$service_out" "$service_role"; then
    echo "error: quantlinks-$service_role --smoke output invalid: $service_out" >&2
    exit 1
  fi
done
if [[ -d "$dist/Quantlinks.app" ]]; then
  for required in \
    Quantlinks.app/Contents/Info.plist \
    Quantlinks.app/Contents/MacOS/quantlinks-desktop \
    Quantlinks.app/Contents/MacOS/quantlinks-access \
    Quantlinks.app/Contents/MacOS/quantlinks-media \
    Quantlinks.app/Contents/Library/LaunchDaemons/org.quantlinks.netd.plist \
    Quantlinks.app/Contents/Library/LaunchDaemons/org.quantlinks.tun-helper.plist \
    Quantlinks.app/Contents/Helpers/quantlinks-daemon-registrar \
    Quantlinks.app/Contents/Helpers/register-daemon.sh \
    share/quantlinks/launchd/org.quantlinks.netd.plist \
    share/quantlinks/launchd/org.quantlinks.tun-helper.plist \
    share/quantlinks/licenses/LICENSE \
    share/quantlinks/licenses/LICENSE-DOCS \
    share/quantlinks/docs/site; do
    if [[ ! -e "$dist/$required" ]]; then
      echo "error: missing staged asset $dist/$required" >&2
      exit 1
    fi
  done
elif [[ -d "$dist/share/quantlinks/windows" ]]; then
  for required in \
    share/quantlinks/windows/Install-NetdService.ps1 \
    share/quantlinks/windows/quantlinks.nsi \
    share/quantlinks/licenses/LICENSE \
    share/quantlinks/licenses/LICENSE-DOCS \
    share/quantlinks/docs/site; do
    if [[ ! -e "$dist/$required" ]]; then
      echo "error: missing staged asset $dist/$required" >&2
      exit 1
    fi
  done
elif [[ -d "$dist/share" ]]; then
  for required in \
    share/applications/quantlinks.desktop \
    share/mime/packages/quantlinks-p2p.xml \
    share/icons/hicolor/256x256/apps/quantlinks.png \
    share/quantlinks/systemd/quantlinks-netd.service \
    share/quantlinks/systemd/quantlinks-relay.service \
    share/quantlinks/systemd/quantlinks-gateway.service \
    share/quantlinks/licenses/LICENSE \
    share/quantlinks/docs/site; do
    if [[ ! -e "$dist/$required" ]]; then
      echo "error: missing staged asset $dist/$required" >&2
      exit 1
    fi
  done
fi
if command -v readelf >/dev/null 2>&1; then
  sections="$(readelf -S "$binary_dir/netd")"
  if [[ "$sections" != *"dep-v0"* ]]; then
    echo "error: netd lacks cargo-auditable .dep-v0 metadata section" >&2
    exit 1
  fi
fi
if command -v dpkg-deb >/dev/null 2>&1; then
  for deb in "$dist"/*.deb; do
    [[ -e "$deb" ]] || continue
    dpkg-deb --info "$deb" >/dev/null
    deb_contents="$(dpkg-deb --contents "$deb")"
    grep -q 'usr/bin/netd' <<<"$deb_contents"
    grep -q 'usr/bin/quantlinks-access' <<<"$deb_contents"
    grep -q 'quantlinks.desktop' <<<"$deb_contents"
  done
fi
if command -v rpm >/dev/null 2>&1; then
  for rpm in "$dist"/*.rpm; do
    [[ -e "$rpm" ]] || continue
    rpm -qip "$rpm" >/dev/null
  done
fi
echo "package smoke test passed for $dist"
