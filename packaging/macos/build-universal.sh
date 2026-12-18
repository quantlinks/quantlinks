#!/usr/bin/env bash
# Build reproducible macOS universal binaries (x86_64 + aarch64).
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
  cargo "${cargo_args[@]}" --target "$target" -p node-daemon -p netctl -p net-release
done

# fast-apple-datapath is intentionally not enabled: release builds use the
# stable sendmsg/recvmsg path and rustls + aws-lc-rs on both architectures.
rm -rf "$dist"
mkdir -p "$dist/bin" "$dist/share/quantlinks/launchd" "$dist/share/quantlinks/licenses"
for binary in netd netctl net-release; do
  lipo -create \
    "target/x86_64-apple-darwin/release/${binary}" \
    "target/aarch64-apple-darwin/release/${binary}" \
    -output "$dist/bin/${binary}"
  chmod 0755 "$dist/bin/${binary}"
  lipo_info="$(lipo -info "$dist/bin/${binary}")"
  if [[ "$lipo_info" != *"x86_64"* || "$lipo_info" != *"arm64"* ]]; then
    echo "error: universal binary verification failed for ${binary}: $lipo_info" >&2
    exit 1
  fi
  if [[ -n "${MACOS_SIGN_IDENTITY:-}" ]]; then
    codesign --force --options runtime --timestamp \
      --sign "$MACOS_SIGN_IDENTITY" "$dist/bin/${binary}"
  fi
done
install -m 0644 packaging/launchd/org.quantlinks.netd.plist \
  "$dist/share/quantlinks/launchd/org.quantlinks.netd.plist"
install -m 0644 LICENSE "$dist/share/quantlinks/licenses/LICENSE"
install -m 0644 LICENSE-DOCS "$dist/share/quantlinks/licenses/LICENSE-DOCS"
cp -R docs/site "$dist/share/quantlinks/docs/site"

archive="${dist}/quantlinks-macos-universal.tar.gz"
python3 scripts/release/reproducible_archive.py tar "$dist" "$archive" >/dev/null
sha384="$(shasum -a 384 "$archive" | awk '{print $1}')"
printf '%s  %s\n' "$sha384" "$(basename "$archive")" > "${archive}.sha384"
echo "built $archive sha384=$sha384"
