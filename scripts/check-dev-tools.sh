#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Report missing local development prerequisites with install hints.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck disable=SC1091,SC2153
source "$root/scripts/dev-tools.env"

prepend_path_if_dir() {
  local dir="$1"
  [[ -n "$dir" && -d "$dir" ]] || return 0
  case ":$PATH:" in
    *":$dir:"*) ;;
    *) PATH="$dir:$PATH" ;;
  esac
}

# cargo install and the dev-tools installer place binaries in user-local
# directories that may not be on PATH in a non-login shell (common on Linux).
prepend_path_if_dir "${CARGO_HOME:-$HOME/.cargo}/bin"
if [[ -n "${CARGO_INSTALL_ROOT:-}" ]]; then
  prepend_path_if_dir "$CARGO_INSTALL_ROOT/bin"
fi
dev_tools_dir="${QUANTLINKS_DEV_TOOLS_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/quantlinks/dev-tools}"
prepend_path_if_dir "$dev_tools_dir/bin"
prepend_path_if_dir "$dev_tools_dir/node/bin"
prepend_path_if_dir "$dev_tools_dir/pnpm/bin"
export PATH

usage() {
  cat <<'USAGE'
Usage: scripts/check-dev-tools.sh [--core|--lint|--all] [--quiet]

Checks the tools used by the local quantlinks development workflows.
  --core   Tools needed by ./scripts/dev.sh and the workspace build (default)
  --lint   Core tools plus the tools used by ./scripts/install-hooks.sh and the full lint gate suite
  --all    Alias for --lint (everything checked by this script)
  --quiet  Only print problems and the summary

Install missing or outdated tools with:
  ./scripts/install-dev-tools.sh [--core|--lint|--all]
On native Windows PowerShell:
  pwsh ./scripts/install-dev-tools.ps1 [-Core|-Lint|-All]

Exit status is non-zero if any checked tool is missing or too old.
USAGE
}

mode="core"
quiet=0
for arg in "$@"; do
  case "$arg" in
    --core) mode="core" ;;
    --lint) mode="lint" ;;
    --all) mode="all" ;;
    --quiet) quiet=1 ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      echo "error: unknown option $arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

required=()
if [[ "$mode" == "core" || "$mode" == "lint" || "$mode" == "all" ]]; then
  required+=(cargo rustc node pnpm python3 bash)
fi
if [[ "$mode" == "lint" || "$mode" == "all" ]]; then
  required+=(gitleaks ast-grep semgrep cargo-deny reuse typos shellcheck typst)
fi

declare -a missing=()
declare -a notes=()

version_ge() {
  local have_version="${1%%-*}"
  local need_version="${2%%-*}"
  local -a have=()
  local -a need=()
  IFS='.' read -r -a have <<< "$have_version"
  IFS='.' read -r -a need <<< "$need_version"
  local i a b
  for i in 0 1 2 3; do
    a="${have[i]:-0}"
    b="${need[i]:-0}"
    if [[ ! "$a" =~ ^[0-9]+$ || ! "$b" =~ ^[0-9]+$ ]]; then
      return 1
    fi
    if (( 10#$a > 10#$b )); then
      return 0
    fi
    if (( 10#$a < 10#$b )); then
      return 1
    fi
  done
  return 0
}

check_command() {
  local tool="$1"
  local hint="$2"
  if command -v "$tool" >/dev/null 2>&1; then
    if [[ "$quiet" == "0" ]]; then
      echo "ok      $tool ($(command -v "$tool"))"
    fi
    return 0
  fi
  missing+=("$tool")
  notes+=("$tool: $hint")
  if [[ "$quiet" == "0" ]]; then
    echo "missing $tool"
  fi
  return 1
}

file_hint_for() {
  # shellcheck disable=SC2153 # manifest variables come from scripts/dev-tools.env
  case "$1" in
    cargo | rustc) echo "install Rust via rustup (https://rustup.rs) or run ./scripts/install-dev-tools.sh; the toolchain is pinned to $RUST_VERSION in rust-toolchain.toml" ;;
    node) echo "install Node.js $NODE_MIN_MAJOR or newer (run ./scripts/install-dev-tools.sh, or use nvm/fnm/your package manager)" ;;
    pnpm) echo "install pnpm $PNPM_VERSION or newer (run ./scripts/install-dev-tools.sh, corepack enable, or see https://pnpm.io/installation)" ;;
    python3 | python) echo "install Python 3 (python3 or python must be on PATH)" ;;
    bash) echo "use a bash-capable shell (macOS/Linux, or WSL/Git Bash on Windows)" ;;
    gitleaks) echo "install gitleaks $GITLEAKS_VERSION (run ./scripts/install-dev-tools.sh, brew install gitleaks, or see the gitleaks release instructions)" ;;
    ast-grep) echo "install ast-grep $AST_GREP_VERSION (run ./scripts/install-dev-tools.sh, brew install ast-grep, or pnpm add -g @ast-grep/cli@$AST_GREP_VERSION)" ;;
    semgrep) echo "install semgrep from .github/requirements/semgrep.txt (run ./scripts/install-dev-tools.sh, or use pipx/venv)" ;;
    cargo-deny) echo "install cargo-deny $CARGO_DENY_VERSION (run ./scripts/install-dev-tools.sh, or cargo install cargo-deny --locked --version $CARGO_DENY_VERSION)" ;;
    reuse) echo "install reuse from .github/requirements/reuse.txt (run ./scripts/install-dev-tools.sh, or use pipx/venv)" ;;
    typos) echo "install typos $TYPOS_VERSION (run ./scripts/install-dev-tools.sh, brew install typos-cli, or cargo install typos-cli --locked --version $TYPOS_VERSION)" ;;
    shellcheck) echo "install shellcheck $SHELLCHECK_VERSION or newer (run ./scripts/install-dev-tools.sh, brew install shellcheck, or apt-get install shellcheck)" ;;
    typst) echo "install Typst $TYPST_VERSION (run ./scripts/install-dev-tools.sh, brew install typst, or see https://github.com/typst/typst/releases)" ;;
    *) echo "install $1 and ensure it is on PATH" ;;
  esac
}

