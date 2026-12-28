#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Verify scripts/dev-tools.env stays in sync with other repository pins."""

from __future__ import annotations

import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[1]


def require(condition: bool, message: str, errors: list[str]) -> None:
    if not condition:
        errors.append(message)


def parse_manifest(path: pathlib.Path, errors: list[str]) -> dict[str, str]:
    values: dict[str, str] = {}
    if not path.is_file():
        errors.append(f"missing manifest: {path.relative_to(ROOT)}")
        return values
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if "=" not in line:
            errors.append(f"{path.relative_to(ROOT)}:{lineno}: expected KEY=VALUE")
            continue
        key, value = line.split("=", 1)
        values[key.strip()] = value.strip()
    required = [
        "RUST_VERSION",
        "NODE_MIN_MAJOR",
        "PNPM_VERSION",
        "AST_GREP_VERSION",
        "TYPOS_VERSION",
        "GITLEAKS_VERSION",
        "SHELLCHECK_VERSION",
        "TYPST_VERSION",
        "CARGO_DENY_VERSION",
        "CARGO_NEXTEST_VERSION",
        "CARGO_LLVM_COV_VERSION",
        "KANI_VERSION",
    ]
    for key in required:
        require(key in values and bool(values[key]), f"manifest is missing {key}", errors)
    return values


def main() -> int:
    errors: list[str] = []
    manifest = parse_manifest(ROOT / "scripts/dev-tools.env", errors)

    toolchain_path = ROOT / "rust-toolchain.toml"
    toolchain_text = toolchain_path.read_text(encoding="utf-8")
    channel = re.search(r'^channel\s*=\s*"([^"]+)"', toolchain_text, re.MULTILINE)
    require(channel is not None, "rust-toolchain.toml is missing channel", errors)
    if channel is not None:
        require(
            manifest.get("RUST_VERSION") == channel.group(1),
            f"RUST_VERSION {manifest.get('RUST_VERSION')} != rust-toolchain.toml channel {channel.group(1)}",
            errors,
        )

    package = json.loads((ROOT / "crates/net-ui/web/package.json").read_text(encoding="utf-8"))
    package_manager = str(package.get("packageManager", ""))
    require(
        package_manager == f"pnpm@{manifest.get('PNPM_VERSION')}",
        f"PNPM_VERSION {manifest.get('PNPM_VERSION')} != package.json packageManager {package_manager}",
        errors,
    )
    node_engine = str(package.get("engines", {}).get("node", ""))
    expected_node = f">={manifest.get('NODE_MIN_MAJOR')}"
    require(
        node_engine == expected_node,
        f"NODE_MIN_MAJOR {manifest.get('NODE_MIN_MAJOR')} != package.json engines.node {node_engine}",
        errors,
    )

    ci_text = (ROOT / ".github/workflows/ci.yml").read_text(encoding="utf-8")
    continuous_text = (ROOT / ".github/workflows/continuous-verification.yml").read_text(encoding="utf-8")
    pins = [
        ("AST_GREP_VERSION", re.findall(r"@ast-grep/cli@([0-9.]+)", ci_text), ci_text),
        ("TYPOS_VERSION", re.findall(r"typos@([0-9.]+)", ci_text), ci_text),
        ("GITLEAKS_VERSION", re.findall(r"\bversion=([0-9.]+)", ci_text), ci_text),
        ("CARGO_DENY_VERSION", re.findall(r"cargo-deny@([0-9.]+)", ci_text), ci_text),
        ("CARGO_NEXTEST_VERSION", re.findall(r"cargo-nextest@([0-9.]+)", ci_text), ci_text),
        ("CARGO_LLVM_COV_VERSION", re.findall(r"cargo-llvm-cov@([0-9.]+)", continuous_text), continuous_text),
        ("KANI_VERSION", re.findall(r"kani-verifier --version ([0-9.]+)", ci_text), ci_text),
        ("TYPST_VERSION", re.findall(r'typst-version:\s*"([0-9.]+)"', ci_text), ci_text),
    ]
    for key, found, _source in pins:
        require(bool(found), f"could not find the CI pin for {key}", errors)
        for version in sorted(set(found)):
            require(
                manifest.get(key) == version,
                f"{key} {manifest.get(key)} != CI pin {version}",
                errors,
            )

    for relative in (
        ".github/requirements/semgrep.txt",
        ".github/requirements/reuse.txt",
        "scripts/check-dev-tools.sh",
        "scripts/install-dev-tools.sh",
        "scripts/install-dev-tools.ps1",
    ):
        require((ROOT / relative).is_file(), f"missing {relative}", errors)

    kani_script = (ROOT / "scripts/verify/kani.sh").read_text(encoding="utf-8")
    kani_default = re.search(r'KANI_VERSION="\$\{KANI_VERSION:-([^}]+)\}"', kani_script)
    require(kani_default is not None, "scripts/verify/kani.sh is missing KANI_VERSION default", errors)
    if kani_default is not None:
        require(
            kani_default.group(1) == manifest.get("KANI_VERSION"),
            f"KANI_VERSION {manifest.get('KANI_VERSION')} != scripts/verify/kani.sh default {kani_default.group(1)}",
            errors,
        )

    if errors:
        for error in errors:
            print(f"dev-tools-manifest: {error}", file=sys.stderr)
        return 1
    print("dev-tools-manifest: scripts/dev-tools.env matches repository tool pins")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
