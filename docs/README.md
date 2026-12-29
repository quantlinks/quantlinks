# Documentation guide

This guide is for contributors maintaining the repository documentation,
in-app documentation, whitepaper, and localized static site.

## Layout

- `home.md` — product landing page content for the localized documentation site.
- `comparison.md` — competitor chart, features matrix, and when to choose quantlinks versus nearby overlays and VPNs.
- `use-cases.md` and `use-cases/` — goal-oriented walkthroughs for encrypted chat, file transfer, decentralized web, VPNs, sandboxed services, voice/video, and constrained/DTN links.
- `mesh-network-guide.md` — multi-node RNode/KISS mesh setup, signed spectrum policy, verification, and troubleshooting.
- `quantlinks-whitepaper.pdf` — typeset, human-readable architecture whitepaper
  (the primary specification). Built from `whitepaper/quantlinks-whitepaper.typ`.
- `whitepaper/` — editable Typst source and build script for the whitepaper.
- `decisions/` — Architecture Decision Records (ADRs).
- `quickstart.md` — first-run quick start for the desktop app and first message.
- `two-node-tutorial.md` — self-contained two-node walkthrough for a first message.
- `app-guide.md` — task-oriented walkthrough of the desktop/web control plane and every app workflow.
- `install.md` — platform installation, service setup, upgrades, and source builds.
- `user-guide.md` — UI surfaces, CLI workflows, privacy defaults, and daily use.
- `operator-guide.md` — roles, services, updates, telemetry, recovery, and release ops.
- `cli-reference.md` — `netctl`, `netd`, role binaries, and tooling flags.
- `access-protocol.md` and `access-reference.md` — third-party access and application data.
- `configuration-guide.md` — layered config, policy bundles, provenance, and plan/apply.
- `settings-reference.md` — every setting with defaults, allowed values, restrictions, and UI behavior.
- `features.md` — user-facing capability catalog, app entry points, requirements, and limits.
- `programs.md` — every binary/script, purpose, defaults, and restrictions.
- `networking-guide.md` — envelopes, transport, routing profiles, resolver, VPN, and kill switch.
- `mesh-links-design.md` — identity-native mesh, fast-link, consent-based telemetry, web control, and private support-sharing design.
- `content-guide.md` — blobs/transfers, `p2p://` sites, CRDT sync, and media.
- `plugins-guide.md` — plugin manifests, tokens, sandbox, limits, and IPC.
- `constrained-guide.md` — E0 radio framing, airtime/regulatory, custody, DTN, and resilience.
- `radio-hardware.md` — LoRa board flashing (RNode/KISS), `[radio]` configuration, verification, and troubleshooting.
- `identity-guide.md` — custody, suite lifecycle, pq-UCAN capabilities, and admin sessions.
- `observability-guide.md` — telemetry, qlog/metrics, support bundles, doctor, and emergency stop.
- `limits.md` — consolidated numeric limits, cutoffs, and non-goals.
- `troubleshooting.md` — diagnostics, host-state repair, packaging, and Pages checks.
- `policy.md` — envelope cutoffs, wire budgets, intent presets, PolicyBundle schema, and offline signing with `quantlinks-policy-sign`.
- `roles.md` — node roles and self-hostable network roles.
- `api-reference.md` — generated proto3 management API reference.
- `config-reference.md` / `config-schema.json` — generated from the `net-config` JSON Schema.
- `update-signing.md` — offline/HSM release-signing and one-time key-index policy.
- `release-process.md` — cutting releases from Actions or locally, draft release review, release notes, and publishing checklist.
- `release-engineering.md` — reproducible builds, packaging, channels, SBOM/SLSA provenance, and offline signing workflow.
- `verification.md` — eight-stage continuous verification pipeline, threshold policy, and commons acceptance.
- `vectors/` — published CC BY 4.0 role conformance vectors and third-party verification instructions.
- `runbooks/` — relay operation, identity rotation, orphaned-route recovery, incident response, telemetry collector operation, and private support sharing.
- `threat-model.md` — residual risks and non-claims (including Profile C garlic routing).
- `../SECURITY.md` — vulnerability reporting, disclosure policy, scope, and supported versions (built into the site as the Security policy page).
- `measurements/` — author-run hardware measurement harness notes and metadata template.
- `assets/` — static documentation images copied into the generated docs site (for example `assets/screenshots/`). Regenerate control-plane screenshots from `crates/net-ui/web` with `pnpm run screenshots:docs`.
- `i18n/` — localized documentation site strings for the five launch locales plus `review-status.json` human-review ledger validated by docsgen.
- `site/` — generated localized static documentation site (checked by `./scripts/lint.sh docs`) with search, theme toggle, responsive navigation, and section tables of contents, deployed to GitHub Pages at https://quantlinks.github.io/quantlinks/ by `.github/workflows/pages.yml`. Theme source assets live under `crates/net-release/assets/docs/`.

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
source. Edit `docs/whitepaper/quantlinks-whitepaper.typ`, rebuild, inspect the
rendered pages, and commit both source and PDF together.

## Documentation style

- Treat the whitepaper as the source of truth; keep section numbering and
  references stable when editing.
- ADRs record decisions that affect architecture, licensing, or governance.
- Operational runbooks live in `docs/runbooks/` and are built into the localized static site.
- Use `> [!NOTE]`, `> [!TIP]`, `> [!WARNING]`, and `> [!IMPORTANT]` callouts
  sparingly for prerequisites and safety notes.

## Building the localized docs site

Requires the pinned Rust toolchain:

```sh
cargo run -p quantlinks-net-release --bin quantlinks-docs -- references --root . --write
cargo run -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --write
cargo run -p quantlinks-net-release --bin quantlinks-docs -- build --root . --output docs/site --check
```

The build fails on a missing launch locale, missing translation string, unmarked
machine-generated translation, missing policy/reference asset, stale generated
API/config reference, or a missing in-app docs anchor.
