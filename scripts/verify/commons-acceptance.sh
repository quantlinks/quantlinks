#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 8: clean-checkout offline commons acceptance.
# Runs with no vendor account, no external service, and no pre-populated state.
set -euo pipefail
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"

if [[ -n "${COMMONS_SOURCE_DIR:-}" ]]; then
  source_root="$COMMONS_SOURCE_DIR"
  work="$source_root"
  cleanup_source=""
else
  cleanup_source="$(mktemp -d "${TMPDIR:-/tmp}/ql-commons-src.XXXXXX")"
  git -C "$root" archive HEAD | tar -x -C "$cleanup_source"
  source_root="$cleanup_source"
  work="$cleanup_source"
fi
tmp="$(mktemp -d "${TMPDIR:-/tmp}/ql-commons.XXXXXX")"
cleanup() {
  rm -rf "$tmp"
  if [[ -n "$cleanup_source" ]]; then
    rm -rf "$cleanup_source"
  fi
}
trap cleanup EXIT

export CARGO_TARGET_DIR="${COMMONS_TARGET_DIR:-${root}/target/commons}"
export CARGO_INCREMENTAL=0
export LC_ALL=C TZ=UTC

echo "commons: fetching locked dependencies (no account or custom registry)"
(cd "$work" && cargo fetch --locked >/dev/null)
export CARGO_NET_OFFLINE=true

echo "commons: building offline from clean checkout"
(
  cd "$work"
  cargo build --locked --offline -p quantlinks-node-daemon -p quantlinks-netctl -p quantlinks-net-verification >/dev/null
)
netd="$CARGO_TARGET_DIR/debug/netd"
netctl="$CARGO_TARGET_DIR/debug/netctl"
verify="$CARGO_TARGET_DIR/debug/quantlinks-verify"
for binary in "$netd" "$netctl" "$verify"; do
  if [[ ! -x "$binary" ]]; then
    echo "error: missing built binary $binary" >&2
    exit 1
  fi
done

echo "commons: running every role offline (field relay requires signed spectrum policy)"
for role in desktop headless-relay appliance ci; do
  state="$tmp/state-$role"
  "$netd" --role "$role" --state-dir "$state" --socket "$tmp/s-$role" \
    --session-file "$tmp/$role-session.json" --once > "$tmp/$role.out" 2> "$tmp/$role.err"
  if ! grep -q "\"role\":\"$role\"" "$tmp/$role.out"; then
    echo "error: $role did not return its status from local API" >&2
    exit 1
  fi
  if grep -q '"error"' "$tmp/$role.out"; then
    echo "error: $role status returned an error" >&2
    exit 1
  fi
done
if "$netd" --role field-relay --state-dir "$tmp/state-field" --socket "$tmp/s-field" \
  --session-file "$tmp/field-session.json" --once > "$tmp/field.out" 2> "$tmp/field.err"; then
  echo "error: field-relay should fail closed without a signed spectrum policy bundle" >&2
  exit 1
fi
if ! grep -q "spectrum policy" "$tmp/field.err"; then
  echo "error: field-relay refusal did not cite signed spectrum policy" >&2
  exit 1
fi

echo "commons: offline identity, telemetry-disabled, direct two-peer, and role-matrix tests"
(
  cd "$work"
  cargo test --locked --offline -p quantlinks-net-verification --test commons >/dev/null
)

echo "commons: conformance vectors against clean reference build"
"$verify" conformance --vectors "$work/docs/vectors" >/dev/null

echo "commons: fork-rename build + conformance"
fork="$tmp/fork"
FORK_SOURCE_DIR="$work" "$work/scripts/release/fork-rename.sh" acme "$fork" >/dev/null
if ! grep -q "acme" "$fork/packaging/README.md"; then
  echo "error: fork rename did not rewrite packaging identifiers" >&2
  exit 1
fi
# The fork changes identifiers and packaging but not third-party dependency
# versions; share the base target dir so unchanged third-party artifacts are
# reused while changed workspace crates still rebuild by fingerprint.
(
  cd "$fork"
  cargo build --locked --offline -p quantlinks-net-verification >/dev/null
)
"$CARGO_TARGET_DIR/debug/quantlinks-verify" conformance --vectors "$fork/docs/vectors" >/dev/null

echo "commons: dependency licence gate rejects banned input"
(cd "$work" && python3 scripts/verify/cargo-policy.py >/dev/null)
printf '[[package]]\nname = "ring"\nversion = "0.17.0"\n' > "$tmp/bad.lock"
if python3 "$work/scripts/verify/cargo-policy.py" --lockfile "$tmp/bad.lock" >/dev/null 2>&1; then
  echo "error: dependency policy gate accepted banned ring dependency" >&2
  exit 1
fi
if command -v cargo-deny >/dev/null 2>&1; then
  (cd "$work" && CARGO_NET_OFFLINE=true ./scripts/lint.sh deny >/dev/null)
else
  echo "error: cargo-deny is required for the commons licence gate" >&2
  exit 1
fi

echo "commons: DCO gate rejects unsigned and accepts signed contribution"
dco="$tmp/dco"
git init -q "$dco"
(
  cd "$dco"
  git config user.name "Commons Acceptance"
  git config user.email "commons@example.invalid"
  printf 'base\n' > file.txt
  git add file.txt
  git commit -q -m "base"
  base="$(git rev-parse HEAD)"
  printf 'change\n' > file.txt
  git add file.txt
  git commit -q -m "unsigned contribution"
  if "$work/scripts/check-dco.sh" "$base" HEAD >/dev/null 2>&1; then
    echo "error: DCO gate accepted unsigned commit" >&2
    exit 1
  fi
  git commit -q --amend -s --no-edit
  "$work/scripts/check-dco.sh" "$base" HEAD >/dev/null
)

echo "commons: offline/no-account acceptance passed"
