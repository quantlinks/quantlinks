#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 2: Kani formal verification harnesses for transport control, auth,
# blobs bitfields, and E0 parcel/SCHC headers.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

KANI_VERSION="${KANI_VERSION:-0.68.0}"
# Kani 0.68.0 bundles nightly-2026-08-21 (rustc 1.100.0-nightly). Keep this in
# sync with check-kani-compat.py and the toolchain install below.
KANI_RUST_VERSION="1.100.0"
export KANI_VERSION KANI_RUST_VERSION

python3 scripts/verify/check-kani-compat.py

if ! command -v cargo-kani >/dev/null 2>&1 && ! cargo kani --version >/dev/null 2>&1; then
  echo "error: Kani is required (cargo install kani-verifier --version ${KANI_VERSION} --locked)" >&2
  exit 1
fi

# Kani injects a synthetic #[macro_use] extern crate override into local
# crates; allow that lint under Kani despite the workspace's deny.
export RUSTFLAGS="-A macro-use-extern-crate${RUSTFLAGS:+ $RUSTFLAGS}"

for crate in quantlinks-net-transport-proto quantlinks-net-auth quantlinks-net-blobs quantlinks-net-constrained; do
  echo "kani: checking proofs for ${crate}"
  cargo kani -p "$crate"
done
