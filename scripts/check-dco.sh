#!/usr/bin/env bash
set -euo pipefail

base="${1:-}"
head="${2:-HEAD}"

if [[ -z "$base" ]]; then
  echo "Usage: scripts/check-dco.sh <base-sha> [head-ref]" >&2
  exit 2
fi

git rev-parse --verify "$base^{commit}" >/dev/null
git rev-parse --verify "$head^{commit}" >/dev/null

missing=0
while IFS= read -r sha; do
  message="$(git log -1 --format=%B "$sha")"
  if ! grep -qE '^Signed-off-by: .+ <[^<>@ ]+@[^<> ]+>$' <<< "$message"; then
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
