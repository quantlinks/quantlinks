#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Verify pinned upstream/tool versions against docs/supply-chain-pins.json."""

import argparse
import json
import pathlib
import re
import tomllib


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", default="")
    args = parser.parse_args()
    root = pathlib.Path(__file__).resolve().parents[2]
    pins = json.loads((root / "docs/supply-chain-pins.json").read_text(encoding="utf-8"))
    lock = tomllib.loads((root / "Cargo.lock").read_text(encoding="utf-8"))
    versions = {}
    for package in lock.get("package", []):
        name = package.get("name")
        if name in pins["cargo"]:
            versions[name] = package.get("version")
    errors = []
    for name, expected in sorted(pins["cargo"].items()):
        actual = versions.get(name)
        if actual != expected:
            errors.append(f"{name}: expected {expected}, found {actual}")
    kani_script = (root / "scripts/verify/kani.sh").read_text(encoding="utf-8")
    match = re.search(r'^KANI_VERSION="\$\{KANI_VERSION:-([^}]+)\}"', kani_script, re.MULTILINE)
    kani = match.group(1) if match else None
    if kani != pins["tools"]["kani"]:
        errors.append(f"kani: expected {pins['tools']['kani']}, found {kani}")
    whitepaper = (root / "docs/whitepaper/build.sh").read_text(encoding="utf-8")
    typst_match = re.search(r"typst (\d+\.\d+\.\d+) is required", whitepaper)
    typst = typst_match.group(1) if typst_match else None
    if typst != pins["tools"]["typst"]:
        errors.append(f"typst: expected {pins['tools']['typst']}, found {typst}")
    release = (root / "docs/release-engineering.md").read_text(encoding="utf-8")
    for key in ("Pinned-upstream upgrade checklist", "cargo-vet equivalent"):
        if key.lower() not in release.lower():
            errors.append(f"docs/release-engineering.md missing section: {key}")
    result = {
        "schema": pins["schema"],
        "cargo_versions": versions,
        "tools": {"kani": kani, "typst": typst},
        "checklist": pins["checklist"],
        "passed": not errors,
    }
    text = json.dumps(result, indent=2, sort_keys=True) + "\n"
    if args.output:
        pathlib.Path(args.output).write_text(text, encoding="utf-8")
    if errors:
        for error in errors:
            print(f"upstream-pins: {error}")
        return 1
    print(f"upstream-pins: verified {len(versions)} crate pins and {len(pins['tools'])} tool pins")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
