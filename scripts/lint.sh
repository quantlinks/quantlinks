#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

usage() {
  cat <<'EOF'
Usage: scripts/lint.sh [all|changed|rust|rust-lint|rust-tests|rust-affected PKG...|rust-lint-affected PKG...|rust-tests-affected PKG...|coverage [CARGO_ARGS...]|ast-grep|semgrep|deny|license|typos|secrets|assets|whitepaper|docs|policy|kani|ui|shell|live-e2e]

Runs the quantlinks lint and security gates locally.
  all         Run every available gate (default).
  changed     Run the gates selected by scripts/ci/affected.py for staged files.
  rust-affected
              Run Rust gates for the listed workspace packages and their tests.
  rust        Format, clippy, rustdoc, and tests across the workspace.
  ast-grep    Validate and run structural Rust policy rules.
  semgrep     Run supply-chain, workflow, and secret-logging rules.
  deny        Check advisories, licenses, bans, and sources.
  license     Check SPDX/REUSE source and asset licensing metadata.
  typos       Spell-check code and documentation.
  secrets     Scan git history and the working tree for secret material.
  whitepaper  Rebuild the PDF and verify it matches the committed artifact.
  assets      Validate systemd, launchd, Windows, and release packaging assets.
  docs        Rebuild/check localized docs site, generated references, and release runbooks.
  policy      Run dependency-policy, country-branch lint, and policy/vector checks.
  kani        Check Kani/MSRV compatibility and run Kani proofs if installed.
  ui          Build, typecheck, and run Playwright UI/accessibility/security tests.
  shell       ShellCheck the lint and build scripts.
  live-e2e    Run Playwright against a live loopback netd --web server.
  coverage    Generate Linux code-coverage reports with cargo-llvm-cov.
EOF
}

require() {
  if ! command -v "$1" >/dev/null 2>&1; then
    printf 'error: %s is required for this gate but was not found on PATH\n' "$1" >&2
    exit 1
  fi
}

check_test_mutations() {
  python3 - <<'PY'
import pathlib
import sys

bad = []
for path in sorted(pathlib.Path("crates").rglob("*.rs")):
    if "tests" not in path.parts:
        continue
    for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if 'replace_range(0..1, "0")' in line or 'replace_range(0..1, "1")' in line:
            bad.append(f"{path}:{lineno}: {line.strip()}")
if bad:
    print("error: test mutation may be a no-op when the target already has that value;", file=sys.stderr)
    print("       flip a parsed byte or assert the mutated value changed:", file=sys.stderr)
    for item in bad:
        print(f"  - {item}", file=sys.stderr)
    sys.exit(1)
PY
}

check_portable_endpoints() {
  python3 - <<'PY'
import pathlib
import sys

def rust_code(line: str) -> str:
    out = []
    in_str = False
    i = 0
    while i < len(line):
        char = line[i]
        if in_str:
            if char == "\\" and i + 1 < len(line):
                i += 2
                continue
            if char == '"':
                in_str = False
            i += 1
            continue
        if char == '"':
            in_str = True
            i += 1
            continue
        if char == "/" and i + 1 < len(line) and line[i + 1] == "/":
            break
        out.append(char)
        i += 1
    return "".join(out)


def sock_literal_guarded(lines: list[str], index: int) -> bool:
    if "cfg(unix)" in lines[index]:
        return True
    pending_unix = False
    stack: list[bool] = []
    for i, raw in enumerate(lines):
        stripped = raw.strip()
        if stripped.startswith("#["):
            if "cfg(unix)" in stripped:
                pending_unix = True
            if i == index:
                return pending_unix or any(stack)
            continue
        if stripped == "":
            if i == index:
                return pending_unix or any(stack)
            continue
        guarded = pending_unix or any(stack)
        if i == index:
            return guarded
        code = rust_code(raw)
        opened = False
        for char in code:
            if char == "{":
                stack.append(guarded)
                opened = True
            elif char == "}" and stack:
                stack.pop()
        if opened or ";" in code or not pending_unix:
            pending_unix = False
    return False


bad = []
exempt = pathlib.Path("crates") / "net-local-ipc" / "src" / "lib.rs"
for path in sorted(pathlib.Path("crates").rglob("*.rs")):
    if path == exempt:
        continue
    text = path.read_text(encoding="utf-8")
    lines = text.splitlines()
    for lineno, line in enumerate(lines, 1):
        unix_endpoint_literal = '"quantlinks-state/netd-' in line and '.sock"' in line
        if unix_endpoint_literal or '"quantlinks-netd-' in line:
            bad.append(
                f"{path}:{lineno}: hard-coded netd endpoint/platform name; derive it via LocalEndpoint::for_state_dir: {line.strip()}"
            )
        if '.sock"' in line and not sock_literal_guarded(lines, lineno - 1):
            bad.append(
                f"{path}:{lineno}: Unix socket path literal must be guarded by #[cfg(unix)] or use a platform endpoint abstraction: {line.strip()}"
            )
if bad:
    print(
        "error: platform-specific netd endpoint literals are forbidden; use LocalEndpoint::for_state_dir:",
        file=sys.stderr,
    )
    for item in bad:
        print(f"  - {item}", file=sys.stderr)
    sys.exit(1)
PY
}

check_auxiliary_lockfiles() {
  local lock manifest
  while IFS= read -r lock; do
    manifest="${lock%/Cargo.lock}/Cargo.toml"
    if [[ "$lock" == "Cargo.lock" || ! -f "$manifest" ]]; then
      continue
    fi
    echo "lockfiles: verifying $lock matches workspace manifests"
    cargo metadata --locked --format-version 1 --manifest-path "$manifest" >/dev/null
  done < <(find . -name Cargo.lock -not -path './target/*' -not -path '*/node_modules/*' -not -path '*/target/*' | sort)
}

