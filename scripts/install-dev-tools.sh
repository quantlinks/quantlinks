#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Install pinned local development dependencies on macOS and Linux.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# shellcheck disable=SC1091
source "$root/scripts/dev-tools.env"

mode="lint"
desktop=0
verification=0
dry_run=0
assume_yes=0
install_hooks=1

usage() {
  cat <<EOF
Usage: scripts/install-dev-tools.sh [options]

Installs the pinned dependencies for the local quantlinks development workflow.
Uses Xcode Command Line Tools, apt/dnf/pacman, and user-local pinned tool
archives; existing newer tool installs are reused.

Options:
  --core          Only install core tools for ./scripts/dev.sh and workspace builds
                  (Rust $RUST_VERSION, Node $NODE_MIN_MAJOR+, pnpm $PNPM_VERSION, Python 3,
                  frontend dependencies, git hooks)
  --lint          Core tools plus the full lint gate suite (default)
  --all           --lint plus --desktop and --verification
  --desktop       Also install desktop/Tauri build prerequisites
  --verification  Also install optional verification tools (cargo-nextest,
                  cargo-llvm-cov, Kani, nightly Miri, Playwright browsers)
  --dry-run       Print planned changes without modifying the system
  --yes, -y       Do not ask for confirmation before making changes
  --no-hooks      Do not configure the repository git hooks
  -h, --help      Show this help

Native Windows PowerShell users:
  pwsh ./scripts/install-dev-tools.ps1 [-Core|-Lint|-All]

Tools missing from PATH are installed under:
  \$QUANTLINKS_DEV_TOOLS_DIR (default: \${XDG_DATA_HOME:-\$HOME/.local/share}/quantlinks/dev-tools)
EOF
}

for arg in "$@"; do
  case "$arg" in
    --core) mode="core" ;;
    --lint) mode="lint" ;;
    --all)
      mode="lint"
      desktop=1
      verification=1
      ;;
    --desktop) desktop=1 ;;
    --verification) verification=1 ;;
    --dry-run) dry_run=1 ;;
    --yes | -y) assume_yes=1 ;;
    --no-hooks) install_hooks=0 ;;
    -h | --help)
      usage
      exit 0
      ;;
    *)
      printf 'error: unknown option %s\n' "$arg" >&2
      usage >&2
      exit 2
      ;;
  esac
done

info() { printf 'install: %s\n' "$*"; }
ok_line() { printf 'ok      %s (%s)\n' "$1" "$(tool_version "$1" || true)"; }
planned() { printf 'plan    install %s (%s)\n' "$1" "$2"; }
warn() { printf 'warning: %s\n' "$*" >&2; }
die() {
  printf 'error: %s\n' "$*" >&2
  exit 1
}

have() { command -v "$1" >/dev/null 2>&1; }

case "$(uname -s)" in
  Darwin) os="macos" ;;
  Linux) os="linux" ;;
  MINGW* | MSYS* | CYGWIN*)
    die "use PowerShell on Windows: pwsh ./scripts/install-dev-tools.ps1"
    ;;
  *) die "unsupported operating system: $(uname -s)" ;;
esac

case "$(uname -m)" in
  arm64 | aarch64) arch="arm64" ;;
  x86_64 | amd64) arch="x64" ;;
  *) die "unsupported CPU architecture: $(uname -m)" ;;
esac

tools_dir="${QUANTLINKS_DEV_TOOLS_DIR:-${XDG_DATA_HOME:-$HOME/.local/share}/quantlinks/dev-tools}"
bin_dir="$tools_dir/bin"
node_dir="$tools_dir/node"
pnpm_prefix="$tools_dir/pnpm"
venv_dir="$tools_dir/venvs"
env_file="$tools_dir/env.sh"
cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
need_tools_path=0
node_checked=0
tmp_dirs=()
pm_updated=0

cleanup() {
  local dir
  for dir in ${tmp_dirs[@]+"${tmp_dirs[@]}"}; do
    rm -rf "$dir"
  done
}
trap cleanup EXIT

