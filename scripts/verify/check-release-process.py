#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Self-tests for release cutting, version bumping, notes, and workflows."""

import argparse
import importlib.util
import pathlib
import sys
import tempfile


def load_module(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def require(condition: bool, message: str) -> None:
    if not condition:
        print(f"release-process: {message}", file=sys.stderr)
        raise SystemExit(1)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default="")
    args = parser.parse_args()
    root = pathlib.Path(args.root).resolve() if args.root else pathlib.Path(__file__).resolve().parents[2]
    cut = load_module("quantlinks_cut_release", root / "scripts/release/cut-release.py")
    notes_module = load_module("quantlinks_release_notes", root / "scripts/release/generate-release-notes.py")
    publish = load_module("quantlinks_publish_crates", root / "scripts/release/publish-crates.py")

    require(
        publish.is_transient_failure(
            "error: failed to publish x\nstatus 429 Too Many Requests: rate limit"
        ),
        "publish-crates must retry rate-limit failures",
    )
    require(
        not publish.is_transient_failure(
            "error[E0433]: cannot find `select` in `tokio`\n"
            "could not find `select` in `tokio`\n"
            "error: could not compile `quantlinks-net-fastpath` (lib)\n"
            "error: failed to verify package tarball"
        ),
        "publish-crates must not retry compile or package-verification failures",
    )

    fixture_metadata = {
        "packages": [
            {"name": "private", "publish": [], "dependencies": []},
            {"name": "public", "publish": None, "dependencies": [
                {"name": "private", "path": "x", "req": "^1", "kind": None},
                {"name": "private", "path": "x", "req": "*", "kind": "dev"},
                {"name": "other", "path": "y", "req": "*", "kind": None},
            ]},
        ]
    }
    require(len(publish.unpublishable_dependencies(fixture_metadata)) == 2,
            "publish-crates must reject unpublishable dependencies")

    require(cut.parse_semver("0.1.0") == (0, 1, 0), "semver parse failed")
    require(cut.bump_version("0.1.0", "patch") == "0.1.1", "patch bump failed")
    require(cut.bump_version("0.1.0", "minor") == "0.2.0", "minor bump failed")
    require(cut.bump_version("0.1.0", "major") == "1.0.0", "major bump failed")
    require(cut.bump_version("0.1.0", "0.2.3") == "0.2.3", "exact bump failed")
    require(cut.auto_bump([("fix: repair thing", "")]) == "patch", "fix auto bump failed")
    require(cut.auto_bump([("feat(core): add feature", "")]) == "minor", "feat auto bump failed")
    require(cut.auto_bump([("feat!: breaking change", "")]) == "major", "breaking auto bump failed")
    require(cut.auto_bump([("Implement Phase 1", "")]) == "patch", "default auto bump failed")

    with tempfile.TemporaryDirectory(prefix="quantlinks-release-process-") as temp:
        fixture = pathlib.Path(temp)
        (fixture / "crates/foo").mkdir(parents=True)
        (fixture / "crates/net-ui/web").mkdir(parents=True)
        (fixture / "crates/net-ui/src-tauri").mkdir(parents=True)
        (fixture / "packaging/macos").mkdir(parents=True)
        (fixture / "crates/foo/Cargo.toml").write_text(
            '[package]\nname = "foo"\nversion = "0.1.0"\n[dependencies]\nbar = { path = "../bar", version = "0.1.0" }\n',
            encoding="utf-8",
        )
        (fixture / "crates/net-ui/src-tauri/Cargo.toml").write_text(
            '[package]\nname = "desktop"\nversion = "0.1.0"\n', encoding="utf-8"
        )
        (fixture / "crates/net-ui/src-tauri/Info.plist").write_text(
            "<string>0.1.0</string><string>0.1.0</string>", encoding="utf-8"
        )
        (fixture / "crates/net-ui/src-tauri/tauri.conf.json").write_text(
            '{"version": "0.1.0"}', encoding="utf-8"
        )
        (fixture / "crates/net-ui/web/package.json").write_text(
            '{\n  "version": "0.1.0"\n}\n', encoding="utf-8"
        )
        (fixture / "packaging/macos/Info.plist").write_text(
            "<string>0.1.0</string><string>0.1.0</string>", encoding="utf-8"
        )
        (fixture / "Cargo.lock").write_text(
            'version = 4\n\n[[package]]\nname = "foo"\nversion = "0.1.0"\n\n[[package]]\nname = "dep"\nversion = "0.1.0"\nsource = "registry+https://github.com/rust-lang/crates.io-index"\n',
            encoding="utf-8",
        )
        changed = cut.apply_version(fixture, "0.1.0", "0.2.0")
        require(len(changed) >= 7, "version update changed too few files")
        require('version = "0.2.0"' in (fixture / "crates/foo/Cargo.toml").read_text(encoding="utf-8"),
                "crate manifest version not updated")
        require('path = "../bar", version = "0.2.0"' in (fixture / "crates/foo/Cargo.toml").read_text(encoding="utf-8"),
                "path dependency version not updated")
        lock_text = (fixture / "Cargo.lock").read_text(encoding="utf-8")
        require('name = "foo"\nversion = "0.2.0"' in lock_text, "local lock package not updated")
        require('name = "dep"\nversion = "0.1.0"' in lock_text, "external lock package was modified")

    groups = notes_module.group_commits(
        [
            ("a1", "feat: add thing", ""),
            ("b2", "fix: repair thing", ""),
            ("c3", "chore: tidy", ""),
            ("d4", "feat!: break api", ""),
            ("e5", "fix(security): reject replayed tokens", ""),
            ("f6", "fix: patch parser CVE-2026-12345", ""),
            ("g7", "fix: bound queue", "Security-Impact: high"),
        ]
    )
    require(len(groups["Features"]) == 1 and len(groups["Fixes"]) == 1, "release notes grouping failed")
    require(len(groups["Breaking Changes"]) == 1 and len(groups["Other Changes"]) == 1, "release notes categories failed")
    require(len(groups["Security Fixes"]) == 3, "release notes security grouping failed")
    rendered = notes_module.render_notes("v9.9.9", "v9.9.8", groups)
    require("### Security Fixes" in rendered, "rendered notes missing security section")
    require("CVE-2026-12345" in rendered, "rendered notes missing security advisory reference")

    cut_source = (root / "scripts/release/cut-release.py").read_text(encoding="utf-8")
    require(
        '["python3", "scripts/release/publish-crates.py", "--verify-isolated"]'
        in cut_source,
        "cut-release preflight must verify publishable crates build independently",
    )
    install_step = '["pnpm", "install", "--frozen-lockfile"]'
    build_step = '["pnpm", "run", "build"]'
    lint_step = '["pnpm", "run", "lint"]'
    require(
        install_step in cut_source and build_step in cut_source and lint_step in cut_source
        and cut_source.index(install_step) < cut_source.index(build_step) < cut_source.index(lint_step),
        "cut-release must refresh pnpm install metadata and regenerate frontend content before linting",
    )
    cut_workflow = (root / ".github/workflows/cut-release.yml").read_text(encoding="utf-8")
    for needle in [
        "workflow_dispatch:",
        "environment: release-cut",
        "RELEASE_CUT_TOKEN",
        "scripts/release/cut-release.py",
        "--prepare-only",
        "--push-only",
        "--dry-run",
    ]:
        require(needle in cut_workflow, f"cut-release.yml missing {needle}")
    release_workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
    for needle in [
        "authorize-release:",
        "prepare-release:",
        "attach-release-assets:",
        "--draft",
        "gh release upload",
        "isDraft",
        "scripts/release/generate-release-notes.py",
    ]:
        require(needle in release_workflow, f"release.yml missing {needle}")
    print("release-process: version bump, notes grouping, cut-release, and draft release checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