if [[ "$mode" == "core" || "$mode" == "lint" || "$mode" == "all" ]]; then
  # The docs and scripts conventionally use python3; accept python as a fallback.
  if ! command -v python3 >/dev/null 2>&1 && command -v python >/dev/null 2>&1; then
    if [[ "$quiet" == "0" ]]; then
      echo "ok      python ($(command -v python))"
    fi
  else
    check_command python3 "$(file_hint_for python3)" || true
  fi
fi

for tool in "${required[@]}"; do
  if [[ "$tool" == "python3" ]]; then
    continue
  fi
  check_command "$tool" "$(file_hint_for "$tool")" || true
done

if command -v node >/dev/null 2>&1; then
  node_major="$(node -p 'Number(process.versions.node.split(".")[0])' 2>/dev/null || true)"
  if [[ ! "$node_major" =~ ^[0-9]+$ ]] || (( node_major < NODE_MIN_MAJOR )); then
    missing+=("node>=$NODE_MIN_MAJOR")
    notes+=("node: Node.js $NODE_MIN_MAJOR or newer is required (found ${node_major:-unknown})")
    if [[ "$quiet" == "0" ]]; then
      echo "OUTDATED node (found ${node_major:-unknown}, need >= $NODE_MIN_MAJOR)"
    fi
  fi
fi

if command -v pnpm >/dev/null 2>&1; then
  pnpm_version="$(cd "$root/crates/net-ui/web" && pnpm --version 2>/dev/null | head -n 1 || true)"
  if ! version_ge "$pnpm_version" "$PNPM_VERSION"; then
    missing+=("pnpm>=$PNPM_VERSION")
    notes+=("pnpm: pnpm $PNPM_VERSION or newer is required (found ${pnpm_version:-unknown})")
    if [[ "$quiet" == "0" ]]; then
      echo "OUTDATED pnpm (found ${pnpm_version:-unknown}, need >= $PNPM_VERSION)"
    fi
  fi
fi

if [[ "$mode" == "lint" || "$mode" == "all" ]]; then
  for optional in kani rustup cargo-llvm-cov cargo-nextest; do
    if command -v "$optional" >/dev/null 2>&1; then
      if [[ "$quiet" == "0" ]]; then
        echo "note    $optional is installed (optional/extra gates may run)"
      fi
    fi
  done
fi

if (( ${#missing[@]} == 0 )); then
  if [[ "$quiet" == "0" ]]; then
    echo "all checked ${mode} development tools are available"
  fi
  exit 0
fi

echo "missing or unsuitable tools for ${mode} checks:" >&2
for note in "${notes[@]}"; do
  echo "  - $note" >&2
done
echo "install them with ./scripts/install-dev-tools.sh (Windows: pwsh ./scripts/install-dev-tools.ps1);" >&2
echo "see CONTRIBUTING.md for environment setup details" >&2
exit 1
