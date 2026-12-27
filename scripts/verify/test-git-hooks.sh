#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Verify the repository git hooks fail closed on unsigned commits and accept
# DCO-signed messages.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
hook="$root/.githooks/commit-msg"
check="$root/scripts/check-dco.sh"

tmp="$(mktemp -d "${TMPDIR:-/tmp}/ql-hooks.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

printf 'unsigned contribution\n' > "$tmp/unsigned.msg"
if "$hook" "$tmp/unsigned.msg" >/dev/null 2>&1; then
  echo "error: commit-msg hook accepted a message without Signed-off-by" >&2
  exit 1
fi

printf 'signed contribution\n\nSigned-off-by: Test User <test@example.invalid>\n' > "$tmp/signed.msg"
"$hook" "$tmp/signed.msg" >/dev/null

printf 'malformed sign-off\n\nSigned-off-by: Test User\n' > "$tmp/malformed.msg"
if "$hook" "$tmp/malformed.msg" >/dev/null 2>&1; then
  echo "error: commit-msg hook accepted a malformed Signed-off-by trailer" >&2
  exit 1
fi

printf 'Merge branch feature\n' > "$tmp/merge.msg"
"$hook" "$tmp/merge.msg" >/dev/null

printf 'unsigned contribution\n' > "$tmp/history.msg"
git -C "$tmp" init -q repo
(
  cd "$tmp/repo"
  git config user.name "Hook Test"
  git config user.email "hooks@example.invalid"
  printf 'base\n' > file.txt
  git add file.txt
  git commit -q -m "base"
  base="$(git rev-parse HEAD)"
  printf 'change\n' > file.txt
  git add file.txt
  git commit -q -m "unsigned change"
  if "$check" "$base" HEAD >/dev/null 2>&1; then
    echo "error: DCO history check accepted an unsigned commit" >&2
    exit 1
  fi
  "$check" --message-file "$tmp/signed.msg" >/dev/null
)

echo "git hooks: DCO commit-msg and history checks passed"
