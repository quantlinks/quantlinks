#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Local development workflow: build and run from the current branch, and remove
# generated artifacts that should never be committed.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$root"

exe_suffix=""
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) exe_suffix=".exe" ;;
esac

usage() {
  cat <<'EOF'
Usage: scripts/dev.sh [command] [options]

Build and run the current development branch without installing release assets,
using isolated state under .dev/ (ignored by git). With no command, dev.sh
builds the frontend and every workspace binary, then runs:

  netd --role desktop --web --web-port 9443 --state-dir .dev/state-desktop

Commands:
  build [--release] [--desktop] [--no-frontend]
      Build the shared frontend bundle and all workspace binaries (including
      netd, netctl, and every role binary). --desktop also builds the Tauri
      desktop shell into target/desktop/.

  run [--release] [--no-build] [--role ROLE] [--state-dir DIR]
      [--web-port PORT] [--no-web] [--no-open] [-- <netd args>]
      Build (unless --no-build) and run netd in the foreground from this branch.
      Defaults to role desktop with loopback web admin on port 9443 and state
      directory .dev/state-<role>. For web mode, waits for the launch session,
      prints the authenticated per-launch URL, and opens it in the default
      browser unless --no-open is passed. Pass netd-specific flags after --.

  desktop [--release] [--no-build] [--role ROLE] [--state-dir DIR]
      [-- <desktop args>]
      Build and run the Tauri desktop shell against a local netd state directory.
      Defaults to role desktop and state directory .dev/state-<role>.

  stop
      Stop a netd process started by "dev.sh run" in web mode and clear its
      stale dev lock/socket files.

  clean [--dry-run] [--all]
      Remove local/runtime/test artifacts that should not be committed. Defaults
      to deleting .dev/, Playwright/test output, fuzz corpus/artifacts, Python
      caches, generated frontend files, and auxiliary integration/test build
      directories under target/ (system-integration, kani, commons, benchmarks,
      supply-chain, hardware, repro, desktop diagnostic checks, temp). --all
      also removes the main Cargo target directories, node_modules, and Tauri
      generated/build directories.
EOF
}

require_command() {
  if ! command -v "$1" >/dev/null 2>&1; then
    printf 'error: %s is required for this command\n' "$1" >&2
    printf 'hint: run ./scripts/install-dev-tools.sh --lint to install missing tools, or ./scripts/check-dev-tools.sh --all for install hints\n' >&2
    exit 1
  fi
}

branch_name() {
  git rev-parse --abbrev-ref HEAD 2>/dev/null || printf 'detached'
}

workspace_target_dir() {
  printf '%s' "${CARGO_TARGET_DIR:-$root/target}"
}

build_frontend() {
  require_command node
  require_command pnpm
  (
    cd "$root/crates/net-ui/web"
    if [[ ! -d node_modules ]]; then
      pnpm install --frozen-lockfile
    fi
    pnpm run build
    pnpm run lint
    pnpm run typecheck
  )
}

build_workspace() {
  require_command cargo
  if [[ "$(uname -s)" == "Linux" ]]; then
    if ! command -v pkg-config >/dev/null 2>&1 || ! pkg-config --exists alsa; then
      printf 'error: Linux media support needs ALSA development files (libasound2-dev or alsa-lib-devel) and pkg-config; run ./scripts/install-dev-tools.sh --core\n' >&2
      exit 1
    fi
  fi
  local release="$1"
  local args=(build --locked --workspace)
  if [[ "$release" == "1" ]]; then
    args+=(--release)
  fi
  CARGO_TARGET_DIR="$(workspace_target_dir)" cargo "${args[@]}"
  local media_args=(build --locked --manifest-path "$root/crates/quantlinks-media/Cargo.toml")
  if [[ "$release" == "1" ]]; then
    media_args+=(--release)
  fi
  CARGO_TARGET_DIR="$(workspace_target_dir)" cargo "${media_args[@]}"
}