check_workspace_lints() {
  cargo metadata --locked --no-deps --format-version 1 |
    python3 -c '
import json
import pathlib
import sys
import tomllib

metadata = json.load(sys.stdin)
missing = []
for package in metadata["packages"]:
    manifest = pathlib.Path(package["manifest_path"])
    data = tomllib.loads(manifest.read_text(encoding="utf-8"))
    if data.get("lints", {}).get("workspace") is not True:
        missing.append(str(manifest))
if missing:
    print("error: crates must inherit workspace lints via [lints] workspace = true:", file=sys.stderr)
    for item in missing:
        print(f"  - {item}", file=sys.stderr)
    sys.exit(1)
'
}

check_ui_assets() {
  python3 - <<'PY'
import json
import pathlib
import sys

web = pathlib.Path("crates/net-ui/web")
errors = []
index = web / "dist" / "index.html"
if not index.is_file():
    errors.append(f"missing built UI bundle {index}; run pnpm run build in crates/net-ui/web")
else:
    html = index.read_text(encoding="utf-8")
    for needle in ['src="/app.js"', 'href="/app.css"']:
        if needle not in html:
            errors.append(f"{index} missing {needle}")
    for forbidden in ["http://", "https://", "unsafe-inline", "unsafe-eval"]:
        if forbidden in html:
            errors.append(f"{index} contains forbidden {forbidden}")
    if "<script" in html and 'src="/app.js"' not in html:
        errors.append(f"{index} contains an inline script")
for asset in ["app.js", "app.css"]:
    path = web / "dist" / asset
    if not path.is_file() or path.stat().st_size == 0:
        errors.append(f"missing built UI asset {path}")
if not list((web / "dist" / "fonts").glob("*.woff2")):
    errors.append("missing bundled fonts in crates/net-ui/web/dist/fonts")
if not (web / "pnpm-lock.yaml").is_file():
    errors.append("missing crates/net-ui/web/pnpm-lock.yaml")
for locale in ["en", "fr", "zh-CN", "ar", "es", "pseudo"]:
    path = web / "locales" / f"{locale}.ftl"
    if not path.is_file():
        errors.append(f"missing UI locale catalog {path}")
    elif locale in {"fr", "zh-CN", "ar", "es"}:
        text = path.read_text(encoding="utf-8")
        if "Machine-generated translation" not in text:
            errors.append(f"{path} must mark machine-generated translations")
for shot in ["pseudo-locale.png", "rtl-arabic.png", "cjk-chinese.png"]:
    path = web / "tests" / "screenshots" / shot
    if not path.is_file():
        errors.append(f"missing committed UI screenshot {path}")
    elif path.read_bytes()[:8] != b"\x89PNG\r\n\x1a\n":
        errors.append(f"{path} is not a PNG screenshot")
if errors:
    print("error: net-ui asset/security checks failed:", file=sys.stderr)
    for item in errors:
        print(f"  - {item}", file=sys.stderr)
    sys.exit(1)
PY
}

run_platform_lints() {
  require cargo
  local sysroot target
  sysroot="$(rustc --print sysroot)"
  for target in x86_64-unknown-linux-gnu x86_64-pc-windows-msvc; do
    if [[ -d "$sysroot/lib/rustlib/$target/lib" ]]; then
      for package in quantlinks-net-local-ipc quantlinks-net-access-platform quantlinks-net-air-iface; do
        echo "platform-lints: clippy $package for $target"
        cargo clippy --locked -p "$package" --all-targets --all-features --target "$target" -- -D warnings
      done
    elif [[ "${CI:-}" == "true" || "${GITHUB_ACTIONS:-}" == "true" ]]; then
      echo "error: required rust target $target is not installed" >&2
      exit 1
    else
      echo "platform-lints: skipping $target (target std not installed locally)" >&2
    fi
  done
}

run_cargo_tests() {
  require cargo
  if command -v cargo-nextest >/dev/null 2>&1; then
    cargo nextest run --locked --no-fail-fast "$@"
  else
    cargo test --locked --no-fail-fast "$@"
  fi
}

rust_preflight() {
  require cargo
  require python3
  cargo metadata --locked --no-deps --format-version 1 >/dev/null
  check_auxiliary_lockfiles
  check_workspace_lints
  check_test_mutations
  check_portable_endpoints
  check_ui_assets
}

run_rust_lint() {
  rust_preflight
  bash scripts/verify/unsafe-boundaries.sh
  cargo fmt --all -- --check
  cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
  # Feature-gated crates must also compile and test with default features so
  # cfg(not(feature = ...)) test paths are covered before CI sanitizer jobs.
  cargo clippy --locked -p quantlinks-net-air-iface --all-targets -- -D warnings
  run_platform_lints
  RUSTDOCFLAGS="-D warnings" cargo doc --locked --workspace --no-deps
}

run_rust_tests() {
  require cargo
  cargo test --locked -p quantlinks-net-air-iface --all-targets
  run_cargo_tests --workspace --all-targets --all-features
  cargo run --locked --quiet -p quantlinks-net-envelope --bin check-wire-budgets
  cargo run --locked --quiet -p quantlinks-net-air --bin check-airtime-gate
}

run_rust() {
  run_rust_lint
  run_rust_tests
}

rust_affected_flags() {
  packages=("$@")
  package_args=()
  has_air_iface=false
  has_platform=false
  has_envelope=false
  has_air=false
  has_unsafe_crates=false
  local package
  for package in "${packages[@]}"; do
    package_args+=(-p "$package")
    case "$package" in
      quantlinks-net-transport-io) has_unsafe_crates=true ;;
      quantlinks-net-vpn) has_unsafe_crates=true ;;
      quantlinks-net-air-iface) has_air_iface=true; has_platform=true; has_unsafe_crates=true ;;
      quantlinks-net-local-ipc) has_platform=true ;;
      quantlinks-net-access-platform) has_platform=true; has_unsafe_crates=true ;;
      quantlinks-net-envelope) has_envelope=true ;;
      quantlinks-net-air) has_air=true ;;
    esac
  done
}