make_tmpdir() {
  local dir
  dir="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-dev-tools.XXXXXX")"
  tmp_dirs+=("$dir")
  printf '%s' "$dir"
}

add_path_front() {
  local dir="$1"
  case ":$PATH:" in
    *":$dir:"*) ;;
    *) PATH="$dir:$PATH" ;;
  esac
  export PATH
  hash -r 2>/dev/null || true
}

version_ge() {
  local have_version="${1%%-*}"
  local need_version="${2%%-*}"
  local -a have_parts=()
  local -a need_parts=()
  IFS='.' read -r -a have_parts <<< "$have_version"
  IFS='.' read -r -a need_parts <<< "$need_version"
  local i a b
  for i in 0 1 2 3; do
    a="${have_parts[i]:-0}"
    b="${need_parts[i]:-0}"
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

tool_version() {
  case "$1" in
    node) node -p 'process.versions.node' 2>/dev/null | head -n 1 ;;
    pnpm) (cd "$root/crates/net-ui/web" && pnpm --version 2>/dev/null) | head -n 1 ;;
    rustc) rustc --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    gitleaks) gitleaks version 2>/dev/null | head -n 1 | awk '{print $NF}' ;;
    ast-grep) ast-grep --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    semgrep) semgrep --version 2>/dev/null | head -n 1 ;;
    reuse) reuse --version 2>/dev/null | head -n 1 | awk '{print $NF}' ;;
    typos) typos --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    shellcheck) shellcheck --version 2>/dev/null | awk '/version:/{print $2; exit}' ;;
    typst) typst --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    cargo-deny) cargo-deny --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    cargo-nextest) cargo-nextest --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    cargo-llvm-cov) cargo-llvm-cov --version 2>/dev/null | head -n 1 | awk '{print $2}' ;;
    *) return 1 ;;
  esac
}

tool_at_least() {
  local tool="$1" required="$2" current=""
  have "$tool" || return 1
  current="$(tool_version "$tool" || true)"
  [[ -n "$current" ]] || return 1
  version_ge "$current" "$required"
}

confirm() {
  if [[ "$assume_yes" == 1 || "$dry_run" == 1 ]]; then
    return 0
  fi
  if [[ ! -t 0 ]]; then
    die "no interactive terminal; re-run with --yes to apply changes"
  fi
  local reply=""
  read -r -p "$1 [y/N] " reply
  case "$reply" in
    y | Y | yes | YES) return 0 ;;
    *) return 1 ;;
  esac
}

run_root() {
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] sudo %s\n' "$*"
    return 0
  fi
  if [[ "$(id -u)" == "0" ]]; then
    "$@"
  elif have sudo; then
    sudo "$@"
  else
    die "root privileges are required to run: $* (install sudo or run as root)"
  fi
}

download() {
  local url="$1" dest="$2"
  if have curl; then
    curl -fsSL --retry 3 --retry-delay 2 -o "$dest" "$url"
  elif have wget; then
    wget -q -O "$dest" "$url"
  else
    die "curl or wget is required to download $url"
  fi
}

sha256_of() {
  if have sha256sum; then
    sha256sum "$1" | awk '{print $1}'
  else
    shasum -a 256 "$1" | awk '{print $1}'
  fi
}

verify_sha256() {
  local file="$1" expected="$2" actual
  actual="$(sha256_of "$file")"
  if [[ "$actual" != "$expected" ]]; then
    die "checksum mismatch for $file (expected $expected, got $actual)"
  fi
}

extract_archive() {
  local archive="$1" dest="$2"
  mkdir -p "$dest"
  case "$archive" in
    *.tar.gz) tar -xzf "$archive" -C "$dest" ;;
    *.tar.xz) tar -xJf "$archive" -C "$dest" ;;
    *.zip)
      if have unzip; then
        unzip -q "$archive" -d "$dest"
      else
        python3 -m zipfile -e "$archive" "$dest"
      fi
      ;;
    *) die "unsupported archive format: $archive" ;;
  esac
}

