#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Reproducible Linux release build and packaging (.tar.gz, .deb, .rpm).
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

target="${TARGET:-x86_64-unknown-linux-gnu}"
with_compio="${WITH_COMPIO:-0}"
require_native="${REQUIRE_NATIVE_PACKAGES:-0}"
dist="${DIST_DIR:-dist/linux}"
version="${RELEASE_VERSION:-$(python3 -c 'import re,pathlib; text=pathlib.Path("crates/node-daemon/Cargo.toml").read_text(); m=re.search(r"^version\s*=\s*\"([^\"]+)\"", text, re.M); print(m.group(1) if m else "0.1.0")')}"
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

cargo "${cargo_args[@]}" -p quantlinks-node-daemon -p quantlinks-netctl -p quantlinks-accessctl -p quantlinks-net-release -p quantlinks-net-obs -p quantlinks-net-telemetry-collector -p quantlinks-net-policy -p quantlinks-net-vpn --features quantlinks-node-daemon/hardware
media_args=(build --locked --release --target "$target")
if [[ "${USE_CARGO_AUDITABLE:-0}" == "1" ]]; then
  media_args=(auditable build --locked --release --target "$target")
fi
CARGO_TARGET_DIR="$root/target/media-${target}" cargo "${media_args[@]}" --manifest-path crates/quantlinks-media/Cargo.toml
if [[ "$with_compio" == "1" ]]; then
  cargo "${cargo_args[@]}" -p quantlinks-net-transport-io --features compio
fi
desktop_bin="$(SKIP_DESKTOP="${SKIP_DESKTOP:-0}" bash -c 'if [[ "$SKIP_DESKTOP" == "1" ]]; then exit 0; fi; scripts/release/build-desktop.sh "$1" "$2" "$3"' _ "$target" "$root/target/desktop" "target/${target}/release/quantlinks-access")"

rm -rf "$dist"
mkdir -p "$dist/bin" "$dist/share/applications" "$dist/share/mime/packages" \
  "$dist/share/icons/hicolor/256x256/apps" "$dist/share/quantlinks/systemd" \
  "$dist/share/quantlinks/licenses" "$dist/share/quantlinks/docs"
bin_dir="target/${target}/release"
for binary in netd netctl quantlinks-access net-release quantlinks-transport quantlinks-relay quantlinks-gateway \
  quantlinks-bootstrap quantlinks-propagation quantlinks-identity quantlinks-update-server \
  quantlinks-telemetry-collector quantlinks-telemetry-ingest quantlinks-policy-sign quantlinks-tun-helper; do
  if [[ ! -x "$bin_dir/$binary" ]]; then
    echo "error: missing built binary $bin_dir/$binary" >&2
    exit 1
  fi
  install -m 0755 "$bin_dir/$binary" "$dist/bin/$binary"
done
media_bin="$root/target/media-${target}/${target}/release/quantlinks-media"
if [[ ! -x "$media_bin" ]]; then
  echo "error: missing built media binary $media_bin" >&2
  exit 1
fi
install -m 0755 "$media_bin" "$dist/bin/quantlinks-media"
if [[ -n "$desktop_bin" && -x "$desktop_bin" ]]; then
  install -m 0755 "$desktop_bin" "$dist/bin/quantlinks-desktop"
elif [[ "${SKIP_DESKTOP:-0}" != "1" ]]; then
  echo "error: desktop build did not produce quantlinks-desktop" >&2
  exit 1
fi
install -m 0644 packaging/linux/quantlinks.desktop "$dist/share/applications/quantlinks.desktop"
install -m 0644 packaging/linux/quantlinks-p2p.xml "$dist/share/mime/packages/quantlinks-p2p.xml"
install -m 0644 crates/net-ui/src-tauri/icons/icon.png \
  "$dist/share/icons/hicolor/256x256/apps/quantlinks.png"
