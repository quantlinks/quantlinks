#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

git config core.hooksPath .githooks
chmod +x .githooks/pre-commit .githooks/commit-msg
echo "Installed git hooks from .githooks/"
