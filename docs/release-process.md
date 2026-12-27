# Release process

This document describes how maintainers cut and publish quantlinks releases.
Releases are created from **Actions → Cut release** or, as a fallback, with
`scripts/release/cut-release.py` locally.

## Overview

Cutting a release bumps the synchronized version, regenerates generated
documentation and the frontend bundle, commits `chore(release): vX.Y.Z`, and
pushes an annotated `vX.Y.Z` tag. Pushing the tag triggers the Release workflow:

| Workflow | Purpose |
| --- | --- |
| `.github/workflows/cut-release.yml` | Manual `workflow_dispatch` on `main`: previews/auto-detects the bump, runs release preflight, prepares the version commit/tag, and pushes with the protected `RELEASE_CUT_TOKEN` |
| `.github/workflows/release.yml` | Validates the exact semver tag, creates a **draft** GitHub release with grouped release notes, builds Linux/macOS/Windows artifacts, generates SBOM/SLSA evidence, checksums, and a Sigstore signature over `SHA384SUMS`, attaches everything to the draft, and leaves publication to a maintainer |
| `.github/workflows/publish.yml` | Release published: validates crate packaging with `cargo publish --dry-run --locked -p quantlinks-net-crypto`, then publishes workspace crates to crates.io in dependency order using Trusted Publishing OIDC with a token fallback |
| `.github/workflows/pages.yml` | Redeploys the localized documentation site on `main` updates, including the release version-bump commit |

The Release workflow never publishes a release automatically. A maintainer
reviews the draft, verifies artifacts and evidence, completes offline
ML-DSA-87 + LMS/XMSS manifest signing, and clicks **Publish release**.

## Prerequisites

- Maintainer access to the repository and permission to run the protected
  `release-cut` environment.
- On `main`, up to date with `origin/main`, and a clean working tree.
- GitHub Actions environment **`release-cut`** with secret
  **`RELEASE_CUT_TOKEN`**: a fine-grained token or GitHub App token owned by a
  repository admin with **Contents: write** and **Workflows: write**. The
  default `GITHUB_TOKEN` cannot trigger `release.yml` on the tag push.
- GitHub Actions environment **`release`** for draft release preparation,
  attachment, and optional signing/notarization credentials:
  - macOS signing/notarization (all six or none):
    `MACOS_CERTIFICATE_P12_BASE64` (base64 of your Developer ID Application
    `.p12`), `MACOS_CERTIFICATE_PASSWORD`, `MACOS_SIGN_IDENTITY`, `APPLE_ID`,
    `APPLE_TEAM_ID`, and `APPLE_APP_PASSWORD`.
  - The macOS release job imports the certificate into an **ephemeral keychain**
    for the job only and removes the keychain in an `always()` cleanup step.
    Secret values are never printed or persisted. Partial macOS credential sets
    fail closed before building; when no credentials are configured, tag builds
    continue with ad-hoc signatures as unsigned smoke artifacts.
  - Windows optional signing: follow the platform signing decision before
    enabling; unsigned smoke installers remain the current behavior.
  - The release workflow uses the job-scoped `GITHUB_TOKEN` for draft release
    creation and attachment; no long-lived GitHub token is exposed to build
    jobs.
- Repository rulesets: protect `v*` tags against deletion/update so published
  tags and drafts cannot be retagged. `main` requires pull requests and the
  `ci-required` check and blocks force-pushes/deletion; repository
  administrators retain a documented bypass for declared emergencies. The
  `release-cut` environment allows only `main`; the `release` environment
  allows `main` (manual test builds) and `v*` tags (official releases); the
  `crates.io` environment allows `v*` tags. The `release-cut`, `release`, and
  `crates.io` environments require maintainer approval before exposing their
  secrets.
- Repository settings: enable immutable releases (Settings → Releases →
  immutable releases) so published release assets and tags cannot be changed.
  The draft is still assembled and reviewed normally before publication.
- Local fallback prerequisites: Git, Rust (pinned toolchain), Node.js/pnpm, Python
  3, `cargo-deny`, and `node_modules` in `crates/net-ui/web`.

## Recommended: cut from GitHub Actions

1. Confirm CI is green on the latest `main` commit (including Windows/macOS
   lanes and the docs site).
