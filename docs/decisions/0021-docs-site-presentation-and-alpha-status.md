# 0021 — Polished docs-site presentation and alpha status

- Status: accepted
- Date: 2026-12-20

## Context

The generated localized documentation site and language chooser were serviceable
but plain and hard to scan: a single header block, unstyled navigation, no
search, no theme control, no table of contents, and no code-copy affordances.
The README still described the project as being in the architecture and design
stage even though it is now in alpha testing, and product documentation carried
internal build-stage labels that have no bearing on the finished product.

## Decision

- Ship a self-contained, polished docs theme from
  `crates/net-release/assets/docs/` (`site.css`, `site.js`, `logo.svg`): sticky
  header with brand and alpha badge, grouped responsive sidebar navigation,
  right-hand section table of contents with scroll spy, dark/light theme toggle
  with persisted preference and system fallback, locale-aware client-side
  search over generated search indexes, copyable code blocks with language
  labels, accessible skip link/labels, and RTL-aware layout.
- Generate a per-locale `search-index.js` and apply the same visual system to
  the root language chooser and every localized page.
- Keep docs pages free of inline scripts; external theme/search scripts are
  deferred and marked up with the page locale.
- Extend `scripts/verify/check-docs-links.py` to require the generated theme
  assets/search indexes and reject internal build-stage references in Markdown
  documentation.
- Mark the project status as alpha testing in the README while preserving the
  prototype and no-external-security-review notices.

## Consequences

Docs pages are more readable and navigable on desktop and mobile, can be used
offline with system fonts, and fail lint/Pages validation if theme assets,
search indexes, links, or stage-free documentation regress. The site remains a
static GitHub Pages artifact with no external runtime dependency.
