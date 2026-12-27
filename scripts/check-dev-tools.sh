#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Report missing local development prerequisites with install hints.
set -euo pipefail

usage() {
  cat <<'USAGE'
Usage: scripts/check-dev-tools.sh [--core|--lint|--all] [--quiet]

Checks the tools used by the local quantlinks development workflows.
  --core   Tools needed by ./scripts/dev.sh and the workspace build (default)
  --lint   Core tools plus the tools used by ./scripts/install-hooks.sh and the full lint gate suite
  --all    Alias for --lint (everything checked by this script)
  --quiet  Only print problems and the summary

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
  case "$1" in
    cargo | rustc) echo "install Rust via rustup (https://rustup.rs); the toolchain is pinned in rust-toolchain.toml" ;;
    node) echo "install Node.js 24 (for example via nvm, fnm, or your system package manager)" ;;
    pnpm) echo "install pnpm 11 (for example: corepack enable, or see https://pnpm.io/installation)" ;;
    python3 | python) echo "install Python 3 (python3 or python must be on PATH)" ;;
    bash) echo "use a bash-capable shell (macOS/Linux, or WSL/Git Bash on Windows)" ;;
    gitleaks) echo "install gitleaks (for example: brew install gitleaks, or see the gitleaks release instructions)" ;;
    ast-grep) echo "install ast-grep (for example: brew install ast-grep, or cargo install ast-grep --locked)" ;;
    semgrep) echo "install semgrep (for example: pipx install semgrep, or brew install semgrep)" ;;
    cargo-deny) echo "install cargo-deny (cargo install cargo-deny --locked)" ;;
    reuse) echo "install reuse (for example: pipx install 'reuse[charset-normalizer]')" ;;
    typos) echo "install typos (for example: brew install typos-cli, or cargo install typos-cli --locked)" ;;
    shellcheck) echo "install shellcheck (for example: brew install shellcheck, or apt-get install shellcheck)" ;;
    typst) echo "install Typst 0.15.1 (see https://github.com/typst/typst/releases)" ;;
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
  if [[ ! "$node_major" =~ ^[0-9]+$ ]] || (( node_major < 24 )); then
    missing+=("node>=24")
    notes+=("node: Node.js 24 or newer is required (found ${node_major:-unknown})")
    if [[ "$quiet" == "0" ]]; then
      echo "OUTDATED node (found ${node_major:-unknown}, need >= 24)"
    fi
  fi
fi

if command -v pnpm >/dev/null 2>&1; then
  pnpm_version="$(pnpm --version 2>/dev/null || true)"
  pnpm_major="${pnpm_version%%.*}"
  if [[ ! "$pnpm_major" =~ ^[0-9]+$ ]] || (( pnpm_major < 11 )); then
    missing+=("pnpm>=11")
    notes+=("pnpm: pnpm 11 or newer is required (found ${pnpm_version:-unknown})")
    if [[ "$quiet" == "0" ]]; then
      echo "OUTDATED pnpm (found ${pnpm_version:-unknown}, need >= 11)"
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
echo "see CONTRIBUTING.md for environment setup details" >&2
exit 1
