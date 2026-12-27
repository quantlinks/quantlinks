#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Install a pinned, checksum-verified osv-scanner binary for CI and release gates.
set -euo pipefail

OSV_SCANNER_VERSION="${OSV_SCANNER_VERSION:-2.8.1}"
install_dir="${1:-/usr/local/bin}"

case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) asset="osv-scanner_linux_amd64" ;;
  Linux-aarch64 | Linux-arm64) asset="osv-scanner_linux_arm64" ;;
  Darwin-x86_64) asset="osv-scanner_darwin_amd64" ;;
  Darwin-arm64) asset="osv-scanner_darwin_arm64" ;;
  *)
    echo "error: unsupported platform for osv-scanner: $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

base="https://github.com/google/osv-scanner/releases/download/v${OSV_SCANNER_VERSION}"
tmpdir="$(mktemp -d)"
trap 'rm -rf "$tmpdir"' EXIT

curl -sSfL -o "${tmpdir}/${asset}" "${base}/${asset}"
curl -sSfL -o "${tmpdir}/osv-scanner_SHA256SUMS" "${base}/osv-scanner_SHA256SUMS"
if command -v sha256sum >/dev/null 2>&1; then
  (cd "${tmpdir}" && grep "  ${asset}$" osv-scanner_SHA256SUMS | sha256sum -c -)
else
  (cd "${tmpdir}" && grep "  ${asset}$" osv-scanner_SHA256SUMS | shasum -a 256 -c -)
fi

mkdir -p "${install_dir}"
install -m 0755 "${tmpdir}/${asset}" "${install_dir}/osv-scanner"
echo "installed osv-scanner v${OSV_SCANNER_VERSION} to ${install_dir}/osv-scanner"
