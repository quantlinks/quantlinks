#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 1/2: ThreadSanitizer over IPC, API streaming, observability, and
# supervisor worker pools on Linux nightly.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

target="${TSAN_TARGET:-x86_64-unknown-linux-gnu}"
if [[ "$(uname -s)" != "Linux" ]]; then
  echo "error: ThreadSanitizer run requires Linux (current host $(uname -s))" >&2
  exit 1
fi
if [[ "${TSAN_SKIP_TOOLCHECK:-0}" != "1" ]]; then
  if ! rustup run nightly rustc --version >/dev/null 2>&1; then
    echo "error: nightly toolchain with rust-src is required for ThreadSanitizer" >&2
    exit 1
  fi
fi
installed_targets="$(rustup target list --installed --toolchain nightly)"
if ! grep -Fqx "${target}" <<< "$installed_targets"; then
  echo "error: nightly target ${target} is not installed" >&2
  exit 1
fi

export RUSTFLAGS="${RUSTFLAGS:-} -Zsanitizer=thread"
export TSAN_OPTIONS="${TSAN_OPTIONS:-halt_on_error=1 second_deadlock_stack=1}"

cargo +nightly test --locked -Zbuild-std --target "$target" \
  -p quantlinks-net-local-ipc -p quantlinks-net-api -p quantlinks-net-obs -p quantlinks-net-supervisor --tests
