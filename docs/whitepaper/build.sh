#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/../.."

if ! command -v typst >/dev/null 2>&1; then
  echo "error: typst 0.15.1 is required to build the whitepaper" >&2
  exit 1
fi

output="${1:-docs/quantlinks-whitepaper.pdf}"

typst compile \
  --root . \
  --ignore-system-fonts \
  --creation-timestamp 1797379200 \
  docs/whitepaper/quantlinks-whitepaper.typ \
  "$output"
