#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Generate grouped markdown release notes from git history between tags."""

import argparse
import pathlib
import re
import subprocess
import sys


TAG_RE = re.compile(r"^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
CONVENTIONAL_RE = re.compile(
    r"^(?P<type>[A-Za-z]+)(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<description>.+)$"
)
SECURITY_ADVISORY_RE = re.compile(
    r"\b(?:CVE-\d{4}-\d{4,}|GHSA-[0-9a-z]{4}-[0-9a-z]{4}-[0-9a-z]{4})\b",
    re.IGNORECASE,
)
REPOSITORY = "https://github.com/quantlinks/quantlinks"


def fail(message: str) -> "None":
    print(f"release-notes: error: {message}", file=sys.stderr)
    raise SystemExit(1)


def git(root: pathlib.Path, args: list[str], *, check: bool = True) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(["git", *args], cwd=root, check=False, text=True, capture_output=True)
    if check and result.returncode != 0:
        fail(f"git {' '.join(args)} failed: {result.stderr.strip()}")
    return result


def previous_tag_for(root: pathlib.Path, tag: str) -> str:
    result = git(
        root,
        ["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*", f"{tag}^"],
        check=False,
    )
    if result.returncode == 0 and TAG_RE.match(result.stdout.strip()):
        return result.stdout.strip()
    return ""


def collect_commits(root: pathlib.Path, revision_range: str) -> list[tuple[str, str, str]]:
    result = git(
        root,
        ["log", "--no-merges", "--format=%h%x1f%s%x1f%b%x1e", revision_range],
    )
    commits: list[tuple[str, str, str]] = []
    for entry in result.stdout.split("\x1e"):
        entry = entry.strip()
        if not entry:
            continue
        parts = entry.split("\x1f")
        short = parts[0].strip() if parts else ""
        subject = parts[1].strip() if len(parts) > 1 else ""
        body = parts[2].strip() if len(parts) > 2 else ""
        commits.append((short, subject, body))
    return commits


def is_security_fix(match: re.Match[str] | None, subject: str, body: str) -> bool:
    if match is not None:
        scope = (match.group("scope") or "").lower()
        if match.group("type").lower() == "fix" and scope.startswith("security"):
            return True
    combined = f"{subject}\n{body}"
    return bool(SECURITY_ADVISORY_RE.search(combined)) or "Security-Impact:" in body


def group_commits(commits: list[tuple[str, str, str]]) -> dict[str, list[str]]:
    groups: dict[str, list[str]] = {
        "Breaking Changes": [],
        "Security Fixes": [],
        "Features": [],
        "Fixes": [],
        "Other Changes": [],
    }
    for short, subject, body in commits:
        if subject.startswith("chore(release): v"):
            continue
        match = CONVENTIONAL_RE.match(subject)
        breaking = "BREAKING CHANGE:" in body or "BREAKING-CHANGE:" in body
        entry = f"- {subject} ({short})"
        if match:
            kind = match.group("type").lower()
            if match.group("breaking") or breaking:
                groups["Breaking Changes"].append(entry)
            elif is_security_fix(match, subject, body):
                groups["Security Fixes"].append(entry)
            elif kind == "feat":
                groups["Features"].append(entry)
            elif kind == "fix":
                groups["Fixes"].append(entry)
            else:
                groups["Other Changes"].append(entry)
        elif breaking:
            groups["Breaking Changes"].append(entry)
        elif is_security_fix(None, subject, body):
            groups["Security Fixes"].append(entry)
        else:
            groups["Other Changes"].append(entry)
    return groups


def render_notes(tag: str, previous_tag: str, groups: dict[str, list[str]]) -> str:
    lines = [f"# quantlinks {tag}", ""]
    compare = (
        f"[`{previous_tag}...{tag}`]({REPOSITORY}/compare/{previous_tag}...{tag})"
        if previous_tag
        else f"[`{tag}`]({REPOSITORY}/releases/tag/{tag})"
    )
    lines.extend(["## What's Changed", ""])
    for heading in (
        "Breaking Changes",
        "Security Fixes",
        "Features",
        "Fixes",
        "Other Changes",
    ):
        items = groups.get(heading, [])
        if not items and heading not in ("Breaking Changes", "Security Fixes"):
            continue
        lines.extend([f"### {heading}", ""])
        if items:
            lines.extend(items)
        else:
            lines.append("*(None)*")
        lines.append("")
    lines.extend(["### Full Changelog", "", compare, ""])
    lines.extend(
        [
            "---",
            "",
            "### Release verification",
            "",
            "- **Checksums:** `SHA384SUMS`",
            "- **SBOM:** `sbom.cdx.json`",
            "- **Provenance:** `provenance.json`",
            "- **Update manifests:** unsigned templates are attached per archive; production manifests must be signed offline with the pinned ML-DSA-87 + LMS/XMSS HSM keys before updater rollout.",
            "- **Installation and upgrades:** see `docs/install.md` and `docs/release-process.md`.",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--tag", required=True)
    parser.add_argument("--previous-tag", default="")
    parser.add_argument("--output", default="")
    parser.add_argument("--allow-missing-tag", action="store_true")
    args = parser.parse_args()
    if not TAG_RE.match(args.tag):
        fail(f"release tag must be exact vX.Y.Z, got {args.tag!r}")
    root = pathlib.Path(subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        check=False,
        text=True,
        capture_output=True,
    ).stdout.strip() or pathlib.Path.cwd())
    tag_exists = git(root, ["rev-parse", "--verify", f"refs/tags/{args.tag}"], check=False).returncode == 0
    if not tag_exists and not args.allow_missing_tag:
        fail(f"tag {args.tag} does not exist")
    target = args.tag if tag_exists else "HEAD"
    previous = args.previous_tag
    if previous and git(root, ["rev-parse", "--verify", f"refs/tags/{previous}"], check=False).returncode != 0:
        fail(f"previous tag {previous} does not exist")
    if not previous and tag_exists:
        previous = previous_tag_for(root, args.tag)
    revision_range = f"{previous}..{target}" if previous else target
    commits = collect_commits(root, revision_range)
    notes = render_notes(args.tag, previous, group_commits(commits))
    if args.output:
        output = pathlib.Path(args.output)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(notes, encoding="utf-8")
        print(f"release-notes: wrote {output} ({len(commits)} commits)")
    else:
        sys.stdout.write(notes)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
