# 0002 — Whitepaper format: Typst-built PDF

- **Status:** accepted
- **Date:** 2026-12-16
- **Deciders:** project owner

## Context

The architecture was originally authored as Markdown. It is published as a
human-readable whitepaper under `docs/` and needs stable, polished typography
with tables, a table of contents, page numbering, clickable references, and
reproducible builds.

## Decision

- The primary specification is `docs/quantlinks-whitepaper.pdf`.
- Its editable source is the Typst project at
  `docs/whitepaper/quantlinks-whitepaper.typ`.
- `docs/whitepaper/build.sh` compiles with Typst 0.15.1, embedded fonts only,
  and a fixed `--creation-timestamp` so output is byte-reproducible.
- CI rebuilds the PDF and fails if the committed artifact differs.
- The original Markdown is conversion input only and is not committed as the
  primary specification.

## Consequences

- Contributors edit Typst source and commit the rebuilt PDF in the same PR.
- Rendered pages are visually inspected before merge for table fit and layout.
- No separate HTML edition is produced by the whitepaper build; it can be added
  later from the same source if needed.

## Alternatives considered

- **Markdown on GitHub:** rejected; the owner asked for a typeset whitepaper.
- **LaTeX:** viable but heavier toolchain; Typst gives equivalent quality with
  a single pinned binary.
- **HTML site only:** deferred; PDF is the required whitepaper format.
