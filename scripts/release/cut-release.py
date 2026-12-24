#!/usr/bin/env python3
"""Cut a quantlinks release: preview, preflight, version bump, tag, and push."""

import argparse
import os
import pathlib
import re
import subprocess
import sys


SEMVER_RE = re.compile(r"^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
TAG_RE = re.compile(r"^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$")
CONVENTIONAL_RE = re.compile(
    r"^(?P<type>[A-Za-z]+)(?:\((?P<scope>[^)]+)\))?(?P<breaking>!)?:\s*(?P<description>.+)$"
)
VERSION_FILES = [
    "crates/net-ui/web/package.json",
    "crates/net-ui/src-tauri/tauri.conf.json",
    "crates/net-ui/src-tauri/Info.plist",
    "packaging/macos/Info.plist",
]
LOCKFILES = [
    "Cargo.lock",
    "crates/net-ui/src-tauri/Cargo.lock",
    "fuzz/Cargo.lock",
    "property-tests/Cargo.lock",
]
PREFLIGHT_COMMANDS = [
    ["python3", "scripts/verify/check-workflows.py"],
    ["python3", "scripts/verify/check-lockfiles.py"],
    ["python3", "scripts/verify/check-release-process.py"],
    ["python3", "scripts/verify/check-release-signing.py"],
    ["./scripts/lint.sh", "docs"],
    ["python3", "scripts/verify/check-docs-links.py"],
    ["./scripts/lint.sh", "assets"],
    ["./scripts/lint.sh", "deny"],
    ["cargo", "test", "--locked", "-p", "quantlinks-net-release", "--test", "phase23_release", "--test", "phase28_update_server"],
]


def fail(message: str) -> "None":
    print(f"cut-release: error: {message}", file=sys.stderr)
    raise SystemExit(1)


def run(
    command: list[str],
    cwd: pathlib.Path,
    *,
    check: bool = True,
    capture: bool = False,
    env: dict[str, str] | None = None,
) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(
        command,
        cwd=cwd,
        check=False,
        text=True,
        capture_output=capture,
        env=env,
    )
    if check and result.returncode != 0:
        if capture:
            if result.stdout:
                print(result.stdout, file=sys.stderr)
            if result.stderr:
                print(result.stderr, file=sys.stderr)
        fail(f"command failed ({result.returncode}): {' '.join(command)}")
    return result


def git(
    root: pathlib.Path,
    args: list[str],
    *,
    check: bool = True,
    capture: bool = True,
) -> subprocess.CompletedProcess[str]:
    return run(["git", *args], root, check=check, capture=capture)


def repo_root() -> pathlib.Path:
    result = subprocess.run(
        ["git", "rev-parse", "--show-toplevel"],
        check=False,
        text=True,
        capture_output=True,
    )
    if result.returncode == 0 and result.stdout.strip():
        return pathlib.Path(result.stdout.strip())
    return pathlib.Path(__file__).resolve().parents[2]


def parse_semver(version: str) -> tuple[int, int, int]:
    match = SEMVER_RE.match(version)
    if not match:
        fail(f"invalid semantic version: {version!r}")
    return (int(match.group(1)), int(match.group(2)), int(match.group(3)))


def format_semver(parts: tuple[int, int, int]) -> str:
    return f"{parts[0]}.{parts[1]}.{parts[2]}"


def bump_version(current: str, bump: str) -> str:
    parts = parse_semver(current)
    if SEMVER_RE.match(bump):
        candidate = parse_semver(bump)
        if candidate < parts:
            fail(f"exact version {bump} is older than current version {current}")
        return bump
    if bump == "patch":
        return format_semver((parts[0], parts[1], parts[2] + 1))
    if bump == "minor":
        return format_semver((parts[0], parts[1] + 1, 0))
    if bump == "major":
        return format_semver((parts[0] + 1, 0, 0))
    fail(f"invalid bump {bump!r}; expected auto, patch, minor, major, or X.Y.Z")


def read_current_version(root: pathlib.Path) -> str:
    manifest = root / "crates/node-daemon/Cargo.toml"
    try:
        text = manifest.read_text(encoding="utf-8")
    except OSError as error:
        fail(f"cannot read {manifest}: {error}")
    match = re.search(r'^version\s*=\s*"([^"]+)"', text, re.MULTILINE)
    if not match:
        fail(f"cannot find package version in {manifest}")
    return match.group(1)


def last_release_tag(root: pathlib.Path) -> str:
    result = git(root, ["describe", "--tags", "--abbrev=0", "--match", "v[0-9]*.[0-9]*.[0-9]*"], check=False)
    if result.returncode != 0:
        return ""
    tag = result.stdout.strip()
    if not TAG_RE.match(tag):
        return ""
    return tag


def git_commits(root: pathlib.Path, previous_tag: str) -> list[tuple[str, str]]:
    revision_range = f"{previous_tag}..HEAD" if previous_tag else "HEAD"
    result = git(
        root,
        [
            "log",
            "--no-merges",
            f"--format=%h%x1f%s%x1f%b%x1e",
            revision_range,
        ],
    )
    commits: list[tuple[str, str]] = []
    for entry in result.stdout.split("\x1e"):
        entry = entry.strip()
        if not entry:
            continue
        parts = entry.split("\x1f")
        subject = parts[1].strip() if len(parts) > 1 else ""
        body = parts[2].strip() if len(parts) > 2 else ""
        commits.append((subject, body))
    return commits


def auto_bump(commits: list[tuple[str, str]]) -> str:
    level = 0
    for subject, body in commits:
        match = CONVENTIONAL_RE.match(subject)
        breaking = "BREAKING CHANGE:" in body or "BREAKING-CHANGE:" in body
        if match:
            if match.group("breaking") or breaking:
                level = max(level, 3)
            elif match.group("type").lower() == "feat":
                level = max(level, 2)
            elif match.group("type").lower() == "fix":
                level = max(level, 1)
        elif breaking:
            level = max(level, 3)
    if level >= 3:
        return "major"
    if level >= 2:
        return "minor"
    return "patch"


def resolve_version(root: pathlib.Path, bump_input: str) -> tuple[str, str, str, str, int]:
    current = read_current_version(root)
    parse_semver(current)
    previous_tag = last_release_tag(root)
    if bump_input == "auto":
        commits = git_commits(root, previous_tag)
        if not previous_tag:
            bump = "initial"
            next_version = current
        else:
            bump = auto_bump(commits)
            next_version = bump_version(current, bump)
    elif bump_input in {"patch", "minor", "major"}:
        commits = git_commits(root, previous_tag)
        bump = bump_input
        next_version = bump_version(current, bump)
    else:
        current_tuple = parse_semver(current)
        candidate = parse_semver(bump_input)
        if candidate < current_tuple:
            fail(f"exact version {bump_input} is older than current version {current}")
        commits = git_commits(root, previous_tag)
        bump = "exact"
        next_version = bump_input
    return current, next_version, bump, previous_tag, len(commits)


def replace_once(path: pathlib.Path, old: str, new: str, expected: int = 1) -> None:
    text = path.read_text(encoding="utf-8")
    count = text.count(old)
    if count < expected:
        fail(f"{path} expected at least {expected} occurrence(s) of {old!r}, found {count}")
    path.write_text(text.replace(old, new, expected), encoding="utf-8")


def apply_version(root: pathlib.Path, old: str, new: str) -> list[str]:
    changed: list[str] = []
    manifests = sorted((root / "crates").glob("*/Cargo.toml"))
    tauri_manifest = root / "crates/net-ui/src-tauri/Cargo.toml"
    if tauri_manifest.is_file():
        manifests.append(tauri_manifest)
    package_line = re.compile(rf'(?m)^version\s*=\s*"{re.escape(old)}"$')
    path_dep = re.compile(
        rf'(\bpath\s*=\s*"[^"]+"\s*,\s*version\s*=\s*"){re.escape(old)}(")'
    )
    for manifest in manifests:
        if not manifest.is_file():
            continue
        text = manifest.read_text(encoding="utf-8")
        updated, package_count = package_line.subn(f'version = "{new}"', text, count=1)
        if package_count == 0:
            continue
        updated = path_dep.sub(rf"\g<1>{new}\g<2>", updated)
        if updated != text:
            manifest.write_text(updated, encoding="utf-8")
            changed.append(manifest.relative_to(root).as_posix())

    for relative in LOCKFILES:
        path = root / relative
        if not path.is_file():
            continue
        text = path.read_text(encoding="utf-8")
        blocks = text.split("[[package]]")
        updated_blocks = [blocks[0]]
        changed_lock = False
        for block in blocks[1:]:
            if f'version = "{old}"' in block and "source = " not in block:
                updated, count = re.subn(
                    rf'(?m)^version\s*=\s*"{re.escape(old)}"$',
                    f'version = "{new}"',
                    block,
                    count=1,
                )
                if count:
                    block = updated
                    changed_lock = True
            updated_blocks.append(block)
        if changed_lock:
            path.write_text("[[package]]".join(updated_blocks), encoding="utf-8")
            changed.append(relative)

    for relative in VERSION_FILES:
        path = root / relative
        if not path.is_file():
            fail(f"missing version file {relative}")
        text = path.read_text(encoding="utf-8")
        if relative.endswith("package.json") or relative.endswith("tauri.conf.json"):
            updated = text.replace(f'"version": "{old}"', f'"version": "{new}"', 1)
        elif relative.endswith("Info.plist"):
            updated = text.replace(f"<string>{old}</string>", f"<string>{new}</string>")
        else:
            updated = text
        if updated == text:
            fail(f"version {old} not found in {relative}")
        path.write_text(updated, encoding="utf-8")
        changed.append(relative)
    return changed


def run_preflight(root: pathlib.Path) -> None:
    print("cut-release: running release preflight checks", file=sys.stderr)
    for command in PREFLIGHT_COMMANDS:
        print(f"cut-release: {' '.join(command)}", file=sys.stderr)
        run(command, root, check=True, capture=False)


def require_clean_main(root: pathlib.Path) -> None:
    branch = git(root, ["rev-parse", "--abbrev-ref", "HEAD"]).stdout.strip()
    if branch != "main":
        fail(f"releases must be cut from main (current branch: {branch})")
    status = git(root, ["status", "--porcelain"]).stdout.strip()
    if status:
        fail("working tree is not clean; commit or stash changes before cutting a release")


def confirm(question: str, assume_yes: bool) -> bool:
    if assume_yes or os.environ.get("QUANTLINKS_RELEASE_YES") == "1":
        return True
    if not sys.stdin.isatty():
        fail(f"{question} (non-interactive terminal; pass --yes or set QUANTLINKS_RELEASE_YES=1)")
    answer = input(f"{question} [y/N] ").strip().lower()
    return answer in {"y", "yes"}


def write_outputs(args: argparse.Namespace, values: dict[str, str]) -> None:
    if args.github_output:
        path = pathlib.Path(args.github_output)
        with path.open("a", encoding="utf-8") as handle:
            for key, value in values.items():
                handle.write(f"{key}={value}\n")
    if args.summary_output:
        path = pathlib.Path(args.summary_output)
        with path.open("a", encoding="utf-8") as handle:
            handle.write("## Cut release preview\n\n")
            handle.write("| | |\n| --- | --- |\n")
            for key, value in values.items():
                handle.write(f"| {key} | `{value}` |\n")
            handle.write("\n")


def prepare_release(
    root: pathlib.Path,
    next_version: str,
    current: str,
    previous_tag: str,
    bump: str,
    assume_yes: bool,
) -> None:
    require_clean_main(root)
    if not confirm(f"Prepare release v{next_version} from {current}?", assume_yes):
        print("cut-release: aborted", file=sys.stderr)
        raise SystemExit(1)
    changed = apply_version(root, current, next_version)
    print(f"cut-release: updated {len(changed)} versioned files", file=sys.stderr)
    print("cut-release: rebuilding localized docs site", file=sys.stderr)
    run(
        [
            "cargo",
            "run",
            "--quiet",
            "-p",
            "quantlinks-net-release",
            "--bin",
            "quantlinks-docs",
            "--",
            "build",
            "--root",
            ".",
            "--output",
            "docs/site",
            "--write",
        ],
        root,
        check=True,
        capture=False,
    )
    web_dir = root / "crates/net-ui/web"
    if not (web_dir / "node_modules").is_dir():
        fail(
            "crates/net-ui/web/node_modules is missing; run `pnpm install --frozen-lockfile` in crates/net-ui/web before cutting a release"
        )
    # The version bump changes package.json, which makes pnpm's verifyDepsBeforeRun
    # reject `pnpm run` until the installed workspace metadata is refreshed.
    print("cut-release: refreshing frontend install metadata for bumped version", file=sys.stderr)
    run(["pnpm", "install", "--frozen-lockfile"], web_dir, check=True, capture=False)
    print("cut-release: rebuilding and linting frontend bundle", file=sys.stderr)
    run(["pnpm", "run", "build"], web_dir, check=True, capture=False)
    run(["pnpm", "run", "lint"], web_dir, check=True, capture=False)
    run(["python3", "scripts/verify/check-docs-links.py"], root, check=True, capture=False)
    run(["python3", "scripts/verify/check-lockfiles.py"], root, check=True, capture=False)

    notes = root / "target/release/release-notes.md"
    notes.parent.mkdir(parents=True, exist_ok=True)
    run(
        [
            "python3",
            "scripts/release/generate-release-notes.py",
            "--tag",
            f"v{next_version}",
            "--previous-tag",
            previous_tag,
            "--allow-missing-tag",
            "--output",
            str(notes),
        ],
        root,
        check=True,
        capture=False,
    )
    git(root, ["add", "-A"], check=True, capture=False)
    status = git(root, ["status", "--porcelain"]).stdout.strip()
    if not status:
        fail("release version bump produced no changes")
    git(root, ["commit", "-s", "-m", f"chore(release): v{next_version}"], check=True, capture=False)
    git(root, ["tag", "-a", f"v{next_version}", "-m", f"quantlinks v{next_version}"], check=True, capture=False)
    print(f"cut-release: prepared v{next_version} (bump={bump}); release notes: {notes}", file=sys.stderr)


def push_release(root: pathlib.Path) -> None:
    require_clean_main(root)
    version = read_current_version(root)
    tag = f"v{version}"
    subject = git(root, ["log", "-1", "--format=%s"]).stdout.strip()
    expected = f"chore(release): {tag}"
    if subject != expected:
        fail(f"HEAD subject is {subject!r}, expected {expected!r}")
    tag_commit = git(root, ["rev-list", "-n", "1", f"refs/tags/{tag}"], check=False).stdout.strip()
    head = git(root, ["rev-parse", "HEAD"]).stdout.strip()
    if not tag_commit:
        fail(f"missing annotated release tag {tag}")
    if tag_commit != head:
        fail(f"tag {tag} points to {tag_commit}, expected HEAD {head}")
    print(f"cut-release: pushing main and {tag}", file=sys.stderr)
    git(root, ["push", "origin", "main"], check=True, capture=False)
    git(root, ["push", "origin", f"refs/tags/{tag}"], check=True, capture=False)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bump", default="auto", help="auto, patch, minor, major, or exact X.Y.Z")
    parser.add_argument("--print-version", action="store_true", help="print the current version and exit")
    parser.add_argument("--dry-run", action="store_true")
    parser.add_argument("--preflight-only", action="store_true")
    parser.add_argument("--prepare-only", action="store_true")
    parser.add_argument("--push-only", action="store_true")
    parser.add_argument("--yes", action="store_true")
    parser.add_argument("--github-output", default="")
    parser.add_argument("--summary-output", default="")
    args = parser.parse_args()

    root = repo_root()
    if args.print_version:
        print(read_current_version(root))
        return 0
    if args.preflight_only:
        run_preflight(root)
        return 0
    if args.push_only:
        push_release(root)
        return 0

    if args.dry_run:
        current, next_version, bump, previous_tag, commit_count = resolve_version(root, args.bump)
        values = {
            "current_version": current,
            "last_tag": previous_tag or "none",
            "bump": bump,
            "next_version": next_version,
            "tag": f"v{next_version}",
            "commit_count": str(commit_count),
        }
        write_outputs(args, values)
        print(
            f"cut-release: preview {previous_tag or 'initial'} / {current} -> v{next_version} "
            f"(bump={bump}, commits={commit_count})"
        )
        return 0

    require_clean_main(root)
    current, next_version, bump, previous_tag, commit_count = resolve_version(root, args.bump)
    write_outputs(
        args,
        {
            "current_version": current,
            "last_tag": previous_tag or "none",
            "bump": bump,
            "next_version": next_version,
            "tag": f"v{next_version}",
            "commit_count": str(commit_count),
        },
    )
    run_preflight(root)
    prepare_release(root, next_version, current, previous_tag, bump, args.yes)
    if not args.prepare_only and confirm("Push main and the release tag now?", args.yes):
        push_release(root)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
