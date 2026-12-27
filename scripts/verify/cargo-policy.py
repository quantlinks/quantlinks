#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Dependency policy gate for the CNSA 2.0 / AGPL release path.

Without arguments, checks workspace manifests for forbidden direct dependencies
and checks the active cargo dependency graph for banned crates (matching
cargo-deny/deny.toml). With --lockfile PATH, scans a raw lockfile for banned
crate names (used to verify that the gate fails on a bad input).
"""

import argparse
import pathlib
import subprocess
import sys
import tomllib

BANNED = {
    "ring",
    "openssl",
    "openssl-sys",
    "native-tls",
    "security-framework",
    "schannel",
    "x25519-dalek",
    "curve25519-dalek",
    "ed25519-dalek",
    "ed25519",
    "chacha20poly1305",
    "blake3",
    "pqcrypto-kyber",
    "pqcrypto-dilithium",
    "kyber",
    "dilithium",
    "oqs",
    "liboqs",
    "rustls-native-certs",
}
# chacha20 is allowed only as a transitive RNG dependency of rand/noq-proto;
# direct dependency declarations are rejected below.
DIRECT_BANNED = BANNED | {"chacha20"}


def scan_lockfile(path: pathlib.Path) -> list[str]:
    if not path.is_file():
        return [f"missing {path}"]
    errors = []
    for lineno, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        stripped = line.strip()
        if stripped.startswith("name = \""):
            name = stripped.split("\"", 2)[1]
            if name in BANNED:
                errors.append(f"{path}:{lineno}: banned dependency {name} is present")
    return errors


def scan_manifests(root: pathlib.Path) -> list[str]:
    errors = []
    for path in sorted(root.rglob("Cargo.toml")):
        relative = path.relative_to(root)
        if any(part in {"target", ".git", "node_modules"} for part in relative.parts):
            continue
        try:
            data = tomllib.loads(path.read_text(encoding="utf-8"))
        except tomllib.TOMLDecodeError as error:
            errors.append(f"{path}: invalid TOML: {error}")
            continue
        for section in ("dependencies", "dev-dependencies", "build-dependencies"):
            deps = data.get(section, {})
            if isinstance(deps, dict):
                for name in deps:
                    if name in DIRECT_BANNED:
                        errors.append(f"{path}: forbidden direct {section} entry {name}")
        for target in data.get("target", {}).values():
            if not isinstance(target, dict):
                continue
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                deps = target.get(section, {})
                if isinstance(deps, dict):
                    for name in deps:
                        if name in DIRECT_BANNED:
                            errors.append(f"{path}: forbidden target {section} entry {name}")
    return errors


def active_graph(root: pathlib.Path) -> tuple[set[str], str]:
    result = subprocess.run(
        [
            "cargo",
            "tree",
            "--locked",
            "--workspace",
            "--all-targets",
            "--all-features",
            "--prefix",
            "none",
        ],
        cwd=root,
        capture_output=True,
        text=True,
        check=False,
    )
    if result.returncode != 0:
        return set(), result.stderr.strip()
    names = set()
    for line in result.stdout.splitlines():
        token = line.strip().split(" ", 1)[0]
        if token and token not in {"", "(*)"}:
            names.add(token)
    return names, ""


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--lockfile")
    args = parser.parse_args()
    root = pathlib.Path.cwd()
    if args.lockfile:
        errors = scan_lockfile(pathlib.Path(args.lockfile))
    else:
        errors = scan_manifests(root)
        active, error = active_graph(root)
        if error:
            errors.append(f"cargo tree failed: {error}")
        else:
            for crate in sorted(active & BANNED):
                errors.append(f"active dependency graph contains banned crate {crate}")
        if not errors:
            lock = root / "Cargo.lock"
            if not lock.is_file():
                errors.append(f"missing {lock}")
    if errors:
        print("cargo-policy: failed", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print("cargo-policy: active graph and direct manifests satisfy dependency policy")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