find_binary_in_dir() {
  local dir="$1" name="$2" found=""
  found="$(find "$dir" -type f -name "$name" 2>/dev/null | head -n 1 || true)"
  [[ -n "$found" ]] || die "downloaded archive did not contain $name"
  printf '%s' "$found"
}

install_binary() {
  local source="$1" name="$2"
  mkdir -p "$bin_dir"
  cp "$source" "$bin_dir/$name"
  chmod 0755 "$bin_dir/$name"
}

install_archive_tool() {
  local tool="$1" url="$2" archive_name="$3"
  local tmp extracted binary
  tmp="$(make_tmpdir)"
  download "$url" "$tmp/$archive_name"
  extracted="$tmp/extracted"
  extract_archive "$tmp/$archive_name" "$extracted"
  binary="$(find_binary_in_dir "$extracted" "$tool")"
  install_binary "$binary" "$tool"
  add_path_front "$bin_dir"
  need_tools_path=1
}

ensure_xcode_tools() {
  if xcode-select -p >/dev/null 2>&1; then
    info "ok      Xcode Command Line Tools"
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    warn "Xcode Command Line Tools are missing; run: xcode-select --install"
    return
  fi
  die "Xcode Command Line Tools are required; run: xcode-select --install"
}

ensure_linux_packages() {
  local pm="" missing_core=0
  local -a core_pkgs=()
  local -a desktop_pkgs=()
  have cc || missing_core=1
  have cmake || missing_core=1
  have pkg-config || missing_core=1
  have perl || missing_core=1
  have python3 || missing_core=1
  if have python3 && ! python3 -c 'import venv, ensurepip' >/dev/null 2>&1; then
    missing_core=1
  fi
  if have pkg-config && ! pkg-config --exists alsa; then
    missing_core=1
  fi
  if have apt-get; then
    pm="apt-get"
    core_pkgs=(build-essential cmake pkg-config libasound2-dev libv4l-dev perl python3 python3-venv)
    desktop_pkgs=(libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev patchelf)
  elif have dnf; then
    pm="dnf"
    core_pkgs=(gcc gcc-c++ make cmake pkgconf-pkg-config alsa-lib-devel libv4l-devel perl python3)
    desktop_pkgs=(webkit2gtk4.1-devel gtk3-devel libappindicator-gtk3-devel librsvg2-devel patchelf)
  elif have pacman; then
    pm="pacman"
    core_pkgs=(base-devel cmake pkgconf alsa-lib libv4l perl python)
    desktop_pkgs=(webkit2gtk-4.1 gtk3 libayatana-appindicator librsvg patchelf)
  fi

  install_packages() {
    local -a packages=("$@")
    if [[ "$pm" == "apt-get" ]]; then
      if [[ "$pm_updated" == 0 && "$dry_run" == 0 ]]; then
        run_root apt-get update
        pm_updated=1
      elif [[ "$pm_updated" == 0 ]]; then
        printf '[dry-run] sudo apt-get update\n'
        pm_updated=1
      fi
      run_root apt-get install -y --no-install-recommends "${packages[@]}"
    elif [[ "$pm" == "dnf" ]]; then
      run_root dnf install -y "${packages[@]}"
    elif [[ "$pm" == "pacman" ]]; then
      run_root pacman -S --needed --noconfirm "${packages[@]}"
    fi
  }

  if [[ "$missing_core" == 1 ]]; then
    if [[ -z "$pm" ]]; then
      die "missing C/C++ build tools, cmake, pkg-config, perl, or Python 3; install them with your distribution package manager"
    fi
    info "installing Linux build prerequisites with $pm"
    if [[ "$dry_run" == 1 ]]; then
      printf '[dry-run] sudo %s install %s\n' "$pm" "${core_pkgs[*]}"
      if [[ "$pm" == "apt-get" ]]; then
        printf '[dry-run] sudo apt-get update\n'
      fi
    else
      install_packages "${core_pkgs[@]}"
    fi
  else
    info "ok      Linux build prerequisites"
  fi

  if [[ "$desktop" == 1 ]]; then
    if [[ -z "$pm" ]]; then
      warn "no supported package manager found; install Linux Tauri dependencies manually (see docs/install.md#build-from-source)"
    elif [[ "$dry_run" == 1 ]]; then
      printf '[dry-run] sudo %s install %s\n' "$pm" "${desktop_pkgs[*]}"
    else
      info "installing Linux desktop/Tauri prerequisites with $pm"
      install_packages "${desktop_pkgs[@]}"
    fi
  fi
}

