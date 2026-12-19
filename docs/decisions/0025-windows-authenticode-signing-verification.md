# 0025 — Windows Authenticode signing and installer verification

- Status: accepted
- Date: 2026-12-20

## Context

The release workflow required all-or-none macOS signing credentials but left
Windows NSIS artifacts unsigned with no guarded path to enable Authenticode
signing from protected Actions secrets. The build script also did not verify
signer subject or timestamp end-to-end.

## Decision

- Add `scripts/release/windows-signing.py` (`validate`, `setup`, `cleanup`)
  requiring `WINDOWS_CERTIFICATE_PFX_BASE64`, `WINDOWS_CERTIFICATE_PASSWORD`,
  and `WINDOWS_SIGNING_SUBJECT` together or none. Setup stages the PFX under a
  runner-temp path, exports
  `WINDOWS_SIGNING_ENABLED` / `WINDOWS_SIGNING_PFX_PATH`, never logs secrets,
  and cleanup removes the file.
- Update `packaging/windows/build-release.ps1` to discover `signtool.exe`
  (overridable via `SIGNTOOL_PATH`), sign staged first-party executables and the
  NSIS installer with SHA-256 + RFC 3161 timestamps, verify
  `Get-AuthenticodeSignature` status, subject substring, and timestamp, and
  include the signed installer inside the reproducible zip.
- Update the Windows release job to use the protected `release` environment,
  stage credentials only for tag releases, pass signing env vars when enabled,
  verify installed executable signatures in the smoke install/upgrade/uninstall
  step, and always clean up the PFX.
- Extend signing self-tests, workflow/docs checks, release guard tests, ADR/docs,
  and local workflow documentation. No secrets configured keeps the existing
  unsigned smoke path; partial secrets fail before building.

## Consequences

Official Windows tags can be Authenticode-signed and verified from Actions with
secrets scoped to the protected `release` environment. Unsigned builds remain
explicitly unsigned and cannot silently be described as signed. Third-party
`wintun.dll` remains signed by its upstream publisher and is not re-signed.