build_desktop() {
  require_command cargo
  local release="$1"
  local args=(build --locked --manifest-path "$root/crates/net-ui/src-tauri/Cargo.toml")
  if [[ "$release" == "1" ]]; then
    args+=(--release)
  fi
  CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target/desktop}" cargo "${args[@]}"
}

profile_dir() {
  if [[ "$1" == "1" ]]; then
    printf 'release'
  else
    printf 'debug'
  fi
}

cmd_build() {
  local release=0 desktop=0 frontend=1
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --release) release=1 ;;
      --desktop) desktop=1 ;;
      --no-frontend) frontend=0 ;;
      -h | --help)
        usage
        exit 0
        ;;
      *)
        printf 'error: unknown build option %s\n' "$1" >&2
        exit 2
        ;;
    esac
    shift
  done
  echo "dev: building $(branch_name) from $root"
  if [[ "$frontend" == "1" ]]; then
    build_frontend
  fi
  build_workspace "$release"
  if [[ "$desktop" == "1" ]]; then
    build_desktop "$release"
  fi
  local profile target
  profile="$(profile_dir "$release")"
  target="$(workspace_target_dir)"
  if [[ ! -x "$target/$profile/netd$exe_suffix" ]]; then
    printf 'error: expected %s/%s/netd%s after build\n' "$target" "$profile" "$exe_suffix" >&2
    exit 1
  fi
  echo "dev: built $target/$profile/netd$exe_suffix"
  echo "dev: built $target/$profile/netctl$exe_suffix"
  if [[ "$desktop" == "1" ]]; then
    echo "dev: built ${CARGO_TARGET_DIR:-$root/target/desktop}/$profile/quantlinks-desktop$exe_suffix"
  fi
}


start_tun_helper() {
  local profile="$1" target="$2"
  local helper="$target/$profile/quantlinks-tun-helper$exe_suffix"
  local socket="$root/.dev/tun-helper.sock"
  local pidfile="$root/.dev/tun-helper.pid"
  local log="$root/.dev/tun-helper.log"
  mkdir -p "$root/.dev"
  if [[ -S "$socket" && -f "$pidfile" ]]; then
    local pid
    pid="$(cat "$pidfile" 2>/dev/null || true)"
    if [[ "$pid" =~ ^[0-9]+$ ]] && kill -0 "$pid" >/dev/null 2>&1; then
      export QUANTLINKS_TUN_HELPER="$socket"
      return 0
    fi
  fi
  if [[ ! -x "$helper" ]]; then
    printf 'warning: %s is missing; VPN connect needs a running quantlinks-tun-helper at %s\n' "$helper" "$socket" >&2
    return 0
  fi
  local -a runner=()
  if [[ "$(id -u)" != "0" ]]; then
    if ! command -v sudo >/dev/null 2>&1; then
      printf 'warning: root or sudo is required to start quantlinks-tun-helper for VPN connect\n' >&2
      return 0
    fi
    runner=(sudo)
  fi
  echo "dev: starting privileged TUN helper ($helper); sudo may prompt"
  rm -f "$socket"
  "${runner[@]}" "$helper" --endpoint "$socket" --allow "$(id -un)" >"$log" 2>&1 &
  local helper_pid=$!
  printf '%s\n' "$helper_pid" > "$pidfile"
  for _attempt in $(seq 1 100); do
    if [[ -S "$socket" ]]; then
      export QUANTLINKS_TUN_HELPER="$socket"
      return 0
    fi
    if ! kill -0 "$helper_pid" >/dev/null 2>&1; then
      break
    fi
    sleep 0.1
  done
  printf 'warning: quantlinks-tun-helper did not start; see %s\n' "$log" >&2
  return 0
}