run_rust_affected_lint() {
  require cargo
  require python3
  if [[ "$#" -eq 0 ]]; then
    echo "error: rust-affected requires at least one package name" >&2
    exit 2
  fi
  packages=()
  package_args=()
  has_air_iface=false
  has_platform=false
  has_envelope=false
  has_air=false
  has_unsafe_crates=false
  rust_affected_flags "$@"
  rust_preflight
  if [[ "$has_unsafe_crates" == "true" ]]; then
    bash scripts/verify/unsafe-boundaries.sh
  fi
  cargo fmt --all -- --check
  cargo clippy --locked "${package_args[@]}" --all-targets --all-features -- -D warnings
  if [[ "$has_air_iface" == "true" ]]; then
    # Feature-gated crates must also compile and test with default features so
    # cfg(not(feature = ...)) test paths are covered before CI sanitizer jobs.
    cargo clippy --locked -p quantlinks-net-air-iface --all-targets -- -D warnings
  fi
  if [[ "$has_platform" == "true" ]]; then
    run_platform_lints
  fi
  RUSTDOCFLAGS="-D warnings" cargo doc --locked "${package_args[@]}" --no-deps
}

run_desktop_affected_lint() {
  require cargo
  cargo fmt --manifest-path crates/net-ui/src-tauri/Cargo.toml -- --check
  cargo clippy --locked --manifest-path crates/net-ui/src-tauri/Cargo.toml --all-targets -- -D warnings
}

run_rust_affected_tests() {
  require cargo
  if [[ "$#" -eq 0 ]]; then
    echo "error: rust-tests-affected requires at least one package name" >&2
    exit 2
  fi
  packages=()
  package_args=()
  has_air_iface=false
  has_platform=false
  has_envelope=false
  has_air=false
  has_unsafe_crates=false
  rust_affected_flags "$@"
  if [[ "$has_air_iface" == "true" ]]; then
    cargo test --locked -p quantlinks-net-air-iface --all-targets
  fi
  run_cargo_tests "${package_args[@]}" --all-targets --all-features
  if [[ "$has_envelope" == "true" ]]; then
    cargo run --locked --quiet -p quantlinks-net-envelope --bin check-wire-budgets
  fi
  if [[ "$has_air" == "true" ]]; then
    cargo run --locked --quiet -p quantlinks-net-air --bin check-airtime-gate
  fi
}

run_rust_affected() {
  run_rust_affected_lint "$@"
  run_rust_affected_tests "$@"
}

run_ast_grep() {
  require ast-grep
  ast-grep test
  ast-grep scan --error
}

run_semgrep() {
  require semgrep
  semgrep scan --config semgrep/rules.yml --error --metrics=off --quiet
}

run_deny() {
  require cargo
  require cargo-deny
  cargo deny check advisories bans licenses sources
  python3 scripts/verify/check-lockfiles.py
  python3 scripts/release/publish-crates.py --check-only >/dev/null
}

run_license() {
  require reuse
  reuse lint
}

run_typos() {
  require typos
  typos --config typos.toml .
}

run_secrets() {
  require gitleaks
  gitleaks detect --source . --config .gitleaks.toml --redact --no-banner
}

run_whitepaper() {
  require typst
  local tmp
  tmp="$(mktemp "${TMPDIR:-/tmp}/quantlinks-whitepaper.XXXXXX.pdf")"
  docs/whitepaper/build.sh "$tmp"
  if ! cmp -s "$tmp" docs/quantlinks-whitepaper.pdf; then
    rm -f "$tmp"
    echo "error: docs/quantlinks-whitepaper.pdf is out of date; run docs/whitepaper/build.sh" >&2
    exit 1
  fi
  rm -f "$tmp"
  echo "whitepaper: PDF matches source"
}

check_release_docs() {
  require python3
  python3 - <<'PY'
import json
import pathlib
import sys


def require(condition, message):
    if not condition:
        print(f"release-docs: {message}", file=sys.stderr)
        sys.exit(1)


release_doc = pathlib.Path("docs/release-engineering.md")
require(release_doc.exists(), "missing docs/release-engineering.md")
release_text = release_doc.read_text(encoding="utf-8")
for needle in [
    "verify-reproducible.sh",
    "CAP_NET_ADMIN",
    "compio",
    "fast-apple-datapath",
    "notarytool",
    "wintun-embed",
    "URO/USO",
    "CycloneDX",
    "SLSA",
    "cargo-auditable",
    "FileKeyIndex",
    "fork-rename.sh",
    "quantlinks-docs",
]:
    require(needle in release_text, f"release-engineering.md missing {needle}")

for relative in [
    "docs/config-reference.md",
    "docs/config-schema.json",
    "docs/runbooks/relay-operation.md",
    "docs/runbooks/identity-rotation.md",
    "docs/runbooks/orphaned-route-recovery.md",
    "docs/runbooks/incident-response.md",
]:
    require(pathlib.Path(relative).is_file(), f"missing release/documentation asset {relative}")

for locale in ["en", "fr", "zh-CN", "ar", "es"]:
    require(pathlib.Path(f"docs/i18n/{locale}.json").is_file(), f"missing docs i18n locale {locale}")

for python_asset in [
    "scripts/release/generate-provenance.py",
    "scripts/release/reproducible_archive.py",
    "scripts/verify/summarize-benchmarks.py",
    "scripts/verify/check-country-branches.py",
    "scripts/verify/cargo-policy.py",
    "scripts/verify/check-kani-compat.py",
    "scripts/verify/seed-fuzz-corpus.py",
    "scripts/verify/hardware_report.py",
    "scripts/verify/check-upstream-pins.py",
    "scripts/verify/check-lockfiles.py",
    "scripts/verify/check-release-process.py",
    "scripts/verify/supply-chain-diff.py",
    "scripts/verify/check-workflows.py",
    "scripts/verify/check-feature-coverage.py",
    "scripts/verify/upstream-upgrade-plan.py",
    "scripts/verify/check-docs-links.py",
    "scripts/release/cut-release.py",
    "scripts/release/generate-release-notes.py",
    "scripts/release/macos-signing.py",
    "scripts/release/verify-release-evidence.py",
    "scripts/verify/check-release-signing.py",
]:
    script = pathlib.Path(python_asset)
    require(script.is_file(), f"missing release Python helper {python_asset}")
    compile(script.read_text(encoding="utf-8"), str(script), "exec")

schema_v2 = json.loads(pathlib.Path("docs/vectors/schema-v2.json").read_text(encoding="utf-8"))
require(schema_v2.get("properties", {}).get("spec", {}).get("const") == "quantlinks-conformance-v2",
        "schema-v2.json must pin quantlinks-conformance-v2")
services_v2 = json.loads(pathlib.Path("docs/vectors/services-v2.json").read_text(encoding="utf-8"))
require(services_v2.get("spec") == "quantlinks-conformance-v2" and services_v2.get("version") == 2
        and services_v2.get("schema") == "schema-v2.json"
        and services_v2.get("license") == "CC-BY-4.0",
        "services-v2.json metadata must match schema-v2.json/CC-BY-4.0")
pins = json.loads(pathlib.Path("docs/supply-chain-pins.json").read_text(encoding="utf-8"))
for key in ["noq", "noq-proto", "wasmtime", "wasmtime-wasi", "libcrux-ml-kem", "h3"]:
    require(key in pins.get("cargo", {}), f"docs/supply-chain-pins.json missing Cargo pin {key}")
require("kani" in pins.get("tools", {}) and "typst" in pins.get("tools", {}),
        "docs/supply-chain-pins.json missing tool pins")
require("Adversarial coverage, hardware evidence, and security review" in pathlib.Path("docs/verification.md").read_text(encoding="utf-8"),
        "docs/verification.md missing adversarial coverage and security review section")
require("live attack-surface audit" in pathlib.Path("docs/threat-model.md").read_text(encoding="utf-8"),
        "docs/threat-model.md missing live attack-surface audit")
print("release-docs: release docs, workflow/signing preflights, vectors, and pins validated", file=sys.stderr)
PY
  python3 scripts/verify/check-workflows.py
  python3 scripts/verify/check-release-process.py
  python3 scripts/verify/check-release-signing.py
}