ensure_system_packages() {
  case "$os" in
    macos) ensure_xcode_tools ;;
    linux) ensure_linux_packages ;;
  esac
}

ensure_rust() {
  if ! have rustup; then
    if [[ "$dry_run" == 1 ]]; then
      planned "rustup + Rust $RUST_VERSION" "rustup-init from static.rust-lang.org"
      return
    fi
    local triple="" tmp url
    case "$os-$arch" in
      macos-arm64) triple="aarch64-apple-darwin" ;;
      macos-x64) triple="x86_64-apple-darwin" ;;
      linux-arm64) triple="aarch64-unknown-linux-gnu" ;;
      linux-x64) triple="x86_64-unknown-linux-gnu" ;;
    esac
    tmp="$(make_tmpdir)"
    url="https://static.rust-lang.org/rustup/dist/$triple/rustup-init"
    info "installing rustup and Rust $RUST_VERSION"
    download "$url" "$tmp/rustup-init"
    download "$url.sha256" "$tmp/rustup-init.sha256"
    verify_sha256 "$tmp/rustup-init" "$(awk '{print $1}' "$tmp/rustup-init.sha256")"
    chmod 0755 "$tmp/rustup-init"
    "$tmp/rustup-init" -y --default-toolchain "$RUST_VERSION" --profile minimal \
      --component clippy --component rustfmt --component rust-src --component llvm-tools
    add_path_front "$cargo_bin"
  else
    if [[ "$dry_run" == 1 ]]; then
      info "plan    verify pinned Rust $RUST_VERSION toolchain and components with rustup show"
      return
    fi
  fi
  if [[ "$dry_run" == 0 ]]; then
    add_path_front "$cargo_bin"
    info "verifying pinned Rust $RUST_VERSION toolchain"
    (
      cd "$root"
      rustup show >/dev/null
      rustup component add clippy rustfmt rust-src llvm-tools >/dev/null
    )
    local installed_rust
    installed_rust="$(tool_version rustc || true)"
    if [[ "$installed_rust" != "$RUST_VERSION" ]]; then
      die "expected Rust $RUST_VERSION after rustup setup, found ${installed_rust:-unknown}"
    fi
    ok_line rustc
  fi
}

ensure_node() {
  if [[ "$node_checked" == 1 ]]; then
    return
  fi
  node_checked=1
  if have node; then
    local major
    major="$(node -p 'Number(process.versions.node.split(".")[0])' 2>/dev/null || true)"
    if [[ "$major" =~ ^[0-9]+$ ]] && (( major >= NODE_MIN_MAJOR )); then
      ok_line node
      return
    fi
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned "node $NODE_MIN_MAJOR+" "official nodejs.org release archive"
    need_tools_path=1
    return
  fi
  local platform node_arch tmp line expected filename version extracted
  case "$os" in
    macos) platform="darwin" ;;
    linux) platform="linux" ;;
  esac
  node_arch="$arch"
  tmp="$(make_tmpdir)"
  info "installing Node.js $NODE_MIN_MAJOR (latest release)"
  download "https://nodejs.org/dist/latest-v$NODE_MIN_MAJOR.x/SHASUMS256.txt" "$tmp/SHASUMS256.txt"
  line="$(grep -E "  node-v[0-9.]+-${platform}-${node_arch}\\.tar\\.gz$" "$tmp/SHASUMS256.txt" | head -n 1 || true)"
  [[ -n "$line" ]] || die "could not find a Node.js $NODE_MIN_MAJOR archive for $platform-$node_arch"
  expected="$(printf '%s\n' "$line" | awk '{print $1}')"
  filename="$(printf '%s\n' "$line" | awk '{print $2}')"
  version="$(printf '%s\n' "$filename" | sed -E 's/^node-v([0-9.]+)-.*/\1/')"
  download "https://nodejs.org/dist/v$version/$filename" "$tmp/$filename"
  verify_sha256 "$tmp/$filename" "$expected"
  extracted="$tmp/extracted"
  extract_archive "$tmp/$filename" "$extracted"
  rm -rf "$node_dir"
  mkdir -p "$tools_dir"
  mv "$extracted/$filename" "$node_dir"
  add_path_front "$node_dir/bin"
  need_tools_path=1
  ok_line node
}

