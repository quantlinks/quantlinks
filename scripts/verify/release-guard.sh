#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Release guard checks shared by CI, cut-release preflight, and release.yml.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

./scripts/lint.sh deny
./scripts/lint.sh docs
./scripts/lint.sh policy
cargo run --quiet --locked -p quantlinks-net-verification --bin quantlinks-verify -- conformance --vectors docs/vectors
python3 scripts/verify/check-release-process.py
python3 scripts/release/publish-crates.py --verify-package >/dev/null
python3 scripts/verify/check-release-signing.py
cargo test --locked -p quantlinks-net-release --test phase23_release
cargo test --locked -p quantlinks-net-release --test phase35_release_signing
cargo test --locked -p quantlinks-net-release --test phase28_update_server
cargo test --locked -p quantlinks-net-release --test phase34_release_process
cargo test --locked -p quantlinks-net-obs --test phase28_collector
cargo test --locked -p quantlinks-node-daemon --test phase28_roles
