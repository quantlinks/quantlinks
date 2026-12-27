#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Export a clean fork copy with packaging/config identifiers renamed.
set -euo pipefail

if [[ $# -lt 1 ]]; then
  echo "Usage: scripts/release/fork-rename.sh <new-name> [target-directory]" >&2
  exit 2
fi

new_name="$1"
if [[ ! "$new_name" =~ ^[a-z][a-z0-9-]*$ ]]; then
  echo "error: new-name must match ^[a-z][a-z0-9-]*$" >&2
  exit 2
fi
target="${2:-../quantlinks-${new_name}}"
if [[ -e "$target" ]]; then
  echo "error: target $target already exists" >&2
  exit 1
fi

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
mkdir -p "$target"
if [[ -n "${FORK_SOURCE_DIR:-}" ]]; then
  cp -R "${FORK_SOURCE_DIR}/." "$target/"
else
  git -C "$root" archive HEAD | tar -x -C "$target"
fi

python3 - "$target" "$new_name" <<'PY'
import pathlib
import sys

target = pathlib.Path(sys.argv[1])
new_name = sys.argv[2]
rewrites = {
    "quantlinks": new_name,
    "Quantlinks": new_name.capitalize(),
    "QUANTLINKS": new_name.upper(),
}
candidate_paths = [
    target / "packaging",
    target / "crates/net-ui/src-tauri/tauri.conf.json",
    target / "crates/net-ui/src-tauri/Info.plist",
    target / "crates/net-ui/src-tauri/entitlements.plist",
    target / "crates/node-daemon/src/bin",
    target / "crates/node-daemon/src/role_entry.rs",
    target / "crates/net-release/src/bin",
    target / "crates/net-obs/src/bin",
    target / "scripts/release",
    target / "docs/release-engineering.md",
]
# Rename product-named files first so new role/service/installer assets are renamed too.
for root in [target / "packaging", target / "scripts/release"]:
    if not root.is_dir():
        continue
    for path in sorted(root.rglob("*"), reverse=True):
        if path.is_file() and "quantlinks" in path.name:
            renamed = path.with_name(path.name.replace("quantlinks", new_name))
            path.rename(renamed)
for root in candidate_paths:
    paths = [root] if root.is_file() else sorted(root.rglob("*")) if root.is_dir() else []
    for path in paths:
        if not path.is_file() or path.suffix.lower() in {".png", ".woff", ".woff2", ".ico", ".pdf"}:
            continue
        text = path.read_text(encoding="utf-8")
        updated = text
        for old, new in rewrites.items():
            updated = updated.replace(old, new)
        if updated != text:
            path.write_text(updated, encoding="utf-8")
print(f"exported fork source to {target} with product name {new_name}")
PY