run_assets() {
  require python3
  check_release_docs
  python3 - <<'PY'
import json
import pathlib
import plistlib
import sys


def require(condition, message):
    if not condition:
        print(f"service-assets: {message}", file=sys.stderr)
        sys.exit(1)


unit = pathlib.Path("packaging/systemd/quantlinks-netd.service")
require(unit.exists(), f"missing {unit}")
text = unit.read_text(encoding="utf-8")
lines = text.splitlines()
for directive in [
    "CapabilityBoundingSet=CAP_NET_ADMIN",
    "AmbientCapabilities=CAP_NET_ADMIN",
    "NoNewPrivileges=true",
    "ProtectSystem=strict",
    "SystemCallFilter=@system-service",
    "Restart=on-failure",
    "User=quantlinks",
]:
    require(directive in lines, f"{unit} missing {directive}")
for forbidden in [
    "NoNewPrivileges=false",
    "ProtectSystem=false",
    "Restart=no",
    "CapabilityBoundingSet=CAP_SYS_ADMIN",
]:
    require(forbidden not in lines, f"{unit} contains forbidden {forbidden}")

plist_path = pathlib.Path("packaging/launchd/org.quantlinks.netd.plist")
require(plist_path.exists(), f"missing {plist_path}")
with plist_path.open("rb") as handle:
    plist = plistlib.load(handle)
require(plist.get("Label") == "org.quantlinks.netd", "launchd Label mismatch")
require(plist.get("RunAtLoad") is True, "launchd RunAtLoad must be true")
require(plist.get("BundleProgram") == "Contents/MacOS/netd",
        "launchd BundleProgram must invoke bundled Contents/MacOS/netd")
args = plist.get("ProgramArguments") or []
require(args and args[0] in {"netd", "Contents/MacOS/netd"},
        "launchd ProgramArguments must invoke bundled netd")
require("--headless" in args, "launchd ProgramArguments must start headless")
require("--state-dir" in args, "launchd ProgramArguments must set --state-dir")
state_idx = args.index("--state-dir")
require(state_idx + 1 < len(args)
        and args[state_idx + 1] == "/Library/Application Support/quantlinks/state",
        "launchd state dir must remain /Library/Application Support/quantlinks/state")
for arg in args:
    if arg.startswith("/"):
        require(arg == "/Library/Application Support/quantlinks/state",
                f"launchd must not invoke a non-bundled/uninstalled binary path: {arg}")
    require(arg != "/Library/Application Support/quantlinks/netd",
            "launchd must not invoke an uninstalled Application Support netd binary")
require("KeepAlive" in plist, "launchd KeepAlive must be configured")

helper_plist_path = pathlib.Path("packaging/launchd/org.quantlinks.tun-helper.plist")
require(helper_plist_path.exists(), f"missing {helper_plist_path}")
with helper_plist_path.open("rb") as handle:
    helper_plist = plistlib.load(handle)
require(helper_plist.get("Label") == "org.quantlinks.tun-helper", "tun-helper launchd Label mismatch")
require(helper_plist.get("BundleProgram") == "Contents/MacOS/quantlinks-tun-helper",
        "tun-helper launchd BundleProgram must invoke bundled helper")
require(helper_plist.get("RunAtLoad") is True, "tun-helper launchd RunAtLoad must be true")
require("KeepAlive" in helper_plist, "tun-helper launchd KeepAlive must be configured")

installer = pathlib.Path("packaging/windows/Install-NetdService.ps1")
require(installer.exists(), f"missing {installer}")
ps = installer.read_text(encoding="utf-8")
for needle in [
    "#Requires -RunAsAdministrator",
    "wintun.dll",
    "Copy-Item",
    "New-Service",
    "sc.exe failure",
    "quantlinks-netd",
]:
    require(needle in ps, f"{installer} missing {needle}")
require("-Verb RunAs" not in ps, f"{installer} must not self-elevate at runtime")

release_assets = [
    "packaging/linux/build-release.sh",
    "packaging/macos/build-universal.sh",
    "packaging/windows/build-release.ps1",
    "packaging/linux/README.md",
    "packaging/macos/README.md",
    "scripts/release/verify-reproducible.sh",
    "scripts/dev.sh",
    "scripts/release/generate-provenance.py",
    "scripts/release/notarize-macos.sh",
    "scripts/release/smoke-package.sh",
    "scripts/release/fork-rename.sh",
    "scripts/release/generate-supply-chain.sh",
    "scripts/release/reproducible_archive.py",
    "scripts/verify/unsafe-boundaries.sh",
    "scripts/verify/sanitizers.sh",
    "scripts/verify/miri.sh",
    "scripts/verify/property-tests.sh",
    "scripts/verify/kani.sh",
    "scripts/verify/fuzz-smoke.sh",
    "scripts/verify/fuzz-long.sh",
    "scripts/verify/simulators.sh",
    "scripts/verify/bench-netns.sh",
    "scripts/verify/summarize-benchmarks.py",
    "scripts/verify/commons-acceptance.sh",
    "scripts/verify/check-country-branches.py",
    "scripts/verify/cargo-policy.py",
    "scripts/verify/check-kani-compat.py",
    "scripts/verify/thread-sanitizer.sh",
    "scripts/verify/linux-integration.sh",
    "scripts/verify/hardware-measurements.sh",
    "scripts/verify/hardware_report.py",
    "scripts/verify/seed-fuzz-corpus.py",
    "scripts/verify/supply-chain-review.sh",
    "scripts/verify/supply-chain-diff.py",
    "scripts/verify/check-upstream-pins.py",
    "scripts/verify/check-lockfiles.py",
    "scripts/verify/check-release-process.py",
    "scripts/release/verify-release-evidence.py",
    "scripts/release/macos-signing.py",
    "scripts/verify/check-release-signing.py",
    "docs/supply-chain-pins.json",
    "docs/measurements/README.md",
    "docs/measurements/hardware-template.json",
    "docs/vectors/schema-v2.json",
    "docs/vectors/services-v2.json",
    "docs/decisions/0017-verification-assurance-hardware-measurement.md",
    "property-tests/Cargo.toml",
    "property-tests/Cargo.lock",
    "docs/verification.md",
]
for relative in release_assets:
    require(pathlib.Path(relative).is_file(), f"missing release asset {relative}")

windows_builder = pathlib.Path("packaging/windows/build-release.ps1").read_text(encoding="utf-8")
for needle in ["Get-PeMachine", "nasm", "wintun-embed", "node-daemon", "netctl", "CARGO_TARGET_DIR", "GetPathRoot"]:
    require(needle in windows_builder, f"Windows release builder missing {needle}")
installer_text = installer.read_text(encoding="utf-8")
for needle in ["Get-PeMachine", "NetdMachine", "WintunMachine", "0x8664"]:
    require(needle in installer_text, f"{installer} missing architecture check {needle}")

readme = pathlib.Path("packaging/README.md")
require(readme.exists(), f"missing {readme}")
readme_text = readme.read_text(encoding="utf-8")
for needle in [
    "SMAppService",
    "Wintun",
    "CAP_NET_ADMIN",
    "NoNewPrivileges=true",
    "ProtectSystem=strict",
]:
    require(needle in readme_text, f"{readme} missing {needle}")
# Self-hostable role units, desktop assets, installer, and Tauri config.
role_units = [
    "quantlinks-transport.service",
    "quantlinks-relay.service",
    "quantlinks-gateway.service",
    "quantlinks-bootstrap.service",
    "quantlinks-propagation.service",
    "quantlinks-update-server.service",
    "quantlinks-telemetry-collector.service",
]
for unit_name in role_units:
    unit_path = pathlib.Path("packaging/systemd") / unit_name
    require(unit_path.exists(), f"missing role unit {unit_path}")
    unit_text = unit_path.read_text(encoding="utf-8")
    for directive in [
        "NoNewPrivileges=true",
        "ProtectSystem=strict",
        "Restart=on-failure",
        "SystemCallFilter=@system-service",
        "User=quantlinks",
    ]:
        require(directive in unit_text.splitlines(), f"{unit_path} missing {directive}")
    require("CAP_SYS_ADMIN" not in unit_text, f"{unit_path} grants CAP_SYS_ADMIN")
    require("ExecStart=/usr/bin/quantlinks-" in unit_text, f"{unit_path} missing role ExecStart")
collector_unit = pathlib.Path("packaging/systemd/quantlinks-telemetry-collector.service").read_text(encoding="utf-8")
require("ConditionPathExists=/etc/quantlinks/telemetry-enabled" in collector_unit,
        "telemetry collector unit must remain opt-in gated by a sentinel file")

desktop_entry = pathlib.Path("packaging/linux/quantlinks.desktop")
require(desktop_entry.exists(), "missing Linux desktop entry")
desktop_text = desktop_entry.read_text(encoding="utf-8")
for needle in ["Exec=quantlinks-desktop %u", "MimeType=x-scheme-handler/p2p;", "Icon=quantlinks"]:
    require(needle in desktop_text, f"desktop entry missing {needle}")
mime_xml = pathlib.Path("packaging/linux/quantlinks-p2p.xml")
require(mime_xml.exists() and "x-scheme-handler/p2p" in mime_xml.read_text(encoding="utf-8"),
        "missing Linux p2p MIME registration")

for mac_asset in [
    "packaging/macos/Info.plist",
    "packaging/macos/quantlinks.entitlements",
    "packaging/macos/SMAppServiceRegistrar.swift",
    "crates/net-ui/src-tauri/Info.plist",
    "crates/net-ui/src-tauri/entitlements.plist",
]:
    require(pathlib.Path(mac_asset).is_file(), f"missing macOS packaging asset {mac_asset}")
mac_info = pathlib.Path("packaging/macos/Info.plist").read_text(encoding="utf-8")
require("org.quantlinks.control" in mac_info and "CFBundleURLSchemes" in mac_info,
        "macOS Info.plist missing bundle id or p2p URL scheme")
require("13.0" in mac_info, "macOS Info.plist must declare minimum system version 13.0")
tauri_info = pathlib.Path("crates/net-ui/src-tauri/Info.plist").read_text(encoding="utf-8")
require("13.0" in tauri_info, "Tauri Info.plist must declare minimum system version 13.0")
tauri_conf = pathlib.Path("crates/net-ui/src-tauri/tauri.conf.json").read_text(encoding="utf-8")
require('"minimumSystemVersion": "13.0"' in tauri_conf,
        "Tauri config must declare minimumSystemVersion 13.0")
macos_build = pathlib.Path("packaging/macos/build-universal.sh").read_text(encoding="utf-8")
require("quantlinks-daemon-registrar" in macos_build and "swiftc" in macos_build
        and "SMAppServiceRegistrar.swift" in macos_build
        and "register-daemon.sh" in macos_build
        and "-parse-as-library" in macos_build,
        "macOS build must compile the SMAppService registrar helper with -parse-as-library")
register_daemon = pathlib.Path("packaging/macos/register-daemon.sh").read_text(encoding="utf-8")
require("quantlinks-daemon-registrar" in register_daemon and "register" in register_daemon,
        "macOS register-daemon.sh must invoke the compiled SMAppService helper")
registrar = pathlib.Path("packaging/macos/SMAppServiceRegistrar.swift").read_text(encoding="utf-8")
require("SMAppService.daemon" in registrar and "org.quantlinks.netd.plist" in registrar,
        "macOS SMAppService registrar missing daemon registration")
notarize_text = pathlib.Path("scripts/release/notarize-macos.sh").read_text(encoding="utf-8")
require("notarytool submit" in notarize_text and "stapler staple" in notarize_text and "*.tar.gz" in notarize_text,
        "notarize script must reject raw tar.gz and support notarytool/stapler")
require(".tar.gz)" not in pathlib.Path("packaging/macos/build-universal.sh").read_text(encoding="utf-8"),
        "macOS build must not emit raw tar.gz notarization artifact")

nsi = pathlib.Path("packaging/windows/quantlinks.nsi")
require(nsi.exists(), "missing Windows NSIS installer script")
nsi_text = nsi.read_text(encoding="utf-8")
for needle in ["RequestExecutionLevel admin", "WriteUninstaller", "p2p", "Install-NetdService.ps1", "wintun.dll"]:
    require(needle in nsi_text, f"Windows NSIS script missing {needle}")
require("Function .onInit" in nsi_text and "Function un.onInit" in nsi_text
        and "SetRegView 64" in nsi_text,
        "Windows NSIS script must select the 64-bit registry view inside init functions")
require(not any(line == line.lstrip() and line.strip().startswith("SetRegView")
                for line in nsi_text.splitlines()),
        "Windows NSIS SetRegView is only valid inside Section or Function")
ps_installer = installer.read_text(encoding="utf-8")
for needle in ["NetctlExePath", "DesktopExePath", "WScript.Shell", "quantlinks.lnk"]:
    require(needle in ps_installer, f"Windows installer helper missing {needle}")
windows_builder_text = pathlib.Path("packaging/windows/build-release.ps1").read_text(encoding="utf-8")
for needle in ["quantlinks-desktop", "quantlinks-relay", "quantlinks-update-server", "makensis", "quantlinks.nsi"]:
    require(needle in windows_builder_text, f"Windows release builder missing {needle}")

tauri_conf = json.loads(pathlib.Path("crates/net-ui/src-tauri/tauri.conf.json").read_text(encoding="utf-8"))
csp = tauri_conf.get("app", {}).get("security", {}).get("csp", "")
for needle in ["default-src 'self'", "script-src 'self'", "object-src 'none'"]:
    require(needle in csp, f"Tauri CSP missing {needle}")
for forbidden in ["unsafe-inline", "unsafe-eval", "https://"]:
    require(forbidden not in csp, f"Tauri CSP contains forbidden {forbidden}")
directives = {}
for directive in csp.split(";"):
    parts = directive.split()
    if parts:
        require(parts[0] not in directives, f"Tauri CSP repeats {parts[0]}")
        directives[parts[0]] = parts[1:]
require(directives.get("frame-src") == ["http://127.0.0.1:*"],
        "Tauri CSP frame-src must allow only the loopback site preview origin")
require("child-src" not in directives, "Tauri CSP must not set child-src")
for name, sources in directives.items():
    for source in sources:
        if name == "frame-src" or (name == "connect-src" and source == "http://ipc.localhost"):
            continue
        require("://" not in source and "*" not in source and not source.lower().startswith("http"),
                f"Tauri CSP {name} contains remote origin {source}")
bundle = tauri_conf.get("bundle", {})
require(bundle.get("active") is True and bundle.get("fileAssociations"), "Tauri bundle/file association config incomplete")
require(bundle.get("macOS", {}).get("hardenedRuntime") is True, "Tauri macOS hardenedRuntime must be enabled")
require(bundle.get("macOS", {}).get("entitlements"), "Tauri macOS entitlements missing")
require(bundle.get("windows", {}).get("nsis"), "Tauri Windows NSIS config missing")
tauri_icons = bundle.get("icon", [])
require("icons/icon.png" in tauri_icons, "Tauri bundle icon list missing icons/icon.png")
require("icons/icon.ico" in tauri_icons,
        "Tauri bundle icon list missing icons/icon.ico required by tauri-build on Windows")
ico_path = pathlib.Path("crates/net-ui/src-tauri/icons/icon.ico")
require(ico_path.is_file(), f"missing Windows Tauri icon resource {ico_path}")
ico_bytes = ico_path.read_bytes()
require(len(ico_bytes) >= 6 and ico_bytes[:4] == b"\x00\x00\x01\x00" and
        int.from_bytes(ico_bytes[4:6], "little") >= 1,
        f"invalid Windows ICO header in {ico_path}")
png_path = pathlib.Path("crates/net-ui/src-tauri/icons/icon.png")
require(png_path.is_file() and png_path.read_bytes()[:8] == b"\x89PNG\r\n\x1a\n",
        f"missing or invalid PNG icon resource {png_path}")
caps = json.loads(pathlib.Path("crates/net-ui/src-tauri/capabilities/default.json").read_text(encoding="utf-8"))
permissions = caps.get("permissions", [])
require(set(permissions) <= {"core:default", "notification:default", "deep-link:default"},
        "Tauri capabilities grant unreviewed permissions")

# Tauri runs build/dev hooks from the app directory (crates/net-ui, the parent
# of src-tauri), not the repository root or src-tauri. Resolve hook paths from
# that directory so Windows/macOS/Linux runners fail fast here instead of in CI.
tauri_dir = pathlib.Path("crates/net-ui/src-tauri")
app_dir = pathlib.Path("crates/net-ui")
frontend_dist = pathlib.Path(tauri_conf.get("build", {}).get("frontendDist", ""))
require(frontend_dist and (tauri_dir / frontend_dist).resolve() == (app_dir / "web" / "dist").resolve(),
        f"Tauri frontendDist must resolve to crates/net-ui/web/dist: {frontend_dist}")
for hook in ["beforeBuildCommand", "beforeDevCommand"]:
    command = tauri_conf.get("build", {}).get(hook, "")
    require(command.strip() != "", f"Tauri {hook} is empty")
    require("cd .." not in command,
            f"Tauri {hook} must not depend on src-tauri working directory: {command}")
    require("crates/net-ui/web" not in command,
            f"Tauri {hook} must not use a repo-root path from the crates/net-ui cwd: {command}")
    require("cd web" in command,
            f"Tauri {hook} must cd into web relative to the crates/net-ui app directory: {command}")
    require((app_dir / "web" / "package.json").is_file(),
            f"Tauri {hook} frontend package.json is missing under {app_dir / 'web'}")
# Ensure the live Playwright lane is isolated from the default mock-server suite.
playwright_default = pathlib.Path("crates/net-ui/web/playwright.config.ts").read_text(encoding="utf-8")
require("testIgnore" in playwright_default and "live-e2e.spec.ts" in playwright_default,
        "default Playwright config must ignore live-e2e.spec.ts")
playwright_live = pathlib.Path("crates/net-ui/web/playwright.live.config.ts").read_text(encoding="utf-8")
require("live-e2e.spec.ts" in playwright_live and "testMatch" in playwright_live,
        "live Playwright config must select live-e2e.spec.ts")
live_spec = pathlib.Path("crates/net-ui/web/tests/live-e2e.spec.ts").read_text(encoding="utf-8")
require("QUANTLINKS_LIVE_URL" in live_spec and "test.skip" in live_spec,
        "live E2E spec must require live env configuration and skip otherwise")

for script_asset in [
    "scripts/release/build-desktop.sh",
    "scripts/release/live-e2e.sh",
]:
    require(pathlib.Path(script_asset).is_file(), f"missing release script {script_asset}")

role_asset_files = {
    "quantlinks-transport": "crates/node-daemon/src/bin/quantlinks-transport.rs",
    "quantlinks-relay": "crates/node-daemon/src/bin/quantlinks-relay.rs",
    "quantlinks-gateway": "crates/node-daemon/src/bin/quantlinks-gateway.rs",
    "quantlinks-bootstrap": "crates/node-daemon/src/bin/quantlinks-bootstrap.rs",
    "quantlinks-propagation": "crates/node-daemon/src/bin/quantlinks-propagation.rs",
    "quantlinks-identity": "crates/node-daemon/src/bin/quantlinks-identity.rs",
    "quantlinks-update-server": "crates/net-release/src/bin/quantlinks-update-server.rs",
    "quantlinks-policy-sign": "crates/net-policy/src/bin/quantlinks-policy-sign.rs",
    "quantlinks-telemetry-collector": "crates/net-obs/src/bin/quantlinks-telemetry-collector.rs",
}
for label, source in role_asset_files.items():
    require(pathlib.Path(source).is_file(), f"missing role entrypoint source {label}: {source}")

# Verification closure: schema/vector metadata, fuzz targets, and
# hardware/supply-chain assets must stay wired into the repository gates.
fuzz_manifest = pathlib.Path("fuzz/Cargo.toml").read_text(encoding="utf-8")
for target in ["decode_vpn_packets", "decode_sync_objects", "decode_update_objects",
               "decode_api_frames", "decode_air_framing", "mutate_quic_packets",
               "mutate_udp_datagrams"]:
    require(f'name = "{target}"' in fuzz_manifest, f"fuzz/Cargo.toml missing target {target}")
fuzz_smoke_script = pathlib.Path("scripts/verify/fuzz-smoke.sh").read_text(encoding="utf-8")
require("--test fuzz_smoke" in fuzz_smoke_script,
        "fuzz-smoke.sh must run the fuzz_smoke test target")
for crate in ["quantlinks-net-vpn", "quantlinks-net-sync", "quantlinks-net-update", "quantlinks-net-api",
              "quantlinks-net-auth", "quantlinks-net-crypto", "quantlinks-net-policy"]:
    require(f"  {crate}\n" in fuzz_smoke_script,
            f"fuzz-smoke.sh missing smoke suite for {crate}")
# The owner access CLI ships beside netd everywhere.
for builder in ["packaging/linux/build-release.sh", "packaging/macos/build-universal.sh",
                "packaging/windows/build-release.ps1", "scripts/release/verify-reproducible.sh"]:
    contents = pathlib.Path(builder).read_text(encoding="utf-8")
    require("quantlinks-accessctl" in contents, f"{builder} does not build quantlinks-accessctl")
for shipper in ["scripts/release/smoke-package.sh", "scripts/release/build-desktop.sh",
                "packaging/windows/Install-NetdService.ps1", "crates/net-ui/src-tauri/tauri.sidecar.conf.json",
                ".github/workflows/build-binaries.yml", ".github/workflows/release.yml"]:
    contents = pathlib.Path(shipper).read_text(encoding="utf-8")
    require("quantlinks-access" in contents, f"{shipper} omits quantlinks-access")
print("service-assets: systemd, launchd, Windows SCM/NSIS, Tauri, verification, and role assets validated", file=sys.stderr)
PY
}

