#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Select CI lanes and affected Cargo packages from changed files.

The selector is fail-safe: changes to shared manifests, toolchains, lint
scripts, or selector code select every lane; workflow changes select the
shell/verification and node-daemon-dependent lanes. Pull-request runs test only
affected workspace packages and their reverse-dependency closure; main, nightly,
and explicit full runs keep the complete suite.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]

LANES = (
    "rust",
    "docs",
    "ui",
    "desktop",
    "live_e2e",
    "system_integration",
    "fuzz",
    "verification",
    "kani",
    "sanitizers",
    "privileged_network",
    "whitepaper",
    "shell",
)

FULL_PREFIXES = ("scripts/ci/",)

WORKFLOW_PREFIXES = (".github/workflows/", ".github/actions/")

VERIFY_LANE_PATHS = {
    "scripts/verify/unsafe-boundaries.sh": {"verification"},
    "scripts/verify/simulators.sh": {"verification"},
    "scripts/verify/property-tests.sh": {"verification"},
    "scripts/verify/check-country-branches.py": {"verification"},
    "scripts/verify/check-feature-coverage.py": {"verification"},
    "scripts/verify/feature-coverage.json": {"verification"},
    "scripts/verify/fuzz-smoke.sh": {"fuzz"},
    "scripts/verify/fuzz-long.sh": {"fuzz"},
    "scripts/verify/seed-fuzz-corpus.py": {"fuzz"},
    "scripts/verify/kani.sh": {"kani", "verification"},
    "scripts/verify/check-kani-compat.py": {"kani", "verification"},
    "scripts/verify/miri.sh": {"sanitizers"},
    "scripts/verify/sanitizers.sh": {"sanitizers"},
    "scripts/verify/thread-sanitizer.sh": {"sanitizers"},
    "scripts/verify/linux-integration.sh": {"privileged_network"},
    "scripts/verify/system-integration.sh": {"system_integration"},
    "scripts/verify/bench-netns.sh": {"shell"},
    "scripts/verify/check-docs-links.py": {"docs"},
    "scripts/verify/check-workflows.py": {"verification", "shell"},
}

FULL_PATHS = {
    "Cargo.toml",
    "Cargo.lock",
    "rust-toolchain.toml",
    "rustfmt.toml",
    "clippy.toml",
    "deny.toml",
    "sgconfig.yml",
    "scripts/lint.sh",
    ".githooks/pre-commit",
    ".githooks/commit-msg",
}

Fuzz_CRATES = {
    "quantlinks-net-access",
    "quantlinks-net-air-iface",
    "quantlinks-net-api",
    "quantlinks-net-auth",
    "quantlinks-net-blobs",
    "quantlinks-net-constrained",
    "quantlinks-net-config",
    "quantlinks-net-crypto",
    "quantlinks-net-dtn",
    "quantlinks-net-media",
    "quantlinks-net-overlay",
    "quantlinks-net-plugins",
    "quantlinks-net-policy",
    "quantlinks-net-resolver",
    "quantlinks-net-sync",
    "quantlinks-net-update",
    "quantlinks-net-vpn",
    "quantlinks-net-transport-proto",
    "quantlinks-net-web",
}

KANI_CRATES = {"quantlinks-net-transport-proto", "quantlinks-net-auth", "quantlinks-net-blobs", "quantlinks-net-constrained"}
SANITIZER_CRATES = {"quantlinks-net-transport-io", "quantlinks-net-local-ipc", "quantlinks-net-api", "quantlinks-net-obs", "quantlinks-net-supervisor", "quantlinks-net-vpn", "quantlinks-net-air-iface"}
PRIVILEGED_CRATES = {"quantlinks-net-transport-io", "quantlinks-net-resolver", "quantlinks-net-vpn", "quantlinks-node-daemon", "quantlinks-net-access"}
VERIFICATION_CRATES = {"quantlinks-access-conformance", "quantlinks-net-access", "quantlinks-net-verification", "quantlinks-net-policy", "quantlinks-net-envelope", "quantlinks-net-air", "quantlinks-net-constrained", "quantlinks-net-dtn", "quantlinks-net-transport-proto", "quantlinks-net-crypto", "quantlinks-net-obs", "quantlinks-net-transport-io", "quantlinks-net-vpn", "quantlinks-net-air-iface"}
SYSTEM_INTEGRATION_CRATES = {"quantlinks-node-daemon", "quantlinks-net-supervisor", "quantlinks-net-api", "quantlinks-netctl", "quantlinks-net-release", "quantlinks-net-verification", "quantlinks-net-ui"}
DOCS_PREFIXES = ("docs/",)
DOCS_FILES = {
    "AGENTS.md",
    "README.md",
    "SECURITY.md",
    "CONTRIBUTING.md",
    "GOVERNANCE.md",
    "CODE_OF_CONDUCT.md",
    "SUPPORT.md",
    "MAINTAINERS.md",
    "ROADMAP.md",
}
UI_PREFIXES = ("crates/net-ui/web/", "crates/net-ui/src/")
UI_FILES = {"crates/net-ui/Cargo.toml", "crates/net-ui/build.rs"}
DESKTOP_PREFIXES = ("crates/net-ui/src-tauri/", "crates/net-ui/web/", "packaging/desktop/")
SHELL_PREFIXES = ("packaging/", "scripts/", "docs/whitepaper/", ".githooks/")
WHITEPAPER_PREFIXES = ("docs/whitepaper/", "images/")


