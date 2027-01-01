# Contributing to quantlinks

Thanks for helping build quantlinks. Please read this before opening a PR.

## Licence and sign-off

- Code is licensed under **AGPL-3.0-only** (`LICENSE`).
- Documentation, specification, and conformance vectors are licensed under
  **CC BY 4.0** (`LICENSE-DOCS`).
- Every commit must carry a Developer Certificate of Origin 1.1 sign-off:

  ```sh
  git commit -s
  ```

  The trailer must look like `Signed-off-by: Your Name <you@example.com>`.
  CI checks every commit in a pull request. No CLA is required; you keep
  copyright and contributions go out under the same licence they came in on.

See [docs/decisions/0001-license.md](docs/decisions/0001-license.md).

## Prepare your environment

Install the pinned development dependencies (Rust toolchain, Node.js, pnpm,
Python 3, frontend dependencies, git hooks, and the full lint suite in one
command):

```sh
./scripts/install-dev-tools.sh          # macOS / Linux (also WSL or Git Bash)
pwsh ./scripts/install-dev-tools.ps1   # native Windows PowerShell
```

The installer is idempotent, reuses newer existing installs, and reports what
it changed; add `--dry-run` to preview. Use `--core` for only the tools needed
by `./scripts/dev.sh` and workspace builds, `--desktop` for Tauri desktop build
prerequisites, `--verification` for optional verification lanes (nightly Rust
with Miri, Kani 0.68.0, `cargo-llvm-cov`, `cargo-nextest`, and Playwright
browsers), or `--all` for everything. Tool versions are pinned in
`scripts/dev-tools.env`.

The fastest way to try the current branch is then the development launcher,
which builds the frontend and workspace binaries and starts a local node with
isolated state under `.dev/`:

```sh
./scripts/dev.sh
```

Core prerequisites for `./scripts/dev.sh` and workspace builds:

