# Maintainers and access continuity

This document defines the project's maintainer roles, who currently holds
repository and release access, and how that access is kept recoverable. It
complements [GOVERNANCE.md](GOVERNANCE.md) and [SECURITY.md](SECURITY.md).

## Roles and responsibilities

| Role | Responsibilities |
| --- | --- |
| Project maintainer | Triages issues and discussions, reviews and merges changes, enforces the code of conduct and DCO/licence policy, maintains documentation, and is a security responder for private vulnerability reports. |
| Release authority | Cuts releases through the protected `release-cut` and `release` environments, reviews draft release evidence, coordinates the offline ML-DSA-87 + LMS/XMSS manifest signing ceremony, and publishes releases. |
| Security responder | Watches GitHub private vulnerability reporting and security advisories, acknowledges and triages reports within the [security policy](SECURITY.md) timelines, coordinates fixes and advisories, and credits reporters. |

Current maintainer and release access:

- **Maintainer / release authority / security responder:** `@rinchen`
  (repository owner and current release approver). This is the person with
  administrative access to the `quantlinks` GitHub organization and the
  protected release environments.
- **Contributors:** listed by Git history and the GitHub contributors graph.
  Maintainer status is granted by repository administrators and recorded here
  when it changes.

## Access and secret rules

- Every maintainer must enable two-factor authentication on GitHub. Hardware
  security keys or TOTP authenticator apps are expected; SMS-only 2FA is not
  accepted for release or security access.
- GitHub organization owners enforce the organization-wide 2FA requirement
  when managing members. Repository administrators map collaborators to the
  lowest role that allows their work.
- `RELEASE_CUT_TOKEN`, crates.io Trusted Publishing/tokens, and optional
  macOS/Windows signing credentials are stored only in protected GitHub
  Actions environments or the operator's credential store; they are never
  committed to the repository or exposed to ordinary CI jobs.
- Offline ML-DSA-87 and LMS/XMSS update-signing private keys stay with the
  offline/HSM signer and never enter GitHub Actions, the repository, or `netd`.
  The one-time index is persisted before a stateful signature is released as
  described in [docs/update-signing.md](docs/update-signing.md).
- Reporters must not include private keys, tokens, or plaintext user data in
  issues, discussions, or vulnerability reports.
- Rotate `RELEASE_CUT_TOKEN`, crates.io credentials, and signing credentials
  immediately on suspected exposure, when a holder loses access, and at least
  every 12 months. Rotation updates the relevant protected environment secret
  and is recorded with the maintainer handoff notes; release metadata is not
  used to store secrets.
- Granting maintainer, organization-owner, release-environment, or repository
  admin access requires review by an existing maintainer, confirmation that
  the recipient has 2FA enabled, and a written rationale recorded here. Map
  collaborators to the lowest role that allows their work before escalating.

## Access continuity and recovery

The project is volunteer-run and currently has a single primary maintainer.
That is a known **bus-factor and continuity risk**, not a hidden assumption:
it is recorded here and in [ROADMAP.md](ROADMAP.md) so it can be reduced
deliberately.

Continuity measures maintained now:

- Releases are created from version-controlled automation, so any maintainer
  with repository access can run the same cut, guard, and draft-release
  workflows.
- The offline update-manifest signing ceremony, trust-root keys, and
  one-time index procedure are documented in
  [docs/update-signing.md](docs/update-signing.md) and
  [docs/release-engineering.md](docs/release-engineering.md), so another
  authorised operator can perform them.
- Repository rulesets protect `main` (pull requests, `ci-required`, no
  force-pushes or deletion) and release tags, and environment-scoped secrets
  require explicit environment approval rather than being available to every
  workflow.
- The project will add a second trusted maintainer with organization-owner
  access, 2FA, and release review/environment access; until that access is in
  place, the `access_continuity` and `bus_factor` criteria at
  <https://www.bestpractices.dev/en/criteria> remain open.

Recovery actions for a maintainer handoff:

1. Add the incoming maintainer to the `quantlinks` organization with 2FA
   verified, grant repository access, and add them to the protected release
   environment approvers.
2. Transfer or rotate `RELEASE_CUT_TOKEN` and crates.io credentials, and record
   the new approver in this file and in the GitHub environment settings.
3. Confirm the incoming maintainer can run the release dry-run/preflight and
   can verify a signed release using
   [docs/release-process.md](docs/release-process.md); keep offline signing
   key backups and recovery instructions with the authorised signing
   custodians, outside the repository.
4. Update this file, the GitHub organization member list, and any relevant
   access notes in the same change set so the documented access matches
   reality.
