#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
set -euo pipefail

signoff_pattern='^Signed-off-by: .+ <[^<>@ ]+@[^<> ]+>$'

usage() {
  echo "Usage: scripts/check-dco.sh <base-sha> [head-ref]" >&2
  echo "       scripts/check-dco.sh --message-file <path>" >&2
}

if [[ "${1:-}" == "--message-file" ]]; then
  if [[ $# -ne 2 || ! -f "$2" ]]; then
    usage
    exit 2
  fi
  message="$(cat "$2")"
  if ! grep -qE "$signoff_pattern" <<< "$message"; then
    echo "error: commit message lacks a DCO Signed-off-by trailer" >&2
    echo "  subject: $(head -n 1 "$2")" >&2
    echo "All commits must be signed off with 'git commit -s' (see CONTRIBUTING.md)." >&2
    exit 1
  fi
  exit 0
fi

base="${1:-}"
head="${2:-HEAD}"

if [[ -z "$base" ]]; then
  usage
  exit 2
fi

git rev-parse --verify "$base^{commit}" >/dev/null
git rev-parse --verify "$head^{commit}" >/dev/null

missing=0
while IFS= read -r sha; do
  message="$(git log -1 --format=%B "$sha")"
  if ! grep -qE "$signoff_pattern" <<< "$message"; then
    echo "error: commit $sha lacks a DCO Signed-off-by trailer" >&2
    git log -1 --format='  subject: %s' "$sha" >&2
    missing=1
  fi
done < <(git rev-list --no-merges "$base..$head")

if [[ "$missing" -ne 0 ]]; then
  echo "All commits must be signed off with 'git commit -s' (see CONTRIBUTING.md)." >&2
  exit 1
fi

echo "DCO: all commits in $base..$head are signed off"
