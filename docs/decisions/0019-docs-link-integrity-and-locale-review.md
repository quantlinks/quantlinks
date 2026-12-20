# 0019 — Documentation link integrity and locale review ledger

- Status: accepted
- Date: 2026-12-20

## Context

The localized documentation site is published to GitHub Pages and rendered
offline in the app. Markdown cross-links previously rendered as `.md` URLs in
generated HTML, which break on the static site, and machine-generated
translations were marked only by a boolean in each locale catalog with no
auditable human-review ledger. Broken docs links or unreviewed locale status
could drift silently.

## Decision

- Rewrite local `.md` cross-links to generated `.html` site pages during docsgen
  rendering, preserving navigation within each locale and relative runbook
  paths.
- Add `scripts/verify/check-docs-links.py`, run by `./scripts/lint.sh docs`
  (and therefore pre-commit/CI/Pages validation). It checks repository Markdown
  links resolve to real files and generated `docs/site` links stay inside the
  site and resolve to generated files; generated pages must not link raw `.md`
  sources.
- Add `docs/i18n/review-status.json` (`quantlinks-locale-review-v1`) recording
  source/pending-human-review status per locale. Docsgen validates every launch
  locale entry, requires pending translations to have no reviewer, and rejects
  unknown locales. (The docs-site pseudo-locale was later removed; the desktop
  and web UI keep their layout-testing pseudo-locale separately.)
- Keep the existing site footer notices and release CI docs gate; add
  docs-integrity regression tests and documentation updates.

## Consequences

Broken internal links and accidental machine-translation review claims fail
local lint and Pages deployment before publication. Translations remain
machine-generated pending human review; the ledger makes that status explicit
without claiming translation quality.
