#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Scan every Cargo and pnpm lockfile with OSV-Scanner using the reviewed
# exception policy in osv-scanner.toml.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if ! command -v osv-scanner >/dev/null 2>&1; then
  echo "error: osv-scanner is required for the OSV dependency scan" >&2
  exit 1
fi

osv-scanner scan source --recursive --config osv-scanner.toml .
