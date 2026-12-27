#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Validate all lockfiles: Dependabot coverage, Tauri exact pins, and advisory floors."""

import json
import pathlib
import re
import sys
import tomllib


def version_tuple(text: str) -> tuple[int, int, int]:
    parts = [int(part) for part in re.findall(r"\d+", text)[:3]]
    while len(parts) < 3:
        parts.append(0)
    return (parts[0], parts[1], parts[2])


def discover(root: pathlib.Path, pattern: str) -> list[str]:
    found = []
    for path in sorted(root.rglob(pattern)):
        relative = path.relative_to(root)
        if any(part in {"target", ".git", "node_modules"} for part in relative.parts):
            continue
        found.append(relative.as_posix())
    return found


def dependabot_entries(root: pathlib.Path) -> list[tuple[str, str, int | None]]:
    path = root / ".github/dependabot.yml"
    text = path.read_text(encoding="utf-8")
    entries: list[tuple[str, str, int | None]] = []
    ecosystem = ""
    directory = ""
    limit: int | None = None
    for raw in text.splitlines():
        line = raw.strip()
        if line.startswith("- package-ecosystem:"):
            if ecosystem and directory:
                entries.append((ecosystem, directory, limit))
            ecosystem = line.split(":", 1)[1].strip()
            directory = ""
            limit = None
        elif ecosystem and line.startswith("directory:"):
            directory = line.split(":", 1)[1].strip().strip("'\"")
        elif ecosystem and line.startswith("open-pull-requests-limit:"):
            value = line.split(":", 1)[1].strip()
            try:
                limit = int(value)
            except ValueError:
                limit = -1
    if ecosystem and directory:
        entries.append((ecosystem, directory, limit))
    return entries


def collect_dependencies(manifest: dict) -> dict[str, str]:
    deps: dict[str, str] = {}
    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
        table = manifest.get(section, {})
        if isinstance(table, dict):
            for name, spec in table.items():
                if isinstance(spec, str):
                    deps[name] = spec
                elif isinstance(spec, dict) and isinstance(spec.get("version"), str):
                    deps[name] = spec["version"]
    for target in manifest.get("target", {}).values():
        if isinstance(target, dict):
            deps.update(collect_dependencies(target))
    return deps


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    errors: list[str] = []
    cargo_locks = discover(root, "Cargo.lock")
    pnpm_locks = discover(root, "pnpm-lock.yaml")
    legacy_npm_locks = discover(root, "package-lock.json")
    entries = dependabot_entries(root)
    covered = {(ecosystem, directory) for ecosystem, directory, _limit in entries}
    for ecosystem, directory, limit in entries:
        if limit != 0:
            errors.append(
                f".github/dependabot.yml {ecosystem} {directory} must set "
                "open-pull-requests-limit: 0 so Dependabot does not open PRs"
            )
    if ("github-actions", "/") not in covered:
        errors.append(".github/dependabot.yml must cover github-actions in /")
    for relative in cargo_locks:
        parent = pathlib.PurePosixPath(relative).parent.as_posix()
        directory = "/" if parent == "." else f"/{parent}"
        if ("cargo", directory) not in covered:
            errors.append(f".github/dependabot.yml missing cargo entry for {directory} ({relative})")
    for relative in legacy_npm_locks:
        errors.append(f"legacy npm lockfile must be removed in favor of pnpm-lock.yaml: {relative}")
    for relative in pnpm_locks:
        lock_path = root / relative
        lock_text = lock_path.read_text(encoding="utf-8")
        if "lockfileVersion:" not in lock_text or "importers:" not in lock_text:
            errors.append(f"{relative}: malformed pnpm lockfile")
        parent_path = pathlib.PurePosixPath(relative).parent
        parent = parent_path.as_posix()
        directory = "/" if parent == "." else f"/{parent}"
        if ("npm", directory) not in covered:
            errors.append(
                f".github/dependabot.yml missing npm-ecosystem entry for pnpm lockfile in {directory} ({relative})"
            )
        manifest_path = root / parent_path / "package.json"
        if not manifest_path.is_file():
            errors.append(f"{relative}: missing package.json next to pnpm lockfile")
        else:
            manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
            package_manager = manifest.get("packageManager", "")
            if not isinstance(package_manager, str) or not re.fullmatch(r"pnpm@\d+\.\d+\.\d+", package_manager):
                errors.append(
                    f"{manifest_path.relative_to(root).as_posix()}: packageManager must pin an exact pnpm version"
                )
            engines = manifest.get("engines", {})
            if not isinstance(engines, dict) or engines.get("node") != ">=24":
                errors.append(
                    f"{manifest_path.relative_to(root).as_posix()}: engines.node must require >=24"
                )

    pins = json.loads((root / "docs/supply-chain-pins.json").read_text(encoding="utf-8"))
    desktop = pins.get("desktop", {})
    exact_pins = {str(k): str(v) for k, v in desktop.get("exact_pins", {}).items()}
    advisory_floors = {str(k): str(v) for k, v in desktop.get("advisory_floors", {}).items()}
    desktop_lock = desktop.get("lockfile", "")
    desktop_manifest_rel = desktop.get("manifest", "")
    seen_exact: set[str] = set()
    seen_floors: set[str] = set()

    for relative in cargo_locks:
        data = tomllib.loads((root / relative).read_text(encoding="utf-8"))
        packages = data.get("package", [])
        versions: dict[str, list[str]] = {}
        for package in packages:
            name = package.get("name", "")
            version = str(package.get("version", ""))
            versions.setdefault(name, []).append(version)
        if relative == desktop_lock:
            for name, expected in exact_pins.items():
                if expected in versions.get(name, []):
                    seen_exact.add(name)
                else:
                    errors.append(f"{relative}: expected pinned {name} {expected}, found {versions.get(name, [])}")
            for name, floor in advisory_floors.items():
                found = versions.get(name, [])
                if not found:
                    errors.append(f"{relative}: advisory-floor crate {name} missing")
                    continue
                seen_floors.add(name)
                minimum = version_tuple(floor)
                for version in found:
                    if version_tuple(version) < minimum:
                        errors.append(f"{relative}: {name} {version} is below advisory floor {floor}")

    if desktop_manifest_rel:
        manifest = tomllib.loads((root / desktop_manifest_rel).read_text(encoding="utf-8"))
        declared = collect_dependencies(manifest)
        for name, expected in exact_pins.items():
            if declared.get(name) != f"={expected}":
                errors.append(f"{desktop_manifest_rel}: {name} must be pinned as ={expected}, found {declared.get(name)!r}")
    for name in exact_pins:
        if name not in seen_exact:
            errors.append(f"pinned desktop crate {name} was not verified in {desktop_lock}")
    for name in advisory_floors:
        if name not in seen_floors:
            errors.append(f"advisory-floor crate {name} was not verified in {desktop_lock}")

    if errors:
        print("lockfiles: failed", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print(
        "lockfiles: validated "
        f"{len(cargo_locks)} Cargo.lock and {len(pnpm_locks)} pnpm lockfiles; "
        "Dependabot coverage and PR limits, Tauri exact pins, and advisory floors pass"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
