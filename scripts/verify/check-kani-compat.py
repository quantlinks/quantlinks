#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Ensure the workspace MSRV is compatible with the pinned Kani toolchain.

Kani ships with its own nightly toolchain; Cargo refuses to build workspace
crates when `workspace.package.rust-version` is newer than that nightly's
release version. Run from pre-commit/lint policy and from kani.sh so MSRV and
Kani version bumps cannot drift silently.
"""

import pathlib
import re
import sys
import tomllib


def parse_version(text: str) -> tuple[int, int, int]:
    match = re.match(r"^(\d+)\.(\d+)\.(\d+)", text.strip())
    if not match:
        raise ValueError(f"invalid semantic version: {text!r}")
    return tuple(int(part) for part in match.groups())


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    kani_script = (root / "scripts/verify/kani.sh").read_text(encoding="utf-8")
    version_match = re.search(
        r'^KANI_VERSION="\$\{KANI_VERSION:-([^}]+)\}"', kani_script, re.MULTILINE
    )
    rust_match = re.search(
        r'^KANI_RUST_VERSION="([^"]+)"', kani_script, re.MULTILINE
    )
    if not version_match or not rust_match:
        print(
            "kani-compat: scripts/verify/kani.sh must define KANI_VERSION and KANI_RUST_VERSION",
            file=sys.stderr,
        )
        return 1
    kani_version = version_match.group(1)
    kani_rust = rust_match.group(1)

    workflows = sorted((root / ".github/workflows").glob("*.yml"))
    for path in workflows:
        text = path.read_text(encoding="utf-8")
        for match in re.finditer(r"""kani-verifier --version\s+([^\s"']+)""", text):
            if match.group(1) != kani_version:
                print(
                    f"kani-compat: {path.relative_to(root)} installs Kani "
                    f"{match.group(1)} but kani.sh pins {kani_version}",
                    file=sys.stderr,
                )
                return 1

    manifest = tomllib.loads((root / "Cargo.toml").read_text(encoding="utf-8"))
    workspace_rust = manifest["workspace"]["package"]["rust-version"]
    errors = []
    if parse_version(workspace_rust) > parse_version(kani_rust):
        errors.append(
            f"workspace.package.rust-version {workspace_rust} is newer than "
            f"Kani {kani_version} bundled toolchain {kani_rust}"
        )

    for path in sorted((root / "crates").glob("*/Cargo.toml")):
        data = tomllib.loads(path.read_text(encoding="utf-8"))
        value = data.get("package", {}).get("rust-version")
        if not isinstance(value, str):
            continue
        if parse_version(value) > parse_version(kani_rust):
            errors.append(
                f"{path.relative_to(root)} rust-version {value} is newer than "
                f"Kani {kani_version} bundled toolchain {kani_rust}"
            )

    clippy = (root / "clippy.toml").read_text(encoding="utf-8")
    clippy_match = re.search(r'^msrv\s*=\s*"([^"]+)"', clippy, re.MULTILINE)
    if not clippy_match:
        errors.append("clippy.toml must define msrv")
    elif clippy_match.group(1) != workspace_rust:
        errors.append(
            f"clippy.toml msrv {clippy_match.group(1)} does not match workspace "
            f"rust-version {workspace_rust}"
        )

    if errors:
        print("kani-compat: failed", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print(
        f"kani-compat: workspace rust-version {workspace_rust} <= "
        f"Kani {kani_version} toolchain {kani_rust}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