ensure_pnpm() {
  if tool_at_least pnpm "$PNPM_VERSION"; then
    ok_line pnpm
    return
  fi
  ensure_node
  if [[ "$dry_run" == 1 ]]; then
    planned "pnpm $PNPM_VERSION" "npm global prefix under tools directory"
    need_tools_path=1
    return
  fi
  if ! have npm; then
    die "npm was not found after Node.js setup"
  fi
  info "installing pnpm $PNPM_VERSION"
  mkdir -p "$pnpm_prefix"
  local -a npm_args=(install --global --prefix "$pnpm_prefix" --no-audit --no-fund)
  local npm_major=""
  npm_major="$(npm --version 2>/dev/null | head -n 1 | cut -d. -f1 || true)"
  if [[ "$npm_major" =~ ^[0-9]+$ ]] && (( npm_major >= 12 )); then
    npm_args+=(--allow-scripts=pnpm)
  fi
  npm "${npm_args[@]}" "pnpm@$PNPM_VERSION"
  add_path_front "$pnpm_prefix/bin"
  need_tools_path=1
  ok_line pnpm
}

ensure_gitleaks() {
  if tool_at_least gitleaks "$GITLEAKS_VERSION"; then
    ok_line gitleaks
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned gitleaks "$GITLEAKS_VERSION"
    need_tools_path=1
    return
  fi
  local os_name arch_name file base tmp expected
  case "$os-$arch" in
    macos-arm64) os_name="darwin" arch_name="arm64" ;;
    macos-x64) os_name="darwin" arch_name="x64" ;;
    linux-arm64) os_name="linux" arch_name="arm64" ;;
    linux-x64) os_name="linux" arch_name="x64" ;;
  esac
  file="gitleaks_${GITLEAKS_VERSION}_${os_name}_${arch_name}.tar.gz"
  base="https://github.com/gitleaks/gitleaks/releases/download/v${GITLEAKS_VERSION}"
  tmp="$(make_tmpdir)"
  info "installing gitleaks $GITLEAKS_VERSION"
  download "${base}/${file}" "$tmp/$file"
  download "${base}/gitleaks_${GITLEAKS_VERSION}_checksums.txt" "$tmp/checksums.txt"
  expected="$(awk -v f="$file" '$2 == f {print $1}' "$tmp/checksums.txt")"
  [[ -n "$expected" ]] || die "gitleaks checksum entry for $file was not found"
  verify_sha256 "$tmp/$file" "$expected"
  extract_archive "$tmp/$file" "$tmp/extracted"
  install_binary "$(find_binary_in_dir "$tmp/extracted" gitleaks)" "gitleaks"
  add_path_front "$bin_dir"
  need_tools_path=1
  ok_line gitleaks
}

