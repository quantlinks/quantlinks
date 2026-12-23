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
`brew install gitleaks`), and runs `./scripts/lint.sh changed`. The changed
mode uses `scripts/ci/affected.py` to mirror pull-request CI selection:
always-on scanners (`typos`, `ast-grep`, `semgrep`, `deny`, `secrets`) run for
every staged change; Rust checks run for affected workspace packages and their
reverse-dependency closure; documentation, UI, whitepaper, shell, policy, and
Kani checks run only for their paths; shared manifest, toolchain, lint, or
selector changes fall back to the full local gate suite (workflow changes
select the shell/verification and node-daemon-dependent lanes). Local changed mode
does not run the CI-only `live-e2e`, `desktop`, `system-integration`, `fuzz`,
`sanitizers`, or `privileged-network` lanes; the `ui` gate requires
`crates/net-ui/web/node_modules` and Playwright browsers when UI is affected.
`./scripts/lint.sh all` remains available for a full local run.

## Before you push

Run the full local gate suite:

```sh
./scripts/lint.sh
```

`./scripts/lint.sh all` runs `rust`, `ast-grep`, `semgrep`, `deny`, `typos`,
`secrets`, `assets`, `whitepaper`, `docs`, `policy`, `kani`, and `shell`.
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

## Code requirements

- Strict clippy and rustc lints are errors. Crates must inherit workspace lints
  via `[lints] workspace = true`.
- Unsafe code is forbidden outside approved platform crates
  (`net-transport-io`, `net-vpn`, `net-air-iface`), and every unsafe block
  needs a `SAFETY` comment.
- Untrusted input parsers need fuzz targets; cryptographic code needs NIST
  KAT vectors; state machines need property tests.
- No panics or unwraps on wire data. Errors propagate as typed results.
- Cryptographic primitives go through `net-crypto`; do not import provider
  crates elsewhere or add non-CNSA/Suite v1 algorithms or crates.
- Secret material never appears in configuration, logs, tests, or commits.
- Sign off your commits.

## Documentation

- The architecture whitepaper is typeset PDF built from
  `docs/whitepaper/quantlinks-whitepaper.typ`. When protocol behavior changes,
  update the Typst source, rebuild with `docs/whitepaper/build.sh`, inspect the
  rendered pages, and commit both source and PDF.
- Record lasting architecture, licence, or governance decisions as ADRs in
  `docs/decisions/`.

## Reporting security issues

Do not open a public issue for vulnerabilities. Follow
[SECURITY.md](SECURITY.md).
