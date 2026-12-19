# 0023 — Release cutting, grouped release notes, and draft-first publishing

- Status: accepted
- Date: 2026-12-20

## Context

The Release workflow built artifacts and published a GitHub release directly
from a tag push, with no supported maintainer path to compute/bump the version,
regenerate generated outputs, draft release notes, or review artifacts before
publication. Version strings are synchronized across crate manifests, lockfiles,
desktop metadata, frontend package metadata, and generated docs/frontend output.

## Decision

- Add `.github/workflows/cut-release.yml` for manual release cuts on `main` with
  a preview/dry-run mode, a protected `release-cut` environment and
  `RELEASE_CUT_TOKEN` only in the final push step, and no persisted checkout
  credentials.
- Add `scripts/release/cut-release.py` supporting preflight-only, dry-run,
  prepare-only (version sync, generated docs/frontend rebuild, release-notes
  generation, DCO-signed commit, annotated tag), push-only safety checks, and
  a local fallback workflow.
- Add `scripts/release/generate-release-notes.py` grouping Conventional Commits
  into Breaking Changes, Features, Fixes, Other Changes, and Full Changelog.
- Change `.github/workflows/release.yml` to validate exact semantic tags against
  the crate version, create/refresh a draft release before builds, attach all
  platform artifacts and supply-chain evidence to the draft, verify draft/tag/
  asset coverage, and leave publication to a maintainer after offline
  ML-DSA-87 + LMS/XMSS manifest signing.
- Add `docs/release-process.md`, update release/verification/operator docs, and
  add `scripts/verify/check-release-process.py` self-tests wired into lint and
  workflow preflight.

## Consequences

Release cuts are reviewable before tagging and releases remain drafts until a
maintainer publishes them. The push boundary is isolated to a protected token
and verified commit/tag state; direct `GITHUB_TOKEN` publishing is removed.
Offline key custody remains unchanged: CI only creates unsigned manifest
templates and never receives HSM/private signing keys.
