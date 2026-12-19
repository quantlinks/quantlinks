# 0024 — macOS signing credential automation and release-evidence verification

- Status: accepted
- Date: 2026-12-20

## Context

The release process supported optional macOS signing/notarization through
environment variables, but did not import an operator `.p12` certificate into
the runner keychain, so signed distribution could not work from Actions alone.
Partial credential configuration could also silently produce unsigned artifacts.
Release evidence checks in the workflow were ad-hoc shell checks and did not
verify manifest digests, SBOM/provenance metadata, and checksum coverage
consistently before attaching assets to a draft release.

## Decision

- Add `scripts/release/macos-signing.py` with `validate`, `setup`, and `cleanup`
  commands. `setup --optional` requires all six macOS secrets together or none,
  rejects partial/invalid base64 configuration before building, imports the
  Developer ID `.p12` into an ephemeral keychain under the runner temp directory,
  verifies the configured signing identity exists, and emits `MACOS_SIGNING_ENABLED`
  / `MACOS_KEYCHAIN_PATH` through `GITHUB_ENV`. `cleanup` deletes the keychain
  and runs under `if: always()`.
- Update the macOS release job to use the protected `release` environment,
  import credentials only for tag releases, sign/notarize when enabled, and
  remove the keychain afterward. Manual `workflow_dispatch` builds remain
  unsigned smoke builds.
- Add `scripts/release/verify-release-evidence.py` to verify required evidence
  files, SHA-384 checksum coverage, SHA-384/SHA-256 provenance subjects,
  CycloneDX 1.5 SBOM structure, release-id/channel metadata, unsigned manifest
  schema/digests, and archive-to-manifest coverage. Run it in both supply-chain
  and draft-attachment jobs.
- Add `scripts/verify/check-release-signing.py` and Rust test
  a Rust release-signing integration test to validate credential fail-closed behavior,
  evidence-verifier positive/negative fixtures, workflow wiring, and docs.

## Consequences

Official macOS tags can be signed and notarized from Actions with secrets scoped
to the protected `release` environment, and partial configuration cannot ship
an unsigned artifact accidentally. Draft releases fail closed if checksums,
provenance, SBOM metadata, or update manifest templates drift. Offline HSM
manifest signing remains unchanged and outside CI.