def _normalize(path: str) -> str:
    normalized = path.strip()
    while normalized.startswith("./"):
        normalized = normalized[2:]
    return normalized


def is_full_trigger(path: str) -> bool:
    p = _normalize(path)
    if p in FULL_PATHS:
        return True
    return any(p.startswith(prefix) for prefix in FULL_PREFIXES)


def build_package_graph(metadata: dict) -> tuple[dict[str, str], dict[str, set[str]]]:
    """Return package directories and reverse dependencies from cargo metadata."""
    manifests: dict[pathlib.Path, str] = {}
    for pkg in metadata.get("packages", []):
        manifest = pathlib.Path(pkg["manifest_path"]).resolve()
        manifests[manifest] = pkg["name"]
    root = ROOT.resolve()
    dirs: dict[str, str] = {}
    for manifest, name in manifests.items():
        try:
            rel = manifest.parent.resolve().relative_to(root).as_posix()
        except ValueError:
            rel = manifest.parent.as_posix()
        dirs[rel] = name
    reverse: dict[str, set[str]] = {name: set() for name in manifests.values()}
    by_manifest = manifests
    for pkg in metadata.get("packages", []):
        dependent = pkg["name"]
        for dep in pkg.get("dependencies", []):
            dep_path = dep.get("path")
            if not dep_path:
                continue
            dep_manifest = (pathlib.Path(pkg["manifest_path"]).parent / dep_path / "Cargo.toml").resolve()
            dependency = by_manifest.get(dep_manifest)
            if dependency and dependency != dependent:
                reverse.setdefault(dependency, set()).add(dependent)
    return dirs, reverse


def affected_packages(changed: list[str], dirs: dict[str, str], reverse: dict[str, set[str]]) -> list[str]:
    changed_pkgs = {
        name
        for directory, name in dirs.items()
        if any(_normalize(path) == f"{directory}/Cargo.toml" or _normalize(path).startswith(f"{directory}/") for path in changed)
    }
    selected = set(changed_pkgs)
    stack = list(changed_pkgs)
    while stack:
        pkg = stack.pop()
        for dependent in reverse.get(pkg, ()):
            if dependent not in selected:
                selected.add(dependent)
                stack.append(dependent)
    return sorted(selected)


def classify(
    paths: list[str],
    dirs: dict[str, str] | None = None,
    reverse: dict[str, set[str]] | None = None,
    full: bool = False,
) -> dict[str, object]:
    changed = sorted({_normalize(path) for path in paths if _normalize(path)})
    dirs = dirs or {}
    reverse = reverse or {}
    force_full = full or any(is_full_trigger(path) for path in changed)
    packages = affected_packages(changed, dirs, reverse) if not force_full else sorted(set(dirs.values()))
    lanes = {lane: False for lane in LANES}

    def any_path(*prefixes: str) -> bool:
        return any(path.startswith(prefixes) for path in changed)

    def any_pkg(names: set[str]) -> bool:
        return bool(set(packages) & names)

    if force_full:
        lanes = {lane: True for lane in LANES}
        return {
            "full": True,
            "packages": packages,
            "lanes": lanes,
            "changed": changed,
            "reason": "shared configuration, workflow, or selector change",
        }

    workflow_change = any_path(*WORKFLOW_PREFIXES)
    if any_path("docs/access-schema.json", "docs/vectors/access-v2.json") and "quantlinks-access-conformance" in dirs.values():
        packages = sorted(set(packages) | {"quantlinks-access-conformance"})
    if workflow_change and "quantlinks-node-daemon" in dirs.values():
        packages = sorted(set(packages) | {"quantlinks-node-daemon"})
    lanes["rust"] = bool(packages)
    lanes["docs"] = any_path(*DOCS_PREFIXES) or any(path in DOCS_FILES for path in changed) or any_path("crates/net-release/", "crates/net-access/src/")
    lanes["ui"] = (
        any_path(*UI_PREFIXES)
        or any(path in UI_FILES for path in changed)
        or any_pkg({"quantlinks-net-ui", "quantlinks-net-api"})
    )
    lanes["desktop"] = any_path(*DESKTOP_PREFIXES) or any(path in UI_FILES for path in changed) or any_pkg({"quantlinks-net-ui"})
    lanes["live_e2e"] = (
        any_path("crates/node-daemon/", "crates/net-ui/web/", "crates/net-ui/src/", "crates/net-api/")
        or any(path in {"scripts/release/live-e2e.sh", "scripts/dev.sh"} for path in changed)
        or any_pkg({"quantlinks-node-daemon", "quantlinks-net-ui", "quantlinks-net-api"})
    )
    lanes["system_integration"] = any_pkg(SYSTEM_INTEGRATION_CRATES)
    lanes["fuzz"] = any_path("fuzz/") or any_pkg(Fuzz_CRATES) or any_pkg({"quantlinks-net-crypto-fuzz"})
    lanes["verification"] = (
        any_path(
            "property-tests/",
            "docs/vectors/",
            "crates/net-api/src/actions.rs",
            "crates/netctl/src/command.rs",
            "crates/net-config/src/schema.rs",
            "crates/node-daemon/src/role.rs",
            "crates/node-daemon/src/workloads.rs",
            "crates/net-ui/web/src/api.ts",
            "crates/net-ui/web/src/views.ts",
            "crates/net-ui/web/tests/server.mjs",
            "crates/net-ui/src/web.rs",
        )
        or any(path == "docs/policy.md" for path in changed)
        or any_pkg(VERIFICATION_CRATES)
    )
    lanes["kani"] = any_pkg(KANI_CRATES)
    lanes["sanitizers"] = any_pkg(SANITIZER_CRATES)
    lanes["privileged_network"] = any_pkg(PRIVILEGED_CRATES)
    for path in changed:
        if path in VERIFY_LANE_PATHS:
            for lane in VERIFY_LANE_PATHS[path]:
                lanes[lane] = True
        elif path.startswith("scripts/verify/"):
            lanes["verification"] = True
            lanes["shell"] = True
    if workflow_change:
        lanes["shell"] = True
        lanes["verification"] = True
    lanes["whitepaper"] = (
        any_path(*WHITEPAPER_PREFIXES)
        or any(path == "docs/quantlinks-whitepaper.pdf" for path in changed)
    )
    lanes["shell"] = any_path(*SHELL_PREFIXES) or workflow_change
    return {
        "full": False,
        "packages": packages,
        "lanes": lanes,
        "changed": changed,
        "reason": "",
    }