cmd_run() {
  local release=0 no_build=0 web=1 open_browser=1 web_port=9443 role=desktop state_dir=""
  local -a passthrough=()
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --release) release=1 ;;
      --no-build) no_build=1 ;;
      --no-web) web=0 ;;
      --no-open) open_browser=0 ;;
      --role)
        shift
        role="${1:?--role requires a value}"
        ;;
      --web-port)
        shift
        web_port="${1:?--web-port requires a value}"
        ;;
      --state-dir)
        shift
        state_dir="${1:?--state-dir requires a value}"
        ;;
      --)
        shift
        passthrough=("$@")
        break
        ;;
      -h | --help)
        usage
        exit 0
        ;;
      *)
        printf 'error: unknown run option %s (use -- to pass netd flags)\n' "$1" >&2
        exit 2
        ;;
    esac
    shift
  done
  if [[ -z "$state_dir" ]]; then
    state_dir="$root/.dev/state-$role"
  fi
  if [[ "$no_build" == "0" ]]; then
    echo "dev: building $(branch_name) before running netd"
    build_frontend
    build_workspace "$release"
  fi
  local profile binary target
  profile="$(profile_dir "$release")"
  target="$(workspace_target_dir)"
  binary="$target/$profile/netd$exe_suffix"
  if [[ ! -x "$binary" ]]; then
    printf 'error: %s is missing; run ./scripts/dev.sh build first\n' "$binary" >&2
    exit 1
  fi
  mkdir -p "$state_dir"
  start_tun_helper "$profile" "$target"
  local -a args=(--role "$role")
  if [[ "$release" == "0" ]]; then
    args+=(--dev-gates)
  fi
  if [[ "${QUANTLINKS_DEV_HOST_NETWORK:-0}" != "1" ]]; then
    args+=(--no-host-network)
  fi
  if [[ "$web" == "1" ]]; then
    args+=(--web --web-port "$web_port")
  fi
  args+=(--state-dir "$state_dir")
  if [[ "${#passthrough[@]}" -gt 0 ]]; then
    args+=("${passthrough[@]}")
  fi
  echo "dev: branch=$(branch_name) binary=$binary role=$role state=$state_dir"
  if [[ "$web" != "1" ]]; then
    exec "$binary" "${args[@]}"
  fi
  require_command python3
  local session_file="$state_dir/netd-session.json"
  local lock_file="$state_dir/netd.lock"
  local pidfile="$root/.dev/netd.pid"
  mkdir -p "$root/.dev"
  if [[ -f "$lock_file" ]]; then
    local lock_pid
    lock_pid="$(cat "$lock_file" 2>/dev/null || true)"
    if [[ "$lock_pid" =~ ^[0-9]+$ ]] && kill -0 "$lock_pid" >/dev/null 2>&1; then
      printf 'error: netd already running for %s (pid %s); run ./scripts/dev.sh stop first\n' "$state_dir" "$lock_pid" >&2
      exit 1
    fi
    rm -f "$lock_file"
  fi
  rm -f "$session_file" "$pidfile" "$state_dir"/netd-*.sock
  "$binary" "${args[@]}" &
  local child=$!
  local interrupted=0
  printf '%s\n%s\n' "$child" "$state_dir" > "$pidfile"
  trap 'interrupted=1; kill "$child" >/dev/null 2>&1 || true' INT TERM
  trap 'kill "$child" >/dev/null 2>&1 || true; rm -f "$pidfile"' EXIT
  local token=""
  for _attempt in $(seq 1 150); do
    if [[ -s "$session_file" ]]; then
      if token="$(python3 - "$session_file" <<'EOPY'
import json
import sys
try:
    with open(sys.argv[1], encoding="utf-8") as handle:
        token = json.load(handle).get("bearer_token", "")
except (OSError, ValueError):
    token = ""
if not token:
    raise SystemExit(1)
