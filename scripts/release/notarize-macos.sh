#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Sign and notarize macOS release containers using operator-keychain credentials.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: scripts/release/notarize-macos.sh <artifact.app|.dmg|.pkg|.zip>" >&2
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
  base="$(basename "$target")"
  zip_path="${work}/${base}.zip"
  ditto -c -k --keepParent "$target" "$zip_path"
else
  case "$target" in
    *.zip|*.dmg|*.pkg)
      zip_path="$target"
      ;;
    *.tar.gz|*.tgz)
      echo "error: notarytool does not accept raw .tar.gz; submit a .zip, .dmg, .pkg, or signed .app" >&2
      exit 2
      ;;
    *)
      echo "error: unsupported notarization container $target (use .app, .zip, .dmg, or .pkg)" >&2
      exit 2
      ;;
  esac
fi

if [[ -n "${MACOS_SIGN_IDENTITY:-}" && -d "$target" ]]; then
  codesign --force --options runtime --timestamp --sign "$MACOS_SIGN_IDENTITY" "$target"
fi
xcrun notarytool submit "$zip_path" \
  --apple-id "$APPLE_ID" \
  --team-id "$APPLE_TEAM_ID" \
  --password "$APPLE_APP_PASSWORD" \
  --wait
case "$target" in
  *.zip)
    # Staple the extracted app when a zip is submitted, then re-create the zip.
    unzip -q "$target" -d "$work/unpacked"
    app="$(find "$work/unpacked" -maxdepth 2 -name '*.app' -type d | head -1)"
    if [[ -n "$app" ]]; then
      xcrun stapler staple "$app"
      xcrun stapler validate "$app"
      rm -f "$target"
      (cd "$(dirname "$app")" && zip -qry "$target" "$(basename "$app")")
    fi
    ;;
  *)
    xcrun stapler staple "$target"
    xcrun stapler validate "$target"
    ;;
esac
echo "notarization completed for $target"
