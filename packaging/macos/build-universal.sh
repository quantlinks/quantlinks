#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Build reproducible macOS universal binaries, signed .app bundle, and
# notarytool-accepted container (.dmg or .zip).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

dist="${DIST_DIR:-dist/macos}"
source_date_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
export LC_ALL=C TZ=UTC CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH="$source_date_epoch"
export RUSTFLAGS="${RUSTFLAGS:-} -C debuginfo=0 --remap-path-prefix=${root}=/workspace"

rustup target add x86_64-apple-darwin aarch64-apple-darwin >/dev/null

cargo_args=(build --locked --release)
if [[ "${USE_CARGO_AUDITABLE:-0}" == "1" ]]; then
  if ! command -v cargo-auditable >/dev/null 2>&1; then
    echo "error: USE_CARGO_AUDITABLE=1 requires cargo-auditable" >&2
    exit 1
  fi
  cargo_args=(auditable build --locked --release)
fi
for target in x86_64-apple-darwin aarch64-apple-darwin; do
  cargo "${cargo_args[@]}" --target "$target" -p quantlinks-node-daemon -p quantlinks-netctl -p quantlinks-accessctl -p quantlinks-net-release -p quantlinks-net-obs -p quantlinks-net-telemetry-collector -p quantlinks-net-policy -p quantlinks-net-vpn --features quantlinks-node-daemon/hardware
  CARGO_TARGET_DIR="target/media-${target}" cargo build --locked --release \
    --manifest-path crates/quantlinks-media/Cargo.toml --target "$target"
  scripts/release/build-desktop.sh "$target" "target/desktop-${target}" \
    "target/${target}/release/quantlinks-access" >/dev/null
done

# fast-apple-datapath is intentionally not enabled on release builds.
rm -rf "$dist"
app="$dist/Quantlinks.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" \
  "$app/Contents/Library/LaunchDaemons" "$app/Contents/Helpers" \
  "$dist/bin" "$dist/share/quantlinks/launchd" "$dist/share/quantlinks/licenses" \
  "$dist/share/quantlinks/docs"
binaries=(
  netd netctl quantlinks-access net-release quantlinks-transport quantlinks-relay quantlinks-gateway
  quantlinks-bootstrap quantlinks-propagation quantlinks-identity
  quantlinks-update-server quantlinks-telemetry-collector quantlinks-telemetry-ingest
  quantlinks-policy-sign quantlinks-tun-helper quantlinks-media
  quantlinks-desktop
)
for binary in "${binaries[@]}"; do
  left="target/x86_64-apple-darwin/release/${binary}"
  right="target/aarch64-apple-darwin/release/${binary}"
  desktop_left="target/desktop-x86_64-apple-darwin/x86_64-apple-darwin/release/quantlinks-desktop"
  desktop_right="target/desktop-aarch64-apple-darwin/aarch64-apple-darwin/release/quantlinks-desktop"
  if [[ "$binary" == "quantlinks-desktop" ]]; then
    left="$desktop_left"
    right="$desktop_right"
  fi
  if [[ "$binary" == "quantlinks-media" ]]; then
    left="target/media-x86_64-apple-darwin/x86_64-apple-darwin/release/quantlinks-media"
    right="target/media-aarch64-apple-darwin/aarch64-apple-darwin/release/quantlinks-media"
  fi
  if [[ ! -x "$left" || ! -x "$right" ]]; then
    echo "error: missing universal input for $binary ($left / $right)" >&2
    exit 1
  fi
  lipo -create "$left" "$right" -output "$dist/bin/${binary}"
  chmod 0755 "$dist/bin/${binary}"
  lipo_info="$(lipo -info "$dist/bin/${binary}")"
  if [[ "$lipo_info" != *"x86_64"* || "$lipo_info" != *"arm64"* ]]; then
    echo "error: universal binary verification failed for ${binary}: $lipo_info" >&2
    exit 1
  fi
  if [[ "$binary" == "quantlinks-desktop" ]]; then
    cp "$dist/bin/${binary}" "$app/Contents/MacOS/quantlinks-desktop"
  else
    cp "$dist/bin/${binary}" "$app/Contents/MacOS/${binary}"
  fi