- Rust 1.100.1 via [rustup](https://rustup.rs); the pinned toolchain is in
  `rust-toolchain.toml` (`rustup show` installs it).
- Node.js 24 + pnpm 12.31.0 for the shared frontend and desktop bundle.
- Python 3 and bash for the local helper scripts (macOS/Linux, or WSL/Git Bash
  on Windows).
- Optional but recommended for reproducible desktop builds: the Linux Tauri
  dependencies and platform release tools listed in
  [docs/install.md](docs/install.md#build-from-source).

The repository hooks and the full local lint suite also use `gitleaks`,
`ast-grep`, `semgrep`, `cargo-deny`, `typos`, `shellcheck`, `reuse` (for
SPDX/licensing checks), and Typst 0.15.1 (for the whitepaper check). Optional
verification lanes use Kani 0.68.0 and nightly Rust for
fuzz/sanitizers/Miri, `cargo-llvm-cov` and `cargo-nextest` for coverage
visibility, and Playwright browsers for UI/tests.

Developer launcher commands (isolated state under `.dev/`; not part of the
installed production workflow):

```sh
./scripts/dev.sh                        # build, run netd desktop web, open authenticated URL
./scripts/dev.sh build                  # frontend + all workspace binaries
./scripts/dev.sh build --release        # optimized binaries
./scripts/dev.sh build --desktop        # also build the Tauri desktop shell
./scripts/dev.sh run                    # foreground netd with loopback web admin
./scripts/dev.sh desktop                # build and run the Tauri shell
./scripts/dev.sh stop                   # stop dev web netd and clear stale files
./scripts/dev.sh clean --dry-run        # preview generated/test artifacts
./scripts/dev.sh clean --all            # remove targets, node_modules, generated outputs
```

Check your toolchain and get install hints for anything missing:

```sh
./scripts/check-dev-tools.sh --core   # dev.sh and workspace build
./scripts/check-dev-tools.sh --lint   # hooks and full lint gate suite
./scripts/check-dev-tools.sh --all    # everything checked by this script
```

The installer uses the platform package managers (`brew`, `apt`, `dnf`,
`pacman`, `winget`, `choco`) for system build prerequisites and installs
missing CLI tools from their pinned official release archives (or `cargo
install` / hash-pinned Python requirements) into a user-local tools directory
when not already available. Missing system prerequisites such as Xcode Command
Line Tools, Visual Studio Build Tools, or NASM are reported with the exact
command to run. On Windows, run the bash helper scripts (`dev.sh`, `lint.sh`,
`install-hooks.sh`) from WSL or Git Bash; the PowerShell installer configures
the hooks and verifies its own installation.

## Workflow: focused change sets

Work on **one cohesive change set at a time** and open **one PR per change
set**. Do not stack a new change set on an unmerged PR.

Before starting, read the architecture whitepaper in `docs/` and relevant
design documents. Keep PRs focused; unrelated refactors belong in their own PR.

## Git hooks (pre-commit)

Install the repository hooks once per clone:

```sh
./scripts/install-hooks.sh
```

The pre-commit hook rejects staged text files with CRLF line endings (all text
files are normalized to LF by `.gitattributes`), runs `gitleaks git --staged`
on every commit (install gitleaks first, for example
`brew install gitleaks`), and runs `./scripts/lint.sh changed`. The commit-msg
hook rejects commits without a `Signed-off-by` DCO trailer (use
`git commit -s`, matching CI's `scripts/check-dco.sh`). The changed
mode uses `scripts/ci/affected.py` to mirror pull-request CI selection:
always-on scanners (`typos`, `ast-grep`, `semgrep`, `deny`, `license`, `secrets`) run for
every staged change; Rust checks run for affected workspace packages and their
reverse-dependency closure; documentation, UI, whitepaper, shell, policy, and
Kani checks run only for their paths; shared manifest, toolchain, lint, or
selector changes fall back to the full local gate suite (workflow changes
select the shell/verification and node-daemon-dependent lanes). Local changed mode
does not run the CI-only `live-e2e`, `desktop`, `system-integration`, `fuzz`,
`sanitizers`, or `privileged-network` lanes; the `ui` gate requires
`crates/net-ui/web/node_modules` and Playwright browsers when UI is affected.
`./scripts/lint.sh all` remains available for a full local run.

Do not bypass the hook with `git commit --no-verify` or `-n`: doing so skips
`cargo clippy --all-targets` and the Playwright UI suite, which are the checks
that catch test-only clippy lints and selector/DOM regressions before CI.

## Before you push

Run the full local gate suite (requires the lint tools listed above; use
`./scripts/check-dev-tools.sh --lint` to check them):

```sh
./scripts/lint.sh
```

`./scripts/lint.sh all` runs `rust`, `ast-grep`, `semgrep`, `deny`, `license`,
`typos`, `secrets`, `assets`, `whitepaper`, `docs`, `policy`, `kani`, and
`shell`.
`ui` and `live-e2e` are separate gates and are not included in `all`.

Pull-request CI selects affected lanes instead of running every gate. A
docs-only PR runs documentation checks and release/workflow preflights; Rust
changes test affected packages and their dependents on Linux, macOS, and Windows;
UI, tunnel, fuzz, Kani, sanitizer, and privileged-network lanes run only when
their paths or crates are affected. The complete suite still runs on pushes to
`main`, nightly, and merge-queue validation, and when a PR carries the `ci:full`
label or a manual dispatch requests it. Release tags run the release guard
workflow, not the complete CI suite. `ci-required` is the required fan-out
check: a failed lane fails it, while a deliberately skipped lane is reported as
skipped.
Changes to root manifests, toolchains, lint scripts, or the selector itself
force full mode; workflow changes select the shell/verification and
node-daemon-dependent lanes. See `scripts/ci/affected.py` and
`docs/release-engineering.md#ci-host-command-and-pages-delivery`.

## Coding standards

The repository uses these style and lint definitions, and CI enforces them:

- Rust: `rustfmt.toml`, `clippy.toml`, workspace lints in `Cargo.toml`
  (strict clippy and rustc lints are errors; crates inherit workspace lints),
  and `cargo fmt --check` / `cargo clippy` through `./scripts/lint.sh rust-lint`.
- Repository policy: ast-grep rules (`sgconfig.yml`, `rules/`), semgrep rules
  (`semgrep/rules.yml`), SPDX/REUSE headers and metadata (`REUSE.toml`),
  typos (`typos.toml`), shellcheck for scripts, and gitleaks for secrets.
- Frontend: strict TypeScript, Oxlint (`crates/net-ui/web/.oxlintrc.json`),
  and pnpm workspace settings in `crates/net-ui/web/package.json`.
- Formatting and line endings: `.editorconfig` plus LF normalization in
  `.gitattributes`.

Follow the surrounding code style, keep changes focused, and run the relevant
gates before pushing.

## Code requirements

- Strict clippy and rustc lints are errors. Crates must inherit workspace lints
  via `[lints] workspace = true`.
- Unsafe code is forbidden outside approved platform crates
  (`net-transport-io`, `net-vpn`), and every unsafe block needs a `SAFETY`
  comment. `net-air-iface` keeps `#![forbid(unsafe_code)]`.
- Untrusted input parsers need fuzz targets; cryptographic code needs NIST
  KAT vectors; state machines need property tests.
- No panics or unwraps on wire data. Errors propagate as typed results.
- Cryptographic primitives go through `net-crypto`; do not import provider
  crates elsewhere or add non-CNSA/Suite v1 algorithms or crates.
- Secret material never appears in configuration, logs, tests, or commits.
- Sign off your commits.

## Testing policy

Major new functionality MUST add or update automated tests for the new
behaviour in the appropriate test suite (unit, integration, property, Kani,
fuzz target, UI, or conformance), and bug fixes should include a regression
test where practical. Run the relevant tests with `cargo test --locked` or the
matching `./scripts/lint.sh` gate (for example `rust-tests`, `ui`, `kani`,
or `policy`); see [docs/verification.md](docs/verification.md) for the full
verification matrix and how to run it. Use `./scripts/lint.sh coverage` (or
`./scripts/verify/coverage.sh -p <crate>`) to inspect code coverage locally.
Documentation-only changes should still pass `./scripts/lint.sh docs` and the
policy checks.

## Code review expectations

Every change lands through a focused pull request with a green `ci-required`
check. Reviewers check correctness and fail-closed behavior, tests for new
behavior or regressions, unsafe/`SAFETY` boundaries, crypto staying inside
`net-crypto` with known-answer coverage, fuzz/property coverage for new
untrusted inputs or state machines, secret redaction, and documentation or
whitepaper updates. Review comments that block acceptance must be resolved or
explicitly declined with rationale in the pull request.

The renderer is an optional client for display and configuration. Reviewers
check that state, validation, authorization, protocol formats, orchestration,
and background work live in daemons or native apps, that each feature works
with the renderer closed and is reachable from `netctl`, and that one user
action maps to one daemon command. See [AGENTS.md](AGENTS.md).

Until a second maintainer is added, repository administrators may merge their
own pull requests using the documented admin bypass, but they must still run
the same checklist and record the self-review in the pull request. A separate
reviewer remains preferred for security-sensitive changes whenever one is
available.

## Good first tasks

Small, well-scoped contributions are welcome. Look for issues labelled
`good first issue` or `help wanted`, or propose a focused improvement in
[GitHub Discussions](https://github.com/quantlinks/quantlinks/discussions):
documentation fixes, translation review, additional tests or fuzz seeds,
accessibility checks, and platform installation testing are all useful. Read
[ROADMAP.md](ROADMAP.md) for current priorities and non-goals.

## Documentation

- The architecture whitepaper is typeset PDF built from
  `docs/whitepaper/quantlinks-whitepaper.typ`. When protocol behavior changes,
  update the Typst source, rebuild with `docs/whitepaper/build.sh`, inspect the
  rendered pages, and commit both source and PDF.
- Record lasting architecture, licence, or governance decisions as ADRs in
  `docs/decisions/`.
- Every workspace crate has a short `README.md` with its purpose, boundaries,
  key modules, and test command; update it when crate responsibilities change.

## Reporting security issues

Do not open a public issue for vulnerabilities. Follow
[SECURITY.md](SECURITY.md).
