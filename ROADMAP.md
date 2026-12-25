# quantlinks roadmap (next 12 months)

This roadmap describes what the quantlinks project intends to work on over the
next year and what it explicitly does not intend to do. It is a volunteer-run
project at alpha stage; priorities may shift as testing, security review, and
community feedback uncover issues. Detailed design authority remains with the
architecture whitepaper and the ADRs in [docs/decisions/](docs/decisions/).

## Goals

1. **Move from alpha toward a reviewable beta.** Stabilise the wire protocol
   and public APIs where the whitepaper already defines them, close the
   highest-risk items in [docs/threat-model.md](docs/threat-model.md), and keep
   compatibility and upgrade notes in each release.
2. **Strengthen verification evidence.** Expand fuzzing, property tests, Kani
   harnesses, Miri/sanitizer coverage, and deterministic simulations on the
   security-sensitive boundaries; keep the verification matrix in
   [docs/verification.md](docs/verification.md) current and reproducible.
3. **Harden the release and update supply chain.** Maintain reproducible builds,
   SBOM and SLSA provenance, Sigstore checksum signatures, immutable releases,
   recursive OSV scanning with reviewed exceptions, and the offline
   ML-DSA-87 + LMS/XMSS update-manifest signing process.
4. **Make the user experience dependable.** Continue the desktop and web
   control-plane work: onboarding, diagnostics, accessibility, keyboard and
   screen-reader checks, RTL/CJK layout validation, and human review of
   machine-generated translations.
5. **Validate constrained and radio operation.** Keep testing E0/E1 operation
   against simulated links and KISS/RNode hardware, and record real hardware
   measurements and limitations honestly rather than claiming unsupported
   performance or regulatory guarantees.
6. **Broaden the contributor and maintainer base.** Grow documentation,
   translations, tests, issue triage, and a second trusted maintainer with
   release/access continuity so the project is not dependent on one person.
7. **Prepare for independent security review.** Maintain the threat model,
   internal attack-surface audits, and evidence needed for an external review
   when resources allow; do not describe the prototype as externally audited
   until that review has happened.

## Non-goals

- No open-core split, paid tier, mandatory account, central attestation, or
  protocol-level toll; every network role remains self-hostable under
  AGPL-3.0-only as described in [GOVERNANCE.md](GOVERNANCE.md).
- No lawful-intercept backdoor or content-inspection facility.
- No claim of production-hardened status, formal security certification, or a
  service-level guarantee while the project is alpha and unreviewed.
- No cover-traffic, anonymity, or metadata-resistance guarantee beyond the
  limits documented in the whitepaper and [docs/limits.md](docs/limits.md).
- No classical-only cryptography fallback on the wire that undermines the
  Suite v1 / CNSA 2.0 policy.

## How work is tracked

Design decisions are recorded as ADRs; day-to-day work is tracked in GitHub
issues and discussed in GitHub Discussions. See
[CONTRIBUTING.md](CONTRIBUTING.md), [SUPPORT.md](SUPPORT.md), and
[MAINTAINERS.md](MAINTAINERS.md).