ensure_typos() {
  if tool_at_least typos "$TYPOS_VERSION"; then
    ok_line typos
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned typos "$TYPOS_VERSION"
    need_tools_path=1
    return
  fi
  local triple="" file
  case "$os-$arch" in
    macos-arm64) triple="aarch64-apple-darwin" ;;
    macos-x64) triple="x86_64-apple-darwin" ;;
    linux-arm64) triple="aarch64-unknown-linux-musl" ;;
    linux-x64) triple="x86_64-unknown-linux-musl" ;;
  esac
  file="typos-v${TYPOS_VERSION}-${triple}.tar.gz"
  info "installing typos $TYPOS_VERSION"
  install_archive_tool typos \
    "https://github.com/crate-ci/typos/releases/download/v${TYPOS_VERSION}/${file}" "$file"
  ok_line typos
}

ensure_shellcheck() {
  if tool_at_least shellcheck "$SHELLCHECK_VERSION"; then
    ok_line shellcheck
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned shellcheck "$SHELLCHECK_VERSION"
    need_tools_path=1
    return
  fi
  local os_name="" arch_name="" file
  case "$os-$arch" in
    macos-arm64) os_name="darwin" arch_name="aarch64" ;;
    macos-x64) os_name="darwin" arch_name="x86_64" ;;
    linux-arm64) os_name="linux" arch_name="aarch64" ;;
    linux-x64) os_name="linux" arch_name="x86_64" ;;
  esac
  file="shellcheck-v${SHELLCHECK_VERSION}.${os_name}.${arch_name}.tar.gz"
  info "installing shellcheck $SHELLCHECK_VERSION"
  install_archive_tool shellcheck \
    "https://github.com/koalaman/shellcheck/releases/download/v${SHELLCHECK_VERSION}/${file}" "$file"
  ok_line shellcheck
}

ensure_typst() {
  if have typst && [[ "$(tool_version typst || true)" == "$TYPST_VERSION" ]]; then
    ok_line typst
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned typst "$TYPST_VERSION"
    need_tools_path=1
    return
  fi
  local triple="" file
  case "$os-$arch" in
    macos-arm64) triple="aarch64-apple-darwin" ;;
    macos-x64) triple="x86_64-apple-darwin" ;;
    linux-arm64) triple="aarch64-unknown-linux-musl" ;;
    linux-x64) triple="x86_64-unknown-linux-musl" ;;
  esac
  file="typst-${triple}.tar.xz"
  info "installing typst $TYPST_VERSION"
  install_archive_tool typst \
    "https://github.com/typst/typst/releases/download/v${TYPST_VERSION}/${file}" "$file"
  ok_line typst
}

ensure_ast_grep() {
  if tool_at_least ast-grep "$AST_GREP_VERSION"; then
    ok_line ast-grep
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned ast-grep "$AST_GREP_VERSION"
    need_tools_path=1
    return
  fi
  local triple="" file tmp extracted
  case "$os-$arch" in
    macos-arm64) triple="aarch64-apple-darwin" ;;
    macos-x64) triple="x86_64-apple-darwin" ;;
    linux-arm64) triple="aarch64-unknown-linux-gnu" ;;
    linux-x64) triple="x86_64-unknown-linux-gnu" ;;
  esac
  file="app-${triple}.zip"
  info "installing ast-grep $AST_GREP_VERSION"
  tmp="$(make_tmpdir)"
  download "https://github.com/ast-grep/ast-grep/releases/download/${AST_GREP_VERSION}/${file}" "$tmp/$file"
  extracted="$tmp/extracted"
  extract_archive "$tmp/$file" "$extracted"
  install_binary "$(find_binary_in_dir "$extracted" ast-grep)" "ast-grep"
  local sg_bin
  if sg_bin="$(find "$extracted" -type f -name sg 2>/dev/null | head -n 1)" && [[ -n "$sg_bin" ]]; then
    install_binary "$sg_bin" "sg"
  fi
  add_path_front "$bin_dir"
  need_tools_path=1
  ok_line ast-grep
}

detect_python() {
  if have python3; then
    printf 'python3'
  elif have python; then
    printf 'python'
  else
    die "Python 3 is required (python3 or python must be on PATH)"
  fi
}

