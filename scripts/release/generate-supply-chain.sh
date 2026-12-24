#!/usr/bin/env bash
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
cp -R "$artifact_dir/." "$output_dir/"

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
