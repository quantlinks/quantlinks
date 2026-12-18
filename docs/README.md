# quantlinks documentation

This directory holds the versioned architecture specification, decision records,
and supporting documentation for quantlinks.

## Layout

- `quantlinks-whitepaper.pdf` — typeset, human-readable architecture whitepaper
  (the primary specification). Built from `whitepaper/quantlinks-whitepaper.typ`.
- `whitepaper/` — editable Typst source and build script for the whitepaper.
- `decisions/` — Architecture Decision Records (ADRs).
- `policy.md` — envelope cutoffs, wire budgets, intent presets, and PolicyBundle schema.
- `vectors/` — conformance vector notes (CC BY 4.0).
- `roles.md` — node roles and self-hostable network roles.
- `update-signing.md` — offline/HSM release-signing and one-time key-index policy.
- `threat-model.md` — residual risks and non-claims (including Profile C garlic routing).

The architecture text is licensed under CC BY 4.0 (see `../LICENSE-DOCS`).
Repository code is licensed under AGPL-3.0-only (see `../LICENSE`).

## Building the whitepaper

Requires Typst 0.15.1. The build uses only Typst's embedded fonts and a fixed
creation timestamp so the output is reproducible.

```sh
docs/whitepaper/build.sh                    # writes docs/quantlinks-whitepaper.pdf
docs/whitepaper/build.sh /tmp/check.pdf     # writes to another path
./scripts/lint.sh whitepaper                # builds and checks PDF matches source
```

CI runs the same check and fails if the committed PDF drifts from the Typst
source. Edit `whitepaper/quantlinks-whitepaper.typ`, rebuild, inspect the
rendered pages, and commit both source and PDF together.

## Documentation style

- Treat the whitepaper as the source of truth; keep section numbering and
  references stable when editing.
- ADRs record decisions that affect architecture, licensing, or governance.
- Operational runbooks are added to `docs/runbooks/` in later phases.