print(token, end="")
EOPY
      )"; then
        break
      fi
    fi
    if ! kill -0 "$child" >/dev/null 2>&1; then
      break
    fi
    sleep 0.1
  done
  if [[ -n "$token" ]]; then
    local web_url="http://127.0.0.1:$web_port/#token=$token"
    echo "dev: authenticated web UI $web_url"
    echo "dev: the URL includes the per-launch token; do not share it"
    echo "dev: session file: $session_file"
    local opened=0
    if [[ "$open_browser" == "1" ]]; then
      if command -v open >/dev/null 2>&1; then
        if open "$web_url" >/dev/null 2>&1; then
          opened=1
        fi
      elif command -v xdg-open >/dev/null 2>&1; then
        if xdg-open "$web_url" >/dev/null 2>&1; then
          opened=1
        fi
      fi
    fi
    if [[ "$opened" == "1" ]]; then
      echo "dev: opened the authenticated UI in your default browser (Ctrl-C or ./scripts/dev.sh stop exits)"
    else
      echo "dev: open the authenticated URL above in your browser (Ctrl-C or ./scripts/dev.sh stop exits)"
    fi
  fi
  local status=0
  if wait "$child"; then
    status=0
  else
    status=$?
  fi
  trap - INT TERM EXIT
  rm -f "$pidfile"
  if [[ "$interrupted" == "1" && "$status" == "0" ]]; then
    status=130
  fi
  exit "$status"
}

cmd_desktop() {
  local release=0 no_build=0 role=desktop state_dir=""
  local -a passthrough=()
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --release) release=1 ;;
      --no-build) no_build=1 ;;
      --role)
        shift
        role="${1:?--role requires a value}"
        ;;
      --state-dir)
        shift
        state_dir="${1:?--state-dir requires a value}"
        ;;
      --)
        shift
        passthrough=("$@")
        break
        ;;
      -h | --help)
        usage
        exit 0
        ;;
      *)
        printf 'error: unknown desktop option %s (use -- to pass desktop flags)\n' "$1" >&2
        exit 2
        ;;
    esac
    shift
  done
  if [[ -z "$state_dir" ]]; then
    state_dir="$root/.dev/state-$role"
  fi
  if [[ "$no_build" == "0" ]]; then
    echo "dev: building $(branch_name) before running the desktop shell"
    build_frontend
    build_desktop "$release"
  fi
  local profile binary
  profile="$(profile_dir "$release")"
  binary="${CARGO_TARGET_DIR:-$root/target/desktop}/$profile/quantlinks-desktop$exe_suffix"
  if [[ ! -x "$binary" ]]; then
    printf 'error: %s is missing; run ./scripts/dev.sh desktop --no-build after building or omit --no-build\n' "$binary" >&2
    exit 1
  fi
  mkdir -p "$state_dir"
  echo "dev: branch=$(branch_name) state=$state_dir"
  echo "dev: start ./scripts/dev.sh run in another terminal for the local netd endpoint"
  local -a desktop_args=(--state-dir "$state_dir" --role "$role")
  if [[ "${#passthrough[@]}" -gt 0 ]]; then
    desktop_args+=("${passthrough[@]}")
  fi
  exec "$binary" "${desktop_args[@]}"
}