run_ui() {
  require node
  require pnpm
  if [[ ! -d crates/net-ui/web/node_modules ]]; then
    echo "error: crates/net-ui/web/node_modules is missing; run pnpm install --frozen-lockfile in crates/net-ui/web" >&2
    exit 1
  fi
  (
    cd crates/net-ui/web
    pnpm run build
    pnpm run lint
    pnpm run typecheck
    pnpm exec playwright test
    pnpm run test:docs
  )
}

run_docs() {
  require cargo
  cargo run --quiet -p quantlinks-net-release --bin quantlinks-docs -- references --root . --check
  cargo run --quiet -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --check
  python3 scripts/verify/check-docs-links.py
  check_release_docs
}

run_policy_static() {
  require python3
  python3 scripts/verify/cargo-policy.py
  python3 scripts/verify/check-kani-compat.py
  python3 scripts/verify/check-country-branches.py
  python3 scripts/verify/check-feature-coverage.py
}

run_policy() {
  run_policy_static
  cargo test --locked -p quantlinks-net-policy --test policy
  cargo test --locked -p quantlinks-net-verification --test conformance
}

run_kani() {
  require python3
  python3 scripts/verify/check-kani-compat.py
  if command -v cargo-kani >/dev/null 2>&1 && [[ -x "${KANI_HOME:-$HOME/.kani}/kani-0.68.0/bin/kani-driver" ]]; then
    ./scripts/verify/kani.sh
  else
    echo "kani: local Kani 0.68.0 setup not found; compatibility checked; CI kani job runs proofs" >&2
  fi
}

