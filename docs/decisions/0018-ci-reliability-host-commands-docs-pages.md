# 0018 — CI reliability, validated host commands, and full documentation delivery

- Status: accepted
- Date: 2026-12-19

## Context

Scheduled continuous verification exposed two release-gate reliability gaps:
fuzz builds compile workspace dependencies with debug assertions/lints that can
trip enum-size policy only in the scheduled lane, and the reproducible-build job
did not build the shipped frontend bundle required by the embedded desktop
binary. On the product surface, Windows route programming still returned an
unimplemented error and host command construction needed explicit injection
validation. Documentation also needed a single consumable entry point for new
users, operators, and reviewers, published through GitHub Pages.

## Decision

- Keep the documented `variant_size_differences` allowance on
  `net-sync::Backend`, add release-profile fuzz-bin compilation to `fuzz-smoke`,
  and add `scripts/verify/check-workflows.py` plus Rust regression tests that
  validate scheduled workflow prerequisites and local script references.
- Build the frontend bundle before scheduled desktop reproducibility and print
  captured build logs on failure; fail fast with an actionable error when the
  desktop bundle is absent.
- Validate IPv4/IPv6 CIDR route prefixes and generate per-OS host command plans
  (`ip`, `route`, or PowerShell `New-NetRoute`/`Remove-NetRoute`), rejecting
  whitespace/control/injection input before spawning any host process. Treat
  Windows route commands as validated command plans with unit tests on all
  target dialects.
- Keep platform keystore subprocess secret hygiene checked by tests and add an
  executable pinned-upstream upgrade plan artifact to the scheduled supply-chain
  review.
- Publish a full documentation set (quick start, install, user guide, operator
  guide, CLI reference, configuration guide, troubleshooting) localized through
  docsgen and deployed to GitHub Pages at https://quantlinks.github.io/quantlinks/
  from the validated `docs/site` output via a pinned-action Pages workflow.

## Consequences

Scheduled and PR workflows fail at the earliest localizable point, Windows route
programming has an explicit PowerShell implementation rather than a placeholder,
and route strings cannot reach a shell/PowerShell parser without strict CIDR
validation. GitHub Pages deployment requires the repository Pages source to be
set to GitHub Actions. Docs remain generated and checked from the repository,
so documentation drift is caught by `./scripts/lint.sh docs` and workflow drift
by pre-commit/CI preflight checks. Residual platform-specific runtime behavior
of Windows PowerShell/SCM and OS keystores still requires native runner or
operator smoke validation; no universal kernel or keystore guarantee is claimed.