ensure_python_requirement_tool() {
  local tool="$1" requirements="$2"
  if have "$tool"; then
    ok_line "$tool"
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned "$tool" "hash-pinned $requirements"
    need_tools_path=1
    return
  fi
  local python_bin venv
  python_bin="$(detect_python)"
  venv="$venv_dir/$tool"
  info "installing $tool from $requirements"
  mkdir -p "$venv_dir"
  if [[ ! -x "$venv/bin/python" ]]; then
    "$python_bin" -m venv "$venv"
  fi
  "$venv/bin/python" -m pip install --disable-pip-version-check --require-hashes --no-deps \
    -r "$root/$requirements"
  mkdir -p "$bin_dir"
  ln -sf "$venv/bin/$tool" "$bin_dir/$tool"
  add_path_front "$bin_dir"
  need_tools_path=1
  ok_line "$tool"
}

ensure_cargo_tool() {
  local tool="$1" crate="$2" version="$3"
  if tool_at_least "$tool" "$version"; then
    ok_line "$tool"
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    planned "$tool" "$version"
    return
  fi
  info "installing $tool $version with cargo"
  cargo install --locked --version "$version" "$crate"
  hash -r 2>/dev/null || true
  ok_line "$tool"
}

ensure_hooks() {
  if [[ "$install_hooks" == 0 ]]; then
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] git config core.hooksPath .githooks\n'
    return
  fi
  git config core.hooksPath .githooks
  chmod +x .githooks/pre-commit .githooks/commit-msg 2>/dev/null || true
  info "ok      git hooks (.githooks)"
}

ensure_frontend_dependencies() {
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] (cd crates/net-ui/web && pnpm install --frozen-lockfile)\n'
  else
    info "installing frontend dependencies"
    (cd "$root/crates/net-ui/web" && pnpm install --frozen-lockfile)
  fi
}

fetch_cargo_dependencies() {
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] cargo fetch --locked\n'
  else
    info "fetching Rust workspace dependencies"
    (cd "$root" && cargo fetch --locked)
  fi
}

ensure_verification_tools() {
  local check_nightly=0
  if have rustup; then
    local nightly_toolchains="" nightly_components=""
    nightly_toolchains="$(rustup toolchain list 2>/dev/null || true)"
    nightly_components="$(rustup component list --installed --toolchain nightly 2>/dev/null || true)"
    if ! grep -Eq '^nightly([- ]|$)' <<< "$nightly_toolchains"; then
      check_nightly=1
    elif ! grep -q '^miri' <<< "$nightly_components"; then
      check_nightly=1
    fi
  else
    check_nightly=1
  fi
  if [[ "$check_nightly" == 1 ]]; then
    if [[ "$dry_run" == 1 ]]; then
      planned "nightly Rust" "minimal profile with miri and rust-src components"
    else
      info "installing nightly Rust with miri and rust-src"
      rustup toolchain install nightly --profile minimal --component miri --component rust-src
    fi
  else
    info "ok      nightly Rust with miri"
  fi
  ensure_cargo_tool cargo-nextest cargo-nextest "$CARGO_NEXTEST_VERSION"
  ensure_cargo_tool cargo-llvm-cov cargo-llvm-cov "$CARGO_LLVM_COV_VERSION"
  if cargo kani --version >/dev/null 2>&1; then
    info "ok      kani"
  elif have cargo-kani || have kani; then
    info "ok      kani"
  elif [[ "$dry_run" == 1 ]]; then
    planned "kani" "$KANI_VERSION"
  else
    info "installing Kani $KANI_VERSION"
    cargo install kani-verifier --version "$KANI_VERSION" --locked
    if cargo kani --version >/dev/null 2>&1; then
      info "ok      kani"
    fi
  fi
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] (cd crates/net-ui/web && pnpm exec playwright install chromium webkit)\n'
  else
    info "installing Playwright browsers (chromium, webkit)"
    (cd "$root/crates/net-ui/web" && pnpm exec playwright install chromium webkit)
    if [[ "$os" == "linux" ]]; then
      warn "on Linux, run 'pnpm exec playwright install --with-deps chromium webkit' if browser system libraries are missing"
    fi
  fi
}

