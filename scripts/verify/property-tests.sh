#!/usr/bin/env bash
# Stage 2: Bolero property tests for transport control, UCAN attenuation, and
# SHA-384 Merkle bitfields.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

export BOLERO_RANDOM_SEED="${BOLERO_RANDOM_SEED:-15485863}"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target/property-tests}"
if command -v cargo-nextest >/dev/null 2>&1; then
  cargo nextest run --locked --manifest-path property-tests/Cargo.toml
else
  cargo test --locked --manifest-path property-tests/Cargo.toml
fi