2. Open **Actions → Cut release → Run workflow**.
3. Choose the bump:
   - `auto` (default): uses Conventional Commits since the last `v*` tag:
     `feat:`/`feat(scope):` → minor, breaking `!:`/`BREAKING CHANGE:` → major,
     otherwise patch; with no previous tag it starts at the current crate
     version.
   - `patch`, `minor`, `major`, or an exact `X.Y.Z`.
4. Optionally run with **dry_run** checked first. Dry run only prints the
   preview in the job summary and does not install toolchains, bump, tag, or
   push.
5. Re-run with dry run unchecked. The workflow:
   - checks out `main` with full history and no persisted credentials;
   - runs the preview and resolves the bump;
   - prepares the release without push credentials:
     - runs release preflight (`check-workflows`, `check-lockfiles`,
       `check-release-process`, docs checks, asset checks, dependency/licence
       gates, and signed-manifest/update-server tests);
     - updates every crate, lockfile, desktop/bundle metadata, frontend package
       version, and the UI `BUILD_VERSION` footer;
     - regenerates `docs/site` and the built frontend bundle;
     - generates grouped release notes;
     - commits `chore(release): vX.Y.Z` with DCO sign-off and creates an
       annotated `vX.Y.Z` tag;
   - exposes `RELEASE_CUT_TOKEN` only to the final `--push-only` step, which
     verifies the clean checkout, exact release commit subject, and tag-to-HEAD
     match before pushing `main` and the tag.
6. Wait for **Release** to finish. It creates a **draft** release and attaches
   all platform artifacts plus evidence; it does not publish.
7. Review the draft on GitHub Releases:
   - confirm the draft tag is exact `vX.Y.Z`;
   - confirm Linux (`.tar.gz`, `.deb`, `.rpm`), macOS (`.zip`, `.dmg`), and
     Windows installer artifacts are present;
   - confirm `SHA384SUMS`, `sbom.cdx.json`, `provenance.json`,
     `cargo-deny.txt`, and all `*.unsigned-manifest.json` templates are
     attached;
   - complete the offline ML-DSA-87 + LMS/XMSS manifest signing ceremony from
     `docs/update-signing.md` and attach signed manifests before updater
     rollout;
   - edit release notes if needed and click **Publish release**.

## Local fallback

When Actions is unavailable, run the same tooling locally from a clean `main`
checkout:

```sh
python3 scripts/release/cut-release.py --preflight-only
python3 scripts/release/cut-release.py --bump auto --dry-run
python3 scripts/release/cut-release.py --bump patch --prepare-only --yes
python3 scripts/release/cut-release.py --push-only
```

- `--preflight-only` runs the release checks without modifying files; it is
  safe on any branch.
- `--dry-run` previews the computed version and commit count; it accepts
  `auto`, `patch`, `minor`, `major`, or exact `X.Y.Z`.
- `--prepare-only` runs preflight, bumps versions, regenerates generated files,
  commits, and tags without pushing. It requires a clean `main` checkout and
  `crates/net-ui/web/node_modules`.
- `--push-only` refuses unless the checkout is clean, on `main`, HEAD is exactly
  `chore(release): vX.Y.Z`, and annotated tag `vX.Y.Z` points at HEAD.
- Interactive use prompts before preparing and before pushing; `--yes` or
  `QUANTLINKS_RELEASE_YES=1` runs non-interactively.
- `python3 scripts/release/cut-release.py --print-version` prints the
  synchronized current version.

If preflight fails, fix the issue on `main` and cut again. Do not tag manually
unless the version bump and generated outputs are already committed cleanly.

## Release notes

`scripts/release/generate-release-notes.py` groups commits between the previous
`v*` tag and the new tag using Conventional Commit prefixes:

- **Breaking Changes:** `!:` or `BREAKING CHANGE:`
- **Features:** `feat:`
- **Fixes:** `fix:`
- **Other Changes:** everything else, including non-conventional subjects
- **Full Changelog:** compare link between the previous and new tags

It also appends release verification guidance for checksums, SBOM, provenance,
unsigned update manifests, and offline HSM signing. The Release workflow uses
this output as the draft release body.

## Draft release verification

Before publishing, confirm:

