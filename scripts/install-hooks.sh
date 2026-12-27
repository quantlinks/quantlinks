#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit .githooks/commit-msg
echo "Installed git hooks from .githooks/"
