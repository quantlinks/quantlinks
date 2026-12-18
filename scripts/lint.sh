#!/usr/bin/env bash
set -euo pipefail

cd "$(dirname "${BASH_SOURCE[0]}")/.."

usage() {
  cat <<'EOF'
Usage: scripts/lint.sh [all|rust|ast-grep|semgrep|deny|typos|secrets|whitepaper|shell]

Runs the quantlinks lint and security gates locally.
  all         Run every available gate (default).
  rust        Format, clippy, rustdoc, and tests across the workspace.
  ast-grep    Validate and run structural Rust policy rules.
  semgrep     Run supply-chain, workflow, and secret-logging rules.
  deny        Check advisories, licenses, bans, and sources.
  typos       Spell-check code and documentation.
  secrets     Scan git history and the working tree for secret material.
  whitepaper  Rebuild the PDF and verify it matches the committed artifact.
  shell       ShellCheck the lint and build scripts.
EOF
}

require() {
  if ! command -v "$1" >/dev/null 2>&1; then
    printf 'error: %s is required for this gate but was not found on PATH\n' "$1" >&2
    exit 1
  fi
}

has_members() {
  local count
  count="$(cargo metadata --no-deps --format-version 1 |
    python3 -c 'import json, sys; print(len(json.load(sys.stdin)["packages"]))')"
  [[ "$count" -gt 0 ]]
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

check_workspace_lints() {
  cargo metadata --no-deps --format-version 1 |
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

run_rust() {
  require cargo
  require python3
  cargo metadata --no-deps --format-version 1 >/dev/null
  if ! has_members; then
    echo "rust: workspace has no member crates yet; manifest validated, skipping build lints"
    return 0
  fi
  check_workspace_lints
  check_test_mutations
  cargo fmt --all -- --check
  cargo clippy --workspace --all-targets --all-features -- -D warnings
  RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps
  cargo test --workspace --all-targets --all-features
  cargo run --quiet -p net-envelope --bin check-wire-budgets
  cargo run --quiet -p net-air --bin check-airtime-gate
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
  if ! has_members; then
    echo "deny: workspace has no member crates yet; skipping dependency checks"
    return 0
  fi
  require cargo-deny
  cargo deny check advisories bans licenses sources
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

run_shell() {
  require shellcheck
  shellcheck .githooks/pre-commit scripts/*.sh docs/whitepaper/*.sh
}

mode="${1:-all}"
case "$mode" in
  all)
    run_rust
    run_ast_grep
    run_semgrep
    run_deny
    run_typos
    run_secrets
    run_whitepaper
    run_shell
    ;;
  rust) run_rust ;;
  ast-grep) run_ast_grep ;;
  semgrep) run_semgrep ;;
  deny) run_deny ;;
  typos) run_typos ;;
  secrets) run_secrets ;;
  whitepaper) run_whitepaper ;;
  shell) run_shell ;;
  -h | --help) usage ;;
  *)
    usage >&2
    exit 2
    ;;
esac
