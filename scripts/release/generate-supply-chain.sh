#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Collect build artifacts, generate SBOM/unsigned manifest templates/SLSA
# provenance/SHA-384 checksums, and stage release evidence.
set -euo pipefail

if [[ $# -lt 6 ]]; then
  echo "Usage: scripts/release/generate-supply-chain.sh <artifact-dir> <output-dir> <channel> <release-id> <counter> <commit> [ref]" >&2
  exit 2
fi

artifact_dir="$1"
output_dir="$2"
channel="$3"
release_id="$4"
counter="$5"
commit="$6"
ref="${7:-refs/heads/main}"
root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$root"

if [[ ! -d "$artifact_dir" ]]; then
  echo "error: artifact directory $artifact_dir does not exist" >&2
  exit 1
fi
rm -rf "$output_dir"
mkdir -p "$output_dir"

# Flatten the artifact staging tree to the exact release asset set that GitHub
# attaches. `gh release upload` uses basenames, so checksums and provenance
# must also describe basenames and must exclude nested internal payload files.
python3 - "$artifact_dir" "$output_dir" <<'PY'
import pathlib
import shutil
import sys

artifact_dir = pathlib.Path(sys.argv[1])
output_dir = pathlib.Path(sys.argv[2])
archive_suffixes = (".tar.gz", ".zip", ".deb", ".rpm", ".dmg", ".exe", ".msi", ".pkg")
upload_suffixes = archive_suffixes + (".unsigned-manifest.json", ".sha384")
source_roots = [
    artifact_dir / name
    for name in ("release-linux", "release-macos", "release-windows")
    if (artifact_dir / name).is_dir()
]
if not source_roots:
    source_roots = [artifact_dir]
seen: set[str] = set()
copied = 0
for root in source_roots:
    for path in sorted(root.iterdir()):
        if not path.is_file() or not path.name.endswith(upload_suffixes):
            continue
        if path.name in seen:
            raise SystemExit(f"duplicate flattened release asset name: {path.name}")
        seen.add(path.name)
        shutil.copy2(path, output_dir / path.name)
        copied += 1
if copied == 0:
    raise SystemExit("no uploadable release artifacts found to flatten")
PY

net_release=(cargo run --quiet -p quantlinks-net-release --bin net-release --)
"${net_release[@]}" sbom --output "$output_dir/sbom.cdx.json" >/dev/null

while IFS= read -r archive; do
  relative="${archive#"$output_dir"/}"
  manifest="${archive}.unsigned-manifest.json"
  "${net_release[@]}" manifest \
    --artifact "$archive" \
    --sbom "$output_dir/sbom.cdx.json" \
    --release-id "$release_id" \
    --counter "$counter" \
    --channel "$channel" \
    --output "$manifest" >/dev/null
  echo "generated unsigned manifest template for $relative"
done < <(find "$output_dir" -type f \( -name '*.tar.gz' -o -name '*.zip' -o -name '*.deb' -o -name '*.rpm' -o -name '*.dmg' -o -name '*.exe' -o -name '*.msi' -o -name '*.pkg' \) | sort)

python3 scripts/release/generate-provenance.py \
  --artifact-dir "$output_dir" \
  --output-dir "$output_dir" \
  --commit "$commit" \
  --ref "$ref" \
  --channel "$channel" \
  --release-id "$release_id" \
  --workflow-run "${GITHUB_RUN_ID:-local}"

echo "release evidence staged in $output_dir"