- [ ] The draft tag is exact `vX.Y.Z` (not `untagged-*`) and matches the crate
      version, and immutable releases are enabled for the repository.
- [ ] The `authorize-release`, `guard`, `build-*`, `supply-chain`,
      `prepare-release`, and `attach-release-assets` jobs are green.
- [ ] Linux, macOS, and Windows artifacts are attached and smoke checks passed
      in the workflow.
- [ ] `SHA384SUMS`, `SHA384SUMS.sigstore.json`, `sbom.cdx.json`,
      `provenance.json`, `cargo-deny.txt`, and at least one
      `*.unsigned-manifest.json` are attached; the Release workflow runs
      `scripts/release/verify-release-evidence.py` and fails closed on checksum,
      provenance, SBOM, channel/release-id, or manifest mismatches.
- [ ] `SHA384SUMS` verifies with the attached Sigstore bundle and the expected
      release-workflow identity (see the verification command below).
- [ ] If macOS signing credentials are configured, the signed/notarized
      container is attached and the keychain cleanup step succeeded.
- [ ] Offline-signed production manifests replace/attach beside the unsigned
      templates before updater rollout; private signing keys never enter CI.
- [ ] The release is still a draft until the review is complete.

The `attach-release-assets` job fails closed if the release is not a draft,
the tag is wrong, expected evidence is missing, or unsigned manifest templates
were not attached.

## Signing and platform notes

- **macOS:** official tags with all six Apple/signing secrets in the protected
  `release` environment import the Developer ID `.p12` into an ephemeral
  keychain (`scripts/release/macos-signing.py`), sign the universal app, submit
  the `.dmg` (or `.zip`) to `notarytool`, and staple the result. Partial secrets
  fail closed; no secrets configured keeps ad-hoc signed smoke builds.
  `scripts/release/notarize-macos.sh` performs the notarization itself and the
  keychain is removed after the job.
- **Windows:** NSIS installers are packaged and smoke-installed in CI. Windows
  signing is an explicit owner-managed task until a signing provider
  and certificate are configured; do not claim Authenticode signatures for
  unsigned builds.
- **Offline update manifests:** production manifests are signed offline with
  ML-DSA-87 plus stateful LMS/XMSS as described in `docs/update-signing.md`.
  CI generates unsigned templates only.
- **Sigstore release signature:** `attach-release-assets` signs `SHA384SUMS`
  with keyless Sigstore/cosign using the job's GitHub Actions OIDC identity and
  attaches `SHA384SUMS.sigstore.json`. Verify the checksum file before trusting
  any artifact:

  ```sh
  cosign verify-blob --bundle SHA384SUMS.sigstore.json \
    --certificate-identity "https://github.com/quantlinks/quantlinks/.github/workflows/release.yml@refs/tags/vX.Y.Z" \
    --certificate-oidc-issuer "https://token.actions.githubusercontent.com" \
    SHA384SUMS
  sha384sum --check SHA384SUMS   # Linux; use shasum -a 384 --check on macOS
  ```

  This signature covers the SHA-384 digests of every release asset. Enable
  immutable releases in the repository settings so a published release cannot
  be rewritten after verification.
- **Release evidence verification:** `scripts/release/verify-release-evidence.py`
  verifies `SHA384SUMS`, SLSA provenance subjects/digests, CycloneDX 1.5 SBOM
  structure, release-id/channel metadata, and unsigned manifest templates
  against every archive. It runs in the supply-chain and draft-attach jobs and
  can be run locally with `--evidence-dir`, `--release-id`, and `--channel`.
- **Reproducibility:** `scripts/release/verify-reproducible.sh` is the release
  reproducibility gate; the scheduled verification workflow runs it with the
  frontend bundle built before packaging.

## Monitoring

- **Cut release:** `.github/workflows/cut-release.yml`; dry runs need no
  secrets and produce a preview summary.
- **Release:** `.github/workflows/release.yml`; tag pushes build and attach to
  the draft release. Manual `workflow_dispatch` builds artifacts/evidence
  without creating or publishing a release.
- **Docs:** `.github/workflows/pages.yml` publishes the validated `docs/site`
  built from the same release commit.
- **Scheduled verification:** `.github/workflows/continuous-verification.yml`
  runs long fuzz, reproducibility, and supply-chain review lanes.