cmd_clean() {
  local dry_run=0 all=0
  while [[ $# -gt 0 ]]; do
    case "$1" in
      --dry-run) dry_run=1 ;;
      --all) all=1 ;;
      -h | --help)
        usage
        exit 0
        ;;
      *)
        printf 'error: unknown clean option %s\n' "$1" >&2
        exit 2
        ;;
    esac
    shift
  done

  local -a paths=(
    ".dev"
    "target/system-integration"
    "target/system-integration-artifacts"
    "target/commons"
    "target/commons-fork"
    "target/benchmarks"
    "target/supply-chain"
    "target/hardware"
    "target/kani"
    "target/desktop-phase28-check"
    "target/repro"
    "target/flycheck0"
    "target/tmp"
    "fuzz/corpus"
    "fuzz/artifacts"
    "crates/net-ui/web/test-results"
    "crates/net-ui/web/playwright-report"
    "crates/net-ui/web/blob-report"
    "crates/net-ui/web/.generated"
    "crates/net-ui/src-tauri/gen"
  )
  if [[ "$all" == "1" ]]; then
    paths+=(
      "target"
      "fuzz/target"
      "property-tests/target"
      "crates/net-ui/src-tauri/target"
      "crates/net-ui/web/node_modules"
    )
  fi

  remove_path() {
    local path="$1"
    [[ -e "$path" || -L "$path" ]] || return 0
    if [[ "$dry_run" == "1" ]]; then
      printf 'would remove %s\n' "${path#"$root/"}"
    else
      rm -rf -- "$path"
      printf 'removed %s\n' "${path#"$root/"}"
    fi
  }

  for path in "${paths[@]}"; do
    remove_path "$root/$path"
  done
  while IFS= read -r -d '' path; do
    remove_path "$path"
  done < <(
    find "$root" \
      \( -path "$root/.git" -o -path "$root/target" -o -path "$root/fuzz/target" \
        -o -path "$root/property-tests/target" -o -path "$root/crates/net-ui/src-tauri/target" \
        -o -path "$root/crates/net-ui/web/node_modules" \) -prune \
      -o \( -type d -name __pycache__ -o -type f -name '*.pyc' \
        -o -type f -name '.DS_Store' -o -type f -name 'rustc-ice-*.txt' \) -print0
  )
  if [[ "$dry_run" == "0" ]]; then
    echo "dev: remaining status (review before committing)"
    git status --short --untracked-files=all
  fi
}

cmd_stop() {
  local pidfile="$root/.dev/netd.pid"
  if [[ ! -f "$pidfile" ]]; then
    echo "dev: no running netd pidfile at $pidfile"
    return 0
  fi
  local pid="" state_dir=""
  {
    IFS= read -r pid || true
    IFS= read -r state_dir || true
  } < "$pidfile"
  if [[ ! "$pid" =~ ^[0-9]+$ ]]; then
    rm -f "$pidfile"
    printf 'error: invalid dev pidfile %s\n' "$pidfile" >&2
    exit 1
  fi
  if kill -0 "$pid" >/dev/null 2>&1; then
    local command
    command="$(ps -p "$pid" -o command= 2>/dev/null || true)"
    if [[ "$command" != *netd* ]]; then
      rm -f "$pidfile"
      printf 'error: pid %s is not netd; refusing to kill\n' "$pid" >&2
      exit 1
    fi
    kill "$pid" >/dev/null 2>&1 || true
    for _attempt in $(seq 1 50); do
      if ! kill -0 "$pid" >/dev/null 2>&1; then
        break
      fi
      sleep 0.1
    done
    if kill -0 "$pid" >/dev/null 2>&1; then
      kill -9 "$pid" >/dev/null 2>&1 || true
    fi
  fi
  rm -f "$pidfile"
  if [[ -n "$state_dir" ]]; then
    rm -f "$state_dir/netd.lock" "$state_dir"/netd-*.sock "$state_dir/netd-session.json"
  fi
  local helper_pidfile="$root/.dev/tun-helper.pid"
  if [[ -f "$helper_pidfile" ]]; then
    local helper_pid
    helper_pid="$(cat "$helper_pidfile" 2>/dev/null || true)"
    if [[ "$helper_pid" =~ ^[0-9]+$ ]]; then
      if [[ "$(id -u)" == "0" ]]; then
        kill "$helper_pid" >/dev/null 2>&1 || true
      elif command -v sudo >/dev/null 2>&1; then
        sudo kill "$helper_pid" >/dev/null 2>&1 || true
      fi
    fi
    rm -f "$helper_pidfile"
  fi
  rm -f "$root/.dev/tun-helper.sock"
  echo "dev: stopped netd"
}

if [[ $# -eq 0 ]]; then
  set -- run
fi
command="$1"
shift
case "$command" in
  build) cmd_build "$@" ;;
  run) cmd_run "$@" ;;
  desktop) cmd_desktop "$@" ;;
  stop) cmd_stop "$@" ;;
  clean) cmd_clean "$@" ;;
  -h | --help | help)
    usage
    ;;
  *)
    printf 'error: unknown command %s\n' "$command" >&2
    usage >&2
    exit 2
    ;;
esac