done
install -m 0644 packaging/macos/Info.plist "$app/Contents/Info.plist"
install -m 0644 crates/net-ui/src-tauri/icons/icon.png "$app/Contents/Resources/icon.png"
install -m 0644 packaging/launchd/org.quantlinks.netd.plist \
  "$app/Contents/Library/LaunchDaemons/org.quantlinks.netd.plist"
install -m 0644 packaging/launchd/org.quantlinks.tun-helper.plist \
  "$app/Contents/Library/LaunchDaemons/org.quantlinks.tun-helper.plist"
install -m 0644 packaging/macos/quantlinks.entitlements "$app/Contents/Resources/quantlinks.entitlements"
if ! xcrun --find swiftc >/dev/null 2>&1; then
  echo "error: swiftc is required to compile SMAppServiceRegistrar.swift" >&2
  exit 1
fi
xcrun swiftc -O -parse-as-library -target x86_64-apple-macos13.0 \
  packaging/macos/SMAppServiceRegistrar.swift \
  -o "$dist/bin/quantlinks-daemon-registrar-x86_64"
xcrun swiftc -O -parse-as-library -target arm64-apple-macos13.0 \
  packaging/macos/SMAppServiceRegistrar.swift \
  -o "$dist/bin/quantlinks-daemon-registrar-arm64"
lipo -create "$dist/bin/quantlinks-daemon-registrar-x86_64" \
  "$dist/bin/quantlinks-daemon-registrar-arm64" \
  -output "$app/Contents/Helpers/quantlinks-daemon-registrar"
chmod 0755 "$app/Contents/Helpers/quantlinks-daemon-registrar"
install -m 0755 packaging/macos/register-daemon.sh \
  "$app/Contents/Helpers/register-daemon.sh"
install -m 0644 packaging/launchd/org.quantlinks.netd.plist \
  "$dist/share/quantlinks/launchd/org.quantlinks.netd.plist"
install -m 0644 packaging/launchd/org.quantlinks.tun-helper.plist \
  "$dist/share/quantlinks/launchd/org.quantlinks.tun-helper.plist"
install -m 0644 LICENSE "$dist/share/quantlinks/licenses/LICENSE"
install -m 0644 LICENSE-DOCS "$dist/share/quantlinks/licenses/LICENSE-DOCS"
cp -R docs/site "$dist/share/quantlinks/docs/site"
cp crates/net-ui/web/dist/index.html "$dist/share/quantlinks/docs/ui-index.html"

if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
  for nested in "$app/Contents/MacOS/"* "$app/Contents/Helpers/quantlinks-daemon-registrar"; do
    [[ -f "$nested" ]] || continue
    codesign --force --options runtime --timestamp \
      --sign "$MACOS_SIGN_IDENTITY" "$nested"
  done
  codesign --force --options runtime --timestamp \
    --entitlements packaging/macos/quantlinks.entitlements \
    --sign "$MACOS_SIGN_IDENTITY" "$app"
else
  codesign --force --deep --sign - "$app"
fi
codesign --verify --deep --strict "$app"

macos_archive="$dist/quantlinks-macos-universal.zip"
ditto -c -k --keepParent "$app" "$macos_archive"
dmg_path="$dist/quantlinks-macos-universal.dmg"
if command -v hdiutil >/dev/null 2>&1; then
  hdiutil create -volname quantlinks -srcfolder "$app" -ov -format UDZO "$dmg_path" >/dev/null
fi
if [[ -f "$dmg_path" ]]; then
  printf '%s  %s\n' "$(shasum -a 384 "$dmg_path" | awk '{print $1}')" "$(basename "$dmg_path")" > "${dmg_path}.sha384"
fi
printf '%s  %s\n' "$(shasum -a 384 "$macos_archive" | awk '{print $1}')" "$(basename "$macos_archive")" > "${macos_archive}.sha384"
echo "built $app, $macos_archive, and optional $dmg_path"
