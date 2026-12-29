#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Publish publishable workspace crates to crates.io in dependency order.

The script reads ``cargo metadata``, selects every workspace package without
``publish = false``, topologically sorts them by internal dependencies, and
publishes each crate with ``cargo publish --locked -p <name>``. Already
published versions are skipped, and transient crates.io index propagation or
rate-limit failures are retried.

Use ``--check-only`` to validate the tag/version match and print the publish
order without network access or credentials. Use ``--verify-isolated`` to
check that each publishable crate builds when selected on its own, which
catches missing dependency features that workspace feature unification hides.
Use ``--dry-run`` to run ``cargo publish --dry-run`` for the selected crates.
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import subprocess
import sys
import time
import urllib.error
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[2]
CRATES_IO = "https://crates.io/api/v1/crates"
USER_AGENT = "quantlinks-publish-crates (https://github.com/quantlinks/quantlinks)"

RETRY_DELAYS = (15, 30, 60, 120, 300, 600, 600, 600, 600, 600, 600, 600)


def run(args: list[str], *, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(args, cwd=ROOT, text=True, capture_output=True, check=check)


def load_metadata() -> dict:
    result = run(["cargo", "metadata", "--no-deps", "--format-version", "1"])
    return json.loads(result.stdout)


def publishable_packages(metadata: dict) -> dict[str, dict]:
    return {
        package["name"]: package
        for package in metadata["packages"]
        if package.get("publish") != []
    }


def publish_order(packages: dict[str, dict]) -> list[str]:
    names = set(packages)
    deps: dict[str, set[str]] = {name: set() for name in names}
    for name, package in packages.items():
        for dependency in package.get("dependencies", []):
            dep_name = dependency.get("name")
            if dep_name in names and dep_name != name:
                deps[name].add(dep_name)

    order: list[str] = []
    remaining = {name: set(values) for name, values in deps.items()}
    while remaining:
        ready = sorted(name for name, values in remaining.items() if not values)
        if not ready:
            cycle = ", ".join(sorted(remaining))
            raise SystemExit(f"publish-crates: dependency cycle among: {cycle}")
        for name in ready:
            order.append(name)
            del remaining[name]
        for values in remaining.values():
            values.difference_update(ready)
    return order


def unpublishable_dependencies(metadata: dict) -> list[str]:
    """Return dependencies that would make ``cargo publish`` fail.

    A publishable crate cannot depend on an unpublished workspace crate, and
    every path dependency it keeps needs a version. Cargo drops path-only
    dev-dependencies when packaging.
    """
    unpublished = {
        package["name"]
        for package in metadata["packages"]
        if package.get("publish") == []
    }
    problems: list[str] = []
    for name, package in sorted(publishable_packages(metadata).items()):
        for dependency in package.get("dependencies", []):
            if not dependency.get("path"):
                continue
            versioned = dependency.get("req", "*") != "*"
            dep_name = dependency.get("name")
            if dependency.get("kind") == "dev" and not versioned:
                continue
            if dep_name in unpublished:
                problems.append(f"{name} depends on unpublished crate {dep_name}")
            elif not versioned:
                problems.append(f"{name} has an unversioned path dependency {dep_name}")
    return problems


def verify_packaging(order: list[str]) -> bool:
    """Build every crate tarball together so packaging errors surface early."""
    args = ["cargo", "package", "--locked", "--no-verify", "--allow-dirty"]
    for name in order:
        args += ["-p", name]
    result = run(args, check=False)
    if result.returncode != 0:
        sys.stderr.write(result.stderr)
        print("publish-crates: cargo package failed", file=sys.stderr)
        return False
    return True


def version_exists(name: str, version: str) -> bool:
    url = f"{CRATES_IO}/{name}/{version}"
    request = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status == 200
    except urllib.error.HTTPError as error:
        if error.code == 404:
            return False
        print(
            f"publish-crates: crates.io lookup for {name} {version} failed with HTTP {error.code}; continuing",
            file=sys.stderr,
        )
        return False
    except urllib.error.URLError as error:
        print(
            f"publish-crates: crates.io lookup for {name} {version} failed ({error.reason}); continuing",
            file=sys.stderr,
        )
        return False


def check_versions(packages: dict[str, dict], tag: str | None) -> str | None:
    versions = sorted({package["version"] for package in packages.values()})
    if len(versions) != 1:
        print(
            "publish-crates: publishable crates have mixed versions: "
            + ", ".join(versions),
            file=sys.stderr,
        )
        return None
    version = versions[0]
    if tag is not None:
        expected = tag[1:] if tag.startswith("v") else tag
        if version != expected:
            print(
                f"publish-crates: tag {tag!r} does not match workspace version {version!r}",
                file=sys.stderr,
            )
            return None
    return version


def is_transient_failure(output: str) -> bool:
    """Return whether cargo publish output describes a retryable failure.

    Compile and package-verification failures are deterministic, so they must
    not be retried even if a diagnostic happens to contain generic wording
    such as "could not find".
    """
    if "could not compile" in output or "failed to verify package tarball" in output:
        return False
    return any(
        marker in output
        for marker in (
            "429",
            "rate limit",
            "too many requests",
            "failed to select a version",
            "no matching package named",
            "failed to get",
            "spurious network error",
            "http 500",
            "http 502",
            "http 503",
            "http 504",
        )
    )


def verify_isolated_packages(order: list[str]) -> bool:
    """Check each publishable crate builds without workspace feature unification."""
    for name in order:
        result = run(["cargo", "check", "--locked", "-p", name], check=False)
        if result.returncode != 0:
            if result.stdout:
                sys.stdout.write(result.stdout)
            if result.stderr:
                sys.stderr.write(result.stderr)
            print(
                f"publish-crates: {name} does not build independently",
                file=sys.stderr,
            )
            return False
    return True


def cargo_publish(name: str, version: str, *, dry_run: bool) -> None:
    if not dry_run and version_exists(name, version):
        print(f"publish-crates: skip {name} {version} (already published)")
        return

    args = ["cargo", "publish", "--locked", "-p", name]
    if dry_run:
        args.append("--dry-run")

    for attempt, delay in enumerate((0, *RETRY_DELAYS), start=1):
        if delay:
            print(
                f"publish-crates: retry {name} in {delay}s (attempt {attempt})",
                file=sys.stderr,
            )
            time.sleep(delay)
        if not dry_run and version_exists(name, version):
            print(f"publish-crates: {name} {version} is published")
            return
        result = run(args, check=False)
        if result.stdout:
            sys.stdout.write(result.stdout)
        if result.stderr:
            sys.stderr.write(result.stderr)
        if result.returncode == 0:
            print(f"publish-crates: published {name} {version}")
            return
        output = f"{result.stdout}\n{result.stderr}".lower()
        if "already uploaded" in output or "already exists" in output:
            print(f"publish-crates: {name} {version} already exists")
            return
        if not is_transient_failure(output):
            raise SystemExit(f"publish-crates: failed to publish {name}")

    raise SystemExit(f"publish-crates: exhausted retries publishing {name}")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--tag",
        help="release tag (for example v1.1.2) that must match the workspace version",
    )
    parser.add_argument(
        "--check-only",
        action="store_true",
        help="validate versions and print the publish order without publishing",
    )
    parser.add_argument(
        "--verify-isolated",
        action="store_true",
        help="check that each publishable crate builds when selected on its own",
    )
    parser.add_argument(
        "--verify-package",
        action="store_true",
        help="build a tarball for every publishable crate without publishing",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="run cargo publish --dry-run for each crate",
    )
    args = parser.parse_args()

    metadata = load_metadata()
    packages = publishable_packages(metadata)
    if not packages:
        print("publish-crates: no publishable packages found", file=sys.stderr)
        return 1
    version = check_versions(packages, args.tag)
    if version is None:
        return 1
    problems = unpublishable_dependencies(metadata)
    if problems:
        for problem in problems:
            print(f"publish-crates: {problem}", file=sys.stderr)
        return 1
    order = publish_order(packages)
    print(f"publish-crates: {len(order)} crates at version {version}")
    for index, name in enumerate(order, start=1):
        print(f"publish-crates: {index:2d}. {name}")

    if args.verify_isolated:
        if not verify_isolated_packages(order):
            return 1
        print(f"publish-crates: verified {len(order)} crates build independently")
    if args.verify_package:
        if not verify_packaging(order):
            return 1
        print(f"publish-crates: packaged {len(order)} crates")
    if args.check_only or args.verify_isolated or args.verify_package:
        return 0
    if not args.dry_run and not os.environ.get("CARGO_REGISTRY_TOKEN"):
        print(
            "publish-crates: CARGO_REGISTRY_TOKEN is required to publish",
            file=sys.stderr,
        )
        return 1
    for name in order:
        cargo_publish(name, version, dry_run=args.dry_run)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