for unit in packaging/systemd/*.service; do
  install -m 0644 "$unit" "$dist/share/quantlinks/systemd/$(basename "$unit")"
done
install -m 0755 packaging/identity/quantlinks-identity.sh \
  "$dist/share/quantlinks/quantlinks-identity.sh"
install -m 0644 LICENSE "$dist/share/quantlinks/licenses/LICENSE"
install -m 0644 LICENSE-DOCS "$dist/share/quantlinks/licenses/LICENSE-DOCS"
cp -R docs/site "$dist/share/quantlinks/docs/site"
cp crates/net-ui/README.md "$dist/share/quantlinks/docs/ui-guide.md"

archive="${dist}/quantlinks-linux-${target}.tar.gz"
python3 scripts/release/reproducible_archive.py tar "$dist" "$archive" >/dev/null

# Native package trees are staged outside dist so archives stay deterministic.
pkg_work="$(mktemp -d "${TMPDIR:-/tmp}/quantlinks-pkg.XXXXXX")"
trap 'rm -rf "$pkg_work"' EXIT
pkgroot="$pkg_work/root"
mkdir -p "$pkgroot/DEBIAN" "$pkgroot/usr/bin" "$pkgroot/usr/share" \
  "$pkgroot/lib/systemd/system"
cp -R "$dist/bin/." "$pkgroot/usr/bin/"
cp -R "$dist/share/." "$pkgroot/usr/share/"
install -m 0644 packaging/systemd/quantlinks-netd.service "$pkgroot/lib/systemd/system/quantlinks-netd.service"
for unit in packaging/systemd/quantlinks-*.service; do
  if [[ "$(basename "$unit")" != "quantlinks-netd.service" ]]; then
    install -m 0644 "$unit" "$pkgroot/lib/systemd/system/$(basename "$unit")"
  fi
done
install -d "$pkgroot/etc/systemd/system/multi-user.target.wants" "$pkgroot/etc/quantlinks"
: > "$pkgroot/etc/quantlinks/tun-helper.users"
chmod 0644 "$pkgroot/etc/quantlinks/tun-helper.users"
ln -sf /lib/systemd/system/quantlinks-netd.service \
  "$pkgroot/etc/systemd/system/multi-user.target.wants/quantlinks-netd.service"
ln -sf /lib/systemd/system/quantlinks-tun-helper.service \
  "$pkgroot/etc/systemd/system/multi-user.target.wants/quantlinks-tun-helper.service"
arch="$(case "$target" in aarch64-*) echo arm64;; *) echo amd64;; esac)"
cat > "$pkgroot/DEBIAN/control" <<CONTROL
Package: quantlinks
Version: ${version}
Section: net
Priority: optional
Architecture: ${arch}
Maintainer: quantlinks maintainers <maintainers@quantlinks.invalid>
License: AGPL-3.0-only
Depends: libgtk-3-0 | libgtk-3-0t64, libwebkit2gtk-4.1-0, libasound2 | libasound2t64
Description: post-quantum peer-to-peer network node, role tools, and desktop control plane
CONTROL
cat > "$pkgroot/DEBIAN/postinst" <<'POSTINST'
#!/bin/sh
set -e
if ! getent group quantlinks >/dev/null 2>&1; then
  addgroup --system quantlinks
fi
if ! getent passwd quantlinks >/dev/null 2>&1; then
  adduser --system --ingroup quantlinks --home /var/lib/quantlinks \
    --no-create-home --shell /usr/sbin/nologin --disabled-password \
    --gecos "" quantlinks
fi
# Resolver ownership is scoped to the active file and its backup; the unit
# never gets write access to the rest of /etc.
if [ -e /etc/resolv.conf ] && [ ! -L /etc/resolv.conf ]; then
  touch /etc/resolv.conf.quantlinks-backup
  chown quantlinks:quantlinks /etc/resolv.conf /etc/resolv.conf.quantlinks-backup || true
fi
mkdir -p /etc/quantlinks
touch /etc/quantlinks/tun-helper.users
for desktop_user in "${SUDO_USER:-}" "${DOAS_USER:-}"; do
  if [ -n "$desktop_user" ] && [ "$desktop_user" != "root" ]; then
    desktop_uid="$(id -u "$desktop_user" 2>/dev/null || true)"
    if [ -n "$desktop_uid" ] && ! grep -qx "$desktop_uid" /etc/quantlinks/tun-helper.users; then
      echo "$desktop_uid" >> /etc/quantlinks/tun-helper.users
    fi
  fi
done
systemctl daemon-reload >/dev/null 2>&1 || true
systemctl enable --now quantlinks-tun-helper.service >/dev/null 2>&1 || true
if [ -f /run/quantlinks-netd-was-active ]; then
  rm -f /run/quantlinks-netd-was-active
  systemctl start quantlinks-netd.service >/dev/null 2>&1 || true
fi
exit 0
POSTINST
cat > "$pkgroot/DEBIAN/prerm" <<'PRERM'
#!/bin/sh
set -e
if [ "$1" = "upgrade" ] && systemctl is-active --quiet quantlinks-netd.service 2>/dev/null; then
  touch /run/quantlinks-netd-was-active
fi
systemctl stop quantlinks-netd.service >/dev/null 2>&1 || true
exit 0
PRERM
cat > "$pkgroot/DEBIAN/postrm" <<'POSTRM'
#!/bin/sh
set -e
systemctl daemon-reload >/dev/null 2>&1 || true
exit 0
POSTRM
chmod 0755 "$pkgroot/DEBIAN/postinst" "$pkgroot/DEBIAN/prerm" "$pkgroot/DEBIAN/postrm"
deb_pkg="$dist/quantlinks_${version}_${arch}.deb"
if command -v dpkg-deb >/dev/null 2>&1; then
  dpkg-deb --root-owner-group --build "$pkgroot" "$deb_pkg" >/dev/null
elif [[ "$require_native" == "1" ]]; then
  echo "error: dpkg-deb is required when REQUIRE_NATIVE_PACKAGES=1" >&2
  exit 1
fi

rpm_top="$pkg_work/rpmbuild"
mkdir -p "$rpm_top/BUILD" "$rpm_top/RPMS" "$rpm_top/SOURCES" "$rpm_top/SPECS" "$rpm_top/SRPMS"
spec="$rpm_top/SPECS/quantlinks.spec"
cat > "$spec" <<SPEC
Name: quantlinks
Version: ${version}
Release: 1
Summary: Post-quantum peer-to-peer network node, role tools, and desktop control plane
License: AGPL-3.0-only
BuildArch: $(case "$target" in aarch64-*) echo aarch64;; *) echo x86_64;; esac)
Requires: gtk3
Requires: webkit2gtk4.1
Requires: alsa-lib
AutoReqProv: no

%description
quantlinks self-hostable node roles, gateway, update server, telemetry collector, and desktop control plane.

%pre
getent group quantlinks >/dev/null 2>&1 || groupadd -r quantlinks
getent passwd quantlinks >/dev/null 2>&1 || useradd -r -g quantlinks -d /var/lib/quantlinks -s /sbin/nologin -M quantlinks

%install
mkdir -p %{buildroot}/usr/bin %{buildroot}/usr/share %{buildroot}/lib/systemd/system \
  %{buildroot}/etc/systemd/system/multi-user.target.wants
cp -a ${pkgroot}/usr/bin/. %{buildroot}/usr/bin/
cp -a ${pkgroot}/usr/share/. %{buildroot}/usr/share/
cp -a ${pkgroot}/lib/systemd/system/. %{buildroot}/lib/systemd/system/
ln -sf /lib/systemd/system/quantlinks-netd.service \
  %{buildroot}/etc/systemd/system/multi-user.target.wants/quantlinks-netd.service
ln -sf /lib/systemd/system/quantlinks-tun-helper.service \
  %{buildroot}/etc/systemd/system/multi-user.target.wants/quantlinks-tun-helper.service
mkdir -p %{buildroot}/etc/quantlinks
: > %{buildroot}/etc/quantlinks/tun-helper.users

%post
mkdir -p /etc/quantlinks
touch /etc/quantlinks/tun-helper.users
for desktop_user in "\${SUDO_USER:-}" "\${DOAS_USER:-}"; do
  if [ -n "\$desktop_user" ] && [ "\$desktop_user" != "root" ]; then
    desktop_uid="\$(id -u "\$desktop_user" 2>/dev/null || true)"
    if [ -n "\$desktop_uid" ] && ! grep -qx "\$desktop_uid" /etc/quantlinks/tun-helper.users; then
      echo "\$desktop_uid" >> /etc/quantlinks/tun-helper.users
    fi
  fi
done
if [ -e /etc/resolv.conf ] && [ ! -L /etc/resolv.conf ]; then
  touch /etc/resolv.conf.quantlinks-backup
  chown quantlinks:quantlinks /etc/resolv.conf /etc/resolv.conf.quantlinks-backup || true
fi
systemctl daemon-reload >/dev/null 2>&1 || :
systemctl enable --now quantlinks-tun-helper.service >/dev/null 2>&1 || :

%preun
if [ "$1" = "0" ]; then
  systemctl stop quantlinks-netd.service >/dev/null 2>&1 || :
fi

%postun
systemctl daemon-reload >/dev/null 2>&1 || :
systemctl try-restart quantlinks-netd.service >/dev/null 2>&1 || :

%files
/usr/bin/*
/usr/share/*
/lib/systemd/system/*
/etc/systemd/system/multi-user.target.wants/quantlinks-netd.service
/etc/systemd/system/multi-user.target.wants/quantlinks-tun-helper.service
/etc/quantlinks/tun-helper.users

%changelog
* Fri Dec 18 2026 quantlinks maintainers <maintainers@quantlinks.invalid> - ${version}-1
- Create the quantlinks system user and enable the netd systemd unit
SPEC
rpm_pkg="$dist/quantlinks-${version}-1.$(case "$target" in aarch64-*) echo aarch64;; *) echo x86_64;; esac).rpm"
if command -v rpmbuild >/dev/null 2>&1; then
  rpmbuild --define "_topdir $rpm_top" --define "buildroot $pkg_work/rpmroot" \
    --buildroot "$pkg_work/rpmroot" -bb "$spec" >/dev/null
  built_rpm="$(find "$rpm_top/RPMS" -type f -name '*.rpm' | head -1)"
  if [[ -n "$built_rpm" ]]; then
    cp "$built_rpm" "$rpm_pkg"
  fi
elif [[ "$require_native" == "1" ]]; then
  echo "error: rpmbuild is required when REQUIRE_NATIVE_PACKAGES=1" >&2
  exit 1
fi

(
  cd "$dist"
  sha384sum quantlinks-linux-*.tar.gz > SHA384SUMS
  if [[ -f "$(basename "$deb_pkg")" ]]; then
    sha384sum "$(basename "$deb_pkg")" >> SHA384SUMS
  fi
  if [[ -f "$(basename "$rpm_pkg")" ]]; then
    sha384sum "$(basename "$rpm_pkg")" >> SHA384SUMS
  fi
)
sha384="$(sha384sum "$archive" | awk '{print $1}')"
printf '%s  %s\n' "$sha384" "$(basename "$archive")" > "${archive}.sha384"
echo "built $archive sha384=$sha384"
