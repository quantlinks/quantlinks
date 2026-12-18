#!/usr/bin/env bash
# Stage 2: Kani formal verification harnesses for net-transport-proto, net-auth,
# and net-blobs.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if ! command -v cargo-kani >/dev/null 2>&1 && ! cargo kani --version >/dev/null 2>&1; then
  echo "error: Kani is required (cargo install kani-verifier --version 0.68.0 --locked)" >&2
  exit 1
fi

for crate in net-transport-proto net-auth net-blobs; do
  echo "kani: checking proofs for ${crate}"
  cargo kani -p "$crate"
done
