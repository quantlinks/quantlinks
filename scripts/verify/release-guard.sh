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
python3 - <<'GATES'
import json, pathlib, sys
manifest = json.loads(pathlib.Path("crates/node-daemon/platform-gates.json").read_text(encoding="utf-8"))
errors = []
for platform in ("linux", "macos", "windows"):
    caps = manifest.get("platforms", {}).get(platform, {})
    for capability in ("vpn", "media"):
        entry = caps.get(capability)
        if not isinstance(entry, dict):
            errors.append(f"{platform}.{capability} missing from platform-gates.json")
            continue
        if entry.get("open") is True:
            evidence = entry.get("evidence")
            if not isinstance(evidence, dict) or any(
                not isinstance(evidence.get(k), str) or not evidence[k].strip()
                for k in ("reviewer", "date", "build", "record")
            ):
                errors.append(f"{platform}.{capability} is open without recorded evidence")
        elif entry.get("open") is not False:
            errors.append(f"{platform}.{capability} open must be boolean")
if errors:
    print("platform-gates: failed", file=sys.stderr)
    for error in errors:
        print(f"  - {error}", file=sys.stderr)
    sys.exit(1)
print("platform-gates: closed capabilities and recorded evidence validated")
GATES
cargo test --locked -p quantlinks-net-release --test phase23_release
cargo test --locked -p quantlinks-net-release --test phase35_release_signing
cargo test --locked -p quantlinks-net-release --test phase28_update_server
cargo test --locked -p quantlinks-net-release --test phase34_release_process
cargo test --locked -p quantlinks-net-obs --test phase28_collector
cargo test --locked -p quantlinks-node-daemon --test phase28_roles
