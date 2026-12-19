# 0022 — Dependency lockfile coverage, desktop advisory floors, and docs-site E2E

- Status: accepted
- Date: 2026-12-20

## Context

GitHub Dependabot reported a moderate unsoundness advisory for `glib 0.18.5`
(GHSA-wrw7-89jp-8q8g / RUSTSEC-2024-0429) in the standalone Tauri desktop
lockfile. The root workspace Dependabot configuration did not cover the nested
Tauri, fuzz, property-test, or frontend lockfiles, and the docs-site client
search path logic was only covered by static checks after a previous CodeQL
fix. Missing runtime coverage allowed a relative-link bug to survive until
manual browser verification.

## Decision

- Upgrade the Tauri desktop stack to exact ``tauri = 2.13.1`` and
  ``tauri-build = 2.8.1`` pins with MSRV 1.92, regenerating
  `crates/net-ui/src-tauri/Cargo.lock` so Linux GTK bindings resolve GLib
  0.22.11 (past the advisory floor 0.20.0).
- Record desktop exact pins and advisory floors in
  `docs/supply-chain-pins.json`, and add
  `scripts/verify/check-lockfiles.py` (wired into `./scripts/lint.sh deny` and
  supply-chain review) to verify:
  - every Cargo.lock and package-lock.json is covered by `.github/dependabot.yml`;
  - the Tauri manifest and lockfile agree on exact pins;
  - desktop advisory floors are met.
- Extend `.github/dependabot.yml` to weekly updates for `/`,
  `/crates/net-ui/src-tauri`, `/fuzz`, `/property-tests`,
  `/crates/net-ui/web` (npm), and GitHub Actions.
- Add docs-site Playwright smoke tests
  (`crates/net-ui/web/playwright.docs.config.ts`, `tests-docs/`) covering
  root/nested search links, theme persistence, code-copy, mobile navigation, and
  RTL/localized layout, and run them in the CI UI job and `./scripts/lint.sh ui`.
- Add workflow preflight and Rust test enforcement for the docs-site smoke step
  and lockfile policy gate.

## Consequences

The known GLib advisory is removed from the desktop lockfile and guarded by an
advisory-floor check so it cannot regress silently. Dependabot now sees every
tracked lockfile, and docs-site navigation/UI regressions fail CI instead of
requiring manual browser probing. The Tauri upgrade requires Rust 1.92+ (the
repository toolchain is pinned at 1.100.1) and remains pinned separately from
the root workspace dependency graph.
