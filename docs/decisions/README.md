# Architecture decision records

Decisions with lasting architectural, licensing, or governance impact are
recorded here as ADRs.

## Process

1. Copy `template.md` to `NNNN-short-title.md` using the next four-digit number.
2. Fill in status, context, decision, consequences, and alternatives.
3. Open a PR; the ADR is accepted when the PR is merged unless explicitly marked
   proposed.
4. Never rewrite an accepted ADR; supersede it with a new ADR that links back.

## Index

- [0001 — Licence: AGPL-3.0-only for code, CC BY 4.0 for docs](0001-license.md)
- [0002 — Whitepaper format: Typst-built PDF](0002-whitepaper-format.md)
- [0003 — Use published noq-proto without default features](0003-noq-proto.md)
- [0004 — Platform UDP drivers and runtime split for net-transport-io](0004-transport-io-platform-drivers.md)
- [0005 — Content Merkle layout, compression manifests, and CRDT backends](0005-content-sync-backends.md)
- [0006 — Overlay DHT records, Profile A routing, and Profile B spanning mesh](0006-overlay-dht-mesh.md)
- [0007 — Profile C garlic tunnels, guard isolation, and F2F darknet](0007-profile-c-garlic-privacy.md)
- [0008 — Constrained E0 parcel framing, ceremony ratchet, and durable custody](0008-constrained-parcel-storage.md)
- [0009 — Airtime ledger, policy-driven regulatory profiles, and air-interface drivers](0009-airtime-ledger-interface-drivers.md)
- [0010 — DTN contact plans, custody routing, deep-space authority, and link resilience](0010-dtn-contact-plans-resilience.md)
- [0011 — Cross-platform VPN, prefix UCANs, kill switch, and split-DNS resolver](0011-vpn-resolver.md)
- [0012 — Live transport, DoQ, Wintun, and serial hardware dependencies](0012-live-transport-dependencies.md)
- [0013 — Media codec engine boundary, reference codecs, capture, and MOS](0013-media-codecs-capture-and-mos.md)
- [0014 — E0 fountain codec is a non-interoperable profile, not RFC 6330 RaptorQ](0014-raptorq-rfc6330-profile.md)
- [0015 — Live daemon workload services and HTTP/3 gateway dependency path](0015-live-workload-services.md)
- [0016 — Desktop packaging, platform installers, role binaries, and reference service roles](0016-desktop-packaging-and-role-distribution.md)
- [0017 — Verification closure, conformance v2, and author-run hardware measurements](0017-verification-assurance-hardware-measurement.md)
- [0018 — CI reliability, validated host commands, and full documentation delivery](0018-ci-reliability-host-commands-docs-pages.md)
- [0019 — Documentation link integrity and locale review ledger](0019-docs-link-integrity-and-locale-review.md)
- [0020 — Bounded storage-retention and quota soak coverage](0020-storage-retention-and-quota-soak.md)
- [0021 — Polished docs-site presentation and alpha status](0021-docs-site-presentation-and-alpha-status.md)
- [0022 — Dependency lockfile coverage, desktop advisory floors, and docs-site E2E](0022-dependency-lockfiles-and-docs-e2e.md)
- [0023 — Release cutting, grouped release notes, and draft-first publishing](0023-release-process-and-draft-publishing.md)
- [0024 — macOS signing credential automation and release-evidence verification](0024-release-signing-and-evidence-verification.md)
- [0025 — Live signed-update control plane in the daemon and CLI](0025-live-update-control-plane.md)
- [0026 — Update control-plane web/Tauri parity and diagnostics UI](0026-update-control-ui-parity.md)
- [0027 — Allowlisted update fetch, support-bundle workflow, and full-stack diagnostics](0027-update-fetch-support-diagnostics.md)
- [0028 — External LoRa radio modems: RNode preferred, KISS fallback](0028-external-radio-modem-support.md)
- [0029 — Identity-native mesh and link layer, wire-incompatible with Reticulum](0029-identity-native-mesh-links.md)
- [0030 — Consent-based telemetry, authenticated collectors, and public datasets](0030-consent-based-telemetry.md)
- [0031 — Private support-bundle inbox and authorized agent access](0031-support-inbox.md)
- [0032 — Schema-driven control plane and local-first web administration](0032-schema-driven-control-plane.md)
- [0033 — NAT traversal low-risk hardening and rejected implementations](0033-nat-traversal-low-risk-hardening.md)
- [0034 — First-run desktop onboarding and docs refresh](0034-first-run-desktop-onboarding-and-docs-refresh.md)
- [0035 — Selective USWDS alignment for the desktop UI and docs site](0035-uswds-aligned-desktop-and-docs.md)
- [0036 — Secure DHT discovery and NAT traversal](0036-secure-dht-discovery-and-nat-traversal.md)
- [0037 — Chunked access objects and transactional state](0037-access-objects-and-transactional-state.md)
- [0038 — Access content termination and delivery](0038-access-content-termination.md)
- [0039 — Personal identities and device directories](0039-personal-identities.md)
- [0040 — Owner presence for sensitive operations](0040-owner-presence.md)
- [0041 — Remote access transport](0041-remote-access-transport.md)
- [0042 — Four-plane access boundary](0042-four-plane-access-boundary.md)
- [0043 — Peer workflow channel and daemon identity policy](0043-workflow-channel-and-identity-policy.md)
- [0044 — Signed VPN groups and the daemon tunnel data plane](0044-vpn-groups-and-data-plane.md)
- [0045 — Native media process, codecs, and live media transport](0045-native-media-process.md)
- [0046 — Site publication and preview isolation](0046-site-publication-and-preview-isolation.md)
- [0047 — Client and daemon boundary for lifecycle, contacts, settings, and status](0047-client-daemon-boundary.md)