configure_shell_path() {
  if [[ "$need_tools_path" == 0 ]]; then
    return
  fi
  local bin_q cargo_q node_q pnpm_q env_q
  bin_q="$(printf '%q' "$bin_dir")"
  cargo_q="$(printf '%q' "$cargo_bin")"
  node_q="$(printf '%q' "$node_dir/bin")"
  pnpm_q="$(printf '%q' "$pnpm_prefix/bin")"
  env_q="$(printf '%q' "$env_file")"
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] write PATH helper %s\n' "$env_file"
  else
    mkdir -p "$tools_dir"
    {
      printf '# Generated by quantlinks scripts/install-dev-tools.sh\n'
      printf "case \":\$PATH:\" in\n"
      printf '  *":%s:"*) ;;\n' "$bin_dir"
      printf "  *) export PATH=%s:%s:%s:%s:\$PATH ;;\n" "$bin_q" "$cargo_q" "$node_q" "$pnpm_q"
      printf 'esac\n'
    } > "$env_file"
  fi
  local rc=""
  case "${SHELL##*/}" in
    zsh) rc="${ZDOTDIR:-$HOME}/.zshrc" ;;
    bash)
      if [[ "$os" == "macos" && -f "$HOME/.bash_profile" && ! -f "$HOME/.bashrc" ]]; then
        rc="$HOME/.bash_profile"
      else
        rc="$HOME/.bashrc"
      fi
      ;;
    *) rc="$HOME/.profile" ;;
  esac
  if [[ -f "$rc" ]] && grep -Fq '# quantlinks dev tools' "$rc"; then
    info "PATH setup already present in $rc"
    return
  fi
  if [[ "$dry_run" == 1 ]]; then
    printf '[dry-run] add PATH setup to %s\n' "$rc"
    return
  fi
  mkdir -p "$(dirname "$rc")"
  {
    printf '\n# quantlinks dev tools\n'
    printf '. %s\n' "$env_q"
  } >> "$rc"
  info "added PATH setup to $rc (open a new shell or run: . $env_file)"
}

if [[ "$mode" == "lint" ]]; then
  info "scope: core + lint suite (tools dir: $tools_dir)"
else
  info "scope: core (tools dir: $tools_dir)"
fi
if [[ "$dry_run" == 1 ]]; then
  info "dry-run: no changes will be made"
fi
confirm "Install missing quantlinks development dependencies?" || die "aborted"

add_path_front "$bin_dir"
add_path_front "$cargo_bin"
if [[ -d "$node_dir/bin" ]]; then
  add_path_front "$node_dir/bin"
fi
if [[ -d "$pnpm_prefix/bin" ]]; then
  add_path_front "$pnpm_prefix/bin"
fi

ensure_system_packages
ensure_rust
ensure_node
ensure_pnpm
ensure_hooks
ensure_frontend_dependencies
fetch_cargo_dependencies

if [[ "$mode" == "lint" ]]; then
  ensure_gitleaks
  ensure_ast_grep
  ensure_python_requirement_tool semgrep ".github/requirements/semgrep.txt"
  ensure_python_requirement_tool reuse ".github/requirements/reuse.txt"
  ensure_cargo_tool cargo-deny cargo-deny "$CARGO_DENY_VERSION"
  ensure_typos
  ensure_shellcheck
  ensure_typst
fi

if [[ "$verification" == 1 ]]; then
  ensure_verification_tools
fi

configure_shell_path

if [[ "$dry_run" == 1 ]]; then
  info "dry-run complete"
  exit 0
fi

info "verifying installed tools"
if [[ "$mode" == "core" ]]; then
  check_mode="--core"
else
  check_mode="--all"
fi
if ! "$root/scripts/check-dev-tools.sh" "$check_mode" --quiet; then
  die "some required tools are still missing; see the messages above"
fi
info "all requested development tools are ready"
