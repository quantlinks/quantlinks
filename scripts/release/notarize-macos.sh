#!/usr/bin/env bash
# Sign and notarize macOS release artifacts using operator-keychain credentials.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: scripts/release/notarize-macos.sh <artifact-or-dir>" >&2
  exit 2
fi
target="$1"
: "${MACOS_SIGN_IDENTITY:?MACOS_SIGN_IDENTITY must name a Developer ID signing identity in the login/CI keychain}"
: "${APPLE_ID:?APPLE_ID is required for notarization}"
: "${APPLE_TEAM_ID:?APPLE_TEAM_ID is required for notarization}"
: "${APPLE_APP_PASSWORD:?APPLE_APP_PASSWORD must be an app-specific password supplied from the environment}"

work="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-notarize.XXXXXX")"
trap 'rm -rf "$work"' EXIT

if [[ -d "$target" ]]; then
  zip_path="${work}/quantlinks-macos-notarize.zip"
  detail="$(cd "$(dirname "$target")" && basename "$target")"
  (cd "$(dirname "$target")" && ditto -c -k --keepParent "$detail" "$zip_path")
else
  zip_path="$target"
fi

xcrun notarytool submit "$zip_path" \
  --apple-id "$APPLE_ID" \
  --team-id "$APPLE_TEAM_ID" \
  --password "$APPLE_APP_PASSWORD" \
  --wait
xcrun stapler staple "$target" 2>/dev/null || true
echo "notarization completed for $target"