def metadata_graph() -> tuple[dict[str, str], dict[str, set[str]]]:
    metadata = json.loads(
        subprocess.check_output(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=ROOT,
            text=True,
        )
    )
    return build_package_graph(metadata)


def changed_from_git(base: str, head: str) -> list[str]:
    output = subprocess.check_output(
        ["git", "diff", "--name-only", f"{base}...{head}"],
        cwd=ROOT,
        text=True,
    )
    return [line for line in output.splitlines() if line.strip()]


def changed_staged() -> list[str]:
    output = subprocess.check_output(
        ["git", "diff", "--cached", "--name-only"],
        cwd=ROOT,
        text=True,
    )
    return [line for line in output.splitlines() if line.strip()]


def write_outputs(result: dict[str, object], output_path: str, summary_path: str | None) -> None:
    lanes = result["lanes"]
    packages = result["packages"]
    lines = [f"full={'true' if result['full'] else 'false'}"]
    for lane in LANES:
        lines.append(f"{lane}={'true' if lanes[lane] else 'false'}")
    lines.append(f"rust_packages={','.join(packages)}")
    if output_path:
        with open(output_path, "a", encoding="utf-8") as handle:
            handle.write("\n".join(lines) + "\n")
    if summary_path:
        with open(summary_path, "a", encoding="utf-8") as handle:
            handle.write("## CI selection\n\n")
            if result["full"]:
                handle.write("- Full suite: yes" + (f" ({result['reason']})" if result["reason"] else "") + "\n")
            else:
                handle.write("- Full suite: no\n")
            handle.write(f"- Changed files: {len(result['changed'])}\n")
            handle.write(f"- Affected packages: {', '.join(packages) if packages else 'none'}\n")
            selected = [lane for lane in LANES if lanes[lane]]
            handle.write(f"- Selected lanes: {', '.join(selected) if selected else 'none'}\n\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base")
    parser.add_argument("--head")
    parser.add_argument("--staged", action="store_true")
    parser.add_argument("--full", action="store_true")
    parser.add_argument("--paths", nargs="*", help=argparse.SUPPRESS)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--github-output")
    parser.add_argument("--summary-file")
    args = parser.parse_args()

    if args.paths is not None:
        changed = args.paths
    elif args.staged:
        changed = changed_staged()
    elif args.base and args.head:
        changed = changed_from_git(args.base, args.head)
    else:
        changed = []
        args.full = True

    dirs, reverse = metadata_graph()
    result = classify(changed, dirs, reverse, args.full)
    if args.json:
        print(json.dumps(result, indent=2, sort_keys=True))
    else:
        write_outputs(result, args.github_output or "", args.summary_file)
        selected = [lane for lane in LANES if result["lanes"][lane]]
        print(
            f"affected-ci: full={str(result['full']).lower()} packages={','.join(result['packages']) or '-'} "
            f"lanes={','.join(selected) or '-'}"
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
