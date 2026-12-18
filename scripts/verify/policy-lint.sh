#!/usr/bin/env bash
# Stage 7: country enum/branch lint and policy-bundle conformance.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

python3 scripts/verify/check-kani-compat.py
python3 scripts/verify/check-country-branches.py
cargo test --locked -p net-policy --test policy
cargo test --locked -p net-verification --test conformance
