#!/usr/bin/env bash
# Reproducible Linux release build and packaging.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

target="${TARGET:-x86_64-unknown-linux-gnu}"
with_compio="${WITH_COMPIO:-0}"
dist="${DIST_DIR:-dist/linux}"
source_date_epoch="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
export LC_ALL=C TZ=UTC CARGO_INCREMENTAL=0 SOURCE_DATE_EPOCH="$source_date_epoch"

export RUSTFLAGS="${RUSTFLAGS:-} -C debuginfo=0 --remap-path-prefix=${root}=/workspace"

cargo_args=(build --locked --release --target "$target")
if [[ "${USE_CARGO_AUDITABLE:-0}" == "1" ]]; then
  if ! command -v cargo-auditable >/dev/null 2>&1; then
    echo "error: USE_CARGO_AUDITABLE=1 requires cargo-auditable" >&2
    exit 1
  fi
  cargo_args=(auditable build --locked --release --target "$target")
fi

cargo "${cargo_args[@]}" -p node-daemon -p netctl -p net-release
if [[ "$with_compio" == "1" ]]; then
  cargo "${cargo_args[@]}" -p net-transport-io --features compio
fi

rm -rf "$dist"
mkdir -p "$dist/bin" "$dist/share/quantlinks/docs" "$dist/share/quantlinks/systemd" "$dist/share/quantlinks/licenses"
bin_dir="target/${target}/release"
install -m 0755 "$bin_dir/netd" "$dist/bin/netd"
install -m 0755 "$bin_dir/netctl" "$dist/bin/netctl"
install -m 0755 "$bin_dir/net-release" "$dist/bin/net-release"
install -m 0644 packaging/systemd/quantlinks-netd.service "$dist/share/quantlinks/systemd/quantlinks-netd.service"
install -m 0644 LICENSE "$dist/share/quantlinks/licenses/LICENSE"
install -m 0644 LICENSE-DOCS "$dist/share/quantlinks/licenses/LICENSE-DOCS"
cp -R docs/site "$dist/share/quantlinks/docs/site"
cp crates/net-ui/README.md "$dist/share/quantlinks/docs/ui-guide.md"

archive="${dist}/quantlinks-linux-${target}.tar.gz"
python3 scripts/release/reproducible_archive.py tar "$dist" "$archive" >/dev/null
sha384="$(sha384sum "$archive" | awk '{print $1}')"
printf '%s  %s\n' "$sha384" "$(basename "$archive")" > "${archive}.sha384"
echo "built $archive sha384=$sha384"
