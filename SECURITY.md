# Security policy

## Reporting a vulnerability

Report vulnerabilities through GitHub's private vulnerability reporting:
<https://github.com/quantlinks/quantlinks/security/advisories/new>

If GitHub's private vulnerability reporting form is unavailable, open a
minimal public issue asking a maintainer to establish a private channel without
disclosing vulnerability details. Do not open public issues, discussions, or
pull requests containing vulnerability details until a fix has been released.
Do not include private keys, tokens, or plaintext user data in reports.

## Disclosure policy

- We aim to acknowledge reports within **3 business days**.
- We will confirm or reject the report within **10 business days** and keep
  reporters updated as work progresses.
- We coordinate disclosure with the reporter and target a public advisory
  within **90 days** of confirmation, sooner once a fix is available.
- We prioritise fixes by severity. Critical vulnerabilities and vulnerabilities
  with publicly known exploits are fixed as rapidly as possible; publicly
  known medium-or-higher severity vulnerabilities with an available fix are
  not intentionally left unpatched beyond 60 days.
- With the reporter's permission, we credit reporters in advisories and
  release notes. Reporters who request anonymity are not named.
- Security fixes are identified in release notes, including any assigned CVE
  or advisory identifier when available.
- There is no private "security partner" tier and no group that receives fixes
  before everyone else. Advisories are public and all users receive fixes at
  the same time.
- We do not operate a bug bounty program at this time.

## Scope and design boundaries

The architecture's threat model is documented in the whitepaper. Reported
issues in scope include, for example:

- Cryptographic suite, identity, capability, or key-lifecycle flaws
- Remote denial of service, memory-safety, or sandbox escape in Rust or
  Wasmtime components
- Downgrade, replay, cross-path capability persistence, or envelope-cutoff
  bypasses
- Authentication or authorization bypass in the local management API
- Secret leakage through logs, configuration, qlog, updates, or support bundles

The following are documented limitations, not vulnerabilities by themselves:
software-held keys are extractable while unlocked; E0 broadcast metadata is
observable; jamming has no protocol fix; Sybil/eclipse attacks reduce to
documented residual risks; lawful intercept is out of scope.

## Supported versions

The project is in architecture and early implementation stage. Security fixes
are provided for the latest released version and the `main` branch.

## Related security documentation

- [Threat model and assurance case](docs/threat-model.md) — residual risks,
  security requirements, trust boundaries, and non-claims
- [Limits and restrictions](docs/limits.md) — hard limits, cutoffs, and non-goals
- [Observability and diagnostics](docs/observability-guide.md) — redaction,
  support bundles, and emergency stop
- [Verification](docs/verification.md) — continuous verification gates
- [Release engineering](docs/release-engineering.md) — dependency and
  vulnerability policy, reproducible builds, SBOM, provenance, and release
  signing
- [Maintainers](https://github.com/quantlinks/quantlinks/blob/main/MAINTAINERS.md) — roles, access continuity, and 2FA rules
