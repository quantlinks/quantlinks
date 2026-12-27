#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Privileged Linux integration lane: netns/veth loss-latency transfer, live
# loopback QUIC/TLS, resolver wiring, and TUN device checks where available.
# Cargo builds and tests run as the invoking user; sudo is used only for
# ip/netns commands so Swatinem/rust-cache never sees root-owned target files.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

priv() {
  if [[ "$(id -u)" -eq 0 ]]; then
    "$@"
  elif command -v sudo >/dev/null 2>&1; then
    sudo -n -- "$@"
  else
    echo "error: $* requires root or sudo" >&2
    exit 1
  fi
}

if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: linux-integration.sh requires Linux" >&2
  exit 1
fi
for tool in ip tc python3 cargo; do
  if ! command -v "$tool" >/dev/null 2>&1; then
    echo "error: $tool is required for Linux privileged integration" >&2
    exit 1
  fi
done

echo "linux-integration: running netns loss/latency transfer smoke"
priv ip netns list >/dev/null
./scripts/netns-smoke.sh

echo "linux-integration: live loopback QUIC/TLS and DoQ/resolver integration tests"
cargo test --locked -p quantlinks-net-transport-io --test phase26_live_transport
cargo test --locked -p quantlinks-net-resolver --test phase26_dns_wire
cargo test --locked -p quantlinks-net-transport-io --test phase26_doq

if [[ -c /dev/net/tun ]]; then
  echo "linux-integration: /dev/net/tun present; running TUN compatibility tests"
  cargo test --locked -p quantlinks-net-vpn --test phase26_wintun_wiring
else
  echo "linux-integration: /dev/net/tun unavailable in this runner; TUN device probe skipped (no claim of TUN execution)"
fi

echo "linux-integration: privileged netns/TUN/resolver lane passed"
