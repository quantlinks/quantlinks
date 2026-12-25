# 0031 — Selective USWDS alignment for the desktop UI and docs site

- **Status:** accepted
- **Date:** 2026-12-25
- **Deciders:** maintainers / owner

## Context

The control-plane renderer (`crates/net-ui/web`) and the generated
documentation site (`crates/net-release/assets/docs`) both need to stay
accessible, legible, and consistent while remaining offline-capable,
localized, CSP-safe, and lightweight. The U.S. Web Design System (USWDS
3.14.0) offers public-domain (CC0) design tokens, accessibility guidance,
and tested component patterns, but its full package is large (about 18.5 MB
unpacked; 527 KB minified CSS and 79 KB minified JS before fonts and images).
USWDS is also light-theme-first and Latin-font-oriented, while quantlinks
ships dark and light themes, Arabic RTL, CJK typography, and bundled Noto
variable fonts.

## Decision

Use USWDS as a **design-token and accessibility-pattern reference**, not as a
vendored runtime dependency. Do not ship USWDS CSS/JS, do not replace the
bundled multilingual fonts, and do not adopt U.S. government banner or
identifier affordances (quantlinks is not a government site). Base interfaces
on the existing compact, self-contained stylesheets, aligned to USWDS values
and guidance where it improves contrast, focus visibility, form semantics, and
document structure.

### Desktop renderer

- Keep the USWDS-aligned light/dark palette, federal-blue primary tones, and
  warm/blue focus tokens in `crates/net-ui/web/src/style.css`, and respect
  `prefers-reduced-motion`.
- Use USWDS form guidance: label/hint relationships via `aria-describedby`,
  scoped table headers, captions, and a keyboard-focusable horizontal scroll
  region for dense data tables.
- Expose completed wizard steps to assistive technology in addition to the
  visual checkmark, and keep `aria-current="step"` on the active step.
- Preserve the existing axe WCAG 2 A/AA coverage and extend it to dark mode.

### Docs site

- Keep the static Rust-generated site and self-contained assets. Align focus
  rings, alert/tag treatments, prose measure, and table presentation with
  USWDS tokens and patterns while preserving dark-first theming and RTL/CJK
  behavior.
- Follow USWDS accessibility patterns in generated markup: a skip link that
  targets a focusable main landmark, a labeled navigation landmark for the
  in-page table of contents with `aria-current="location"`, and an informational
  alert on machine-translated pages.
- Keep client-side search as an enhancement over safe, localized links:
  announce result counts through a polite live region, support arrow-key and
  Escape navigation, and retain the existing safe-href and no-`innerHTML`
  constraints enforced by Rust/CI tests.
- Announce copy-button state changes through both the button's accessible name
  and a live region.

## Consequences

### Positive

- No new runtime dependencies, no multi-hundred-KB framework payload, and no
  change to the offline/CSP trust boundary.
- Accessibility semantics improve for forms, tables, search, copy actions,
  and navigation across desktop and docs surfaces.
- Multilingual coverage, dark mode, and existing brand styling are preserved.

### Negative / costs

- We track selected USWDS token values and patterns by hand rather than
  receiving framework updates automatically; periodic review is required.
- Visual updates to the docs site and any changed desktop screenshots need
  intentional review.

### Implementation notes

- Desktop tokens and accessibility updates live in
  `crates/net-ui/web/src/style.css`, `dom.ts`, `setup.ts`, and `views.ts`.
- Docs markup and assets live in `crates/net-release/src/docsgen.rs` and
  `crates/net-release/assets/docs/`.
- USWDS is licensed mostly CC0; bundled fonts/icons are not copied into this
  repository under this decision.
