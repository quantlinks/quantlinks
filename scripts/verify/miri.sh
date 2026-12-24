#!/usr/bin/env bash
# Stage 1: Miri undefined-behaviour checks over pure boundary models.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if ! rustup run nightly cargo miri --version >/dev/null 2>&1; then
  echo "error: nightly miri component is required (rustup component add miri --toolchain nightly)" >&2
  exit 1
fi

export MIRIFLAGS="${MIRIFLAGS:--Zmiri-disable-isolation -Zmiri-strict-provenance}"

cargo +nightly miri test --locked -p quantlinks-net-transport-proto --test fuzz_smoke
cargo +nightly miri test --locked -p quantlinks-net-auth --test miri_model
cargo +nightly miri test --locked -p quantlinks-net-blobs --test miri_model
cargo +nightly miri test --locked -p quantlinks-net-vpn --test miri_model
cargo +nightly miri test --locked -p quantlinks-net-constrained --test miri_model