run_shell() {
  require shellcheck
  shellcheck .githooks/pre-commit .githooks/commit-msg scripts/*.sh scripts/release/*.sh scripts/verify/*.sh packaging/linux/*.sh packaging/macos/*.sh packaging/identity/*.sh docs/whitepaper/*.sh
  bash scripts/verify/test-netns-smoke.sh
  bash scripts/verify/test-git-hooks.sh
}

run_live_e2e() {
  require node
  require pnpm
  require python3
  ./scripts/release/live-e2e.sh
}

run_coverage() {
  require cargo
  require python3
  ./scripts/verify/coverage.sh "$@"
}

run_changed() {
  require python3
  local output_file full rust_packages=""
  output_file="$(mktemp "${TMPDIR:-/tmp}/quantlinks-affected.XXXXXX")"
  trap 'rm -f "$output_file"' RETURN
  python3 scripts/ci/affected.py --staged --github-output "$output_file"
  value() {
    sed -n "s/^$1=//p" "$output_file" | tail -n 1
  }
  full="$(value full)"
  rust_packages="$(value rust_packages)"
  run_ast_grep
  run_semgrep
  run_deny
  run_license
  run_typos
  run_secrets
  if [[ "$full" == "true" ]]; then
    run_rust
    run_assets
    run_whitepaper
    run_docs
    run_policy
    run_kani
    run_shell
    SYSTEM_SKIP_UI=1 ./scripts/verify/system-integration.sh
    return
  fi
  if [[ "$(value rust)" == "true" ]]; then
    if [[ -z "$rust_packages" ]]; then
      echo "error: affected CI selected rust without packages" >&2
      exit 1
    fi
    IFS=',' read -r -a packages <<<"$rust_packages"
    run_rust_affected "${packages[@]}"
  fi
  # The Tauri shell is its own Cargo workspace outside the root workspace
  # metadata used by affected.py. Lint it whenever its files are staged so
  # clippy failures are caught before the Linux desktop CI job.
  if ! git diff --cached --quiet -- crates/net-ui/src-tauri; then
    run_desktop_affected_lint
  fi
  if [[ "$(value docs)" == "true" ]]; then
    run_docs
  fi
  if [[ "$(value ui)" == "true" ]]; then
    run_ui
  fi
  if [[ "$(value whitepaper)" == "true" ]]; then
    run_whitepaper
  fi
  if [[ "$(value shell)" == "true" ]]; then
    run_assets
    run_shell
  fi
  if [[ "$(value verification)" == "true" ]]; then
    run_policy
  fi
  if [[ "$(value system_integration)" == "true" ]]; then
    SYSTEM_SKIP_UI=1 ./scripts/verify/system-integration.sh
  fi
  if [[ "$(value kani)" == "true" ]]; then
    run_kani
  fi
}

mode="${1:-all}"
case "$mode" in
  all)
    run_rust
    run_ast_grep
    run_semgrep
    run_deny
    run_license
    run_typos
    run_secrets
    run_assets
    run_whitepaper
    run_docs
    run_policy
    run_kani
    run_shell
    ;;
  changed) run_changed ;;
  rust) run_rust ;;
  rust-lint) run_rust_lint ;;
  rust-tests) run_rust_tests ;;
  rust-affected)
    shift
    run_rust_affected "$@"
    ;;
  rust-lint-affected)
    shift
    run_rust_affected_lint "$@"
    ;;
  rust-tests-affected)
    shift
    run_rust_affected_tests "$@"
    ;;
  ast-grep) run_ast_grep ;;
  semgrep) run_semgrep ;;
  deny) run_deny ;;
  license) run_license ;;
  typos) run_typos ;;
  secrets) run_secrets ;;
  whitepaper) run_whitepaper ;;
  assets) run_assets ;;
  docs) run_docs ;;
  policy) run_policy ;;
  policy-static) run_policy_static ;;
  kani) run_kani ;;
  ui) run_ui ;;
  shell) run_shell ;;
  live-e2e) run_live_e2e ;;
  coverage)
    shift
    run_coverage "$@"
    ;;
  -h | --help) usage ;;
  *)
    usage >&2
    exit 2
    ;;
esac
