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
`brew install gitleaks`), and runs the full `./scripts/lint.sh` suite
(including semgrep rules for hard-coded nonces/salts that mirror CodeQL
code-scanning checks).

## Before you push

Run the full local gate suite:

```sh
./scripts/lint.sh
```

`./scripts/lint.sh all` runs `rust`, `ast-grep`, `semgrep`, `deny`, `typos`,
`secrets`, `assets`, `whitepaper`, `docs`, `policy`, `kani`, and `shell`.
`ui` and `live-e2e` are separate gates and are not included in `all`. CI runs
the `all` gates plus a DCO check and must be green on Linux, macOS, and Windows.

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
