#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Preflight checks for GitHub Actions workflows and release prerequisites.

This catches scheduled-only failures such as missing frontend artifacts and
broken local script references before they reach a scheduled run.
"""

import json
import os
import pathlib
import re
import sys


def job_blocks(text: str) -> dict[str, str]:
    jobs: dict[str, str] = {}
    in_jobs = False
    current: str | None = None
    lines: list[str] = []
    for line in text.splitlines():
        if line.strip() == "jobs:" and not line.startswith(" "):
            in_jobs = True
            continue
        if not in_jobs:
            continue
        match = re.match(r"^  ([A-Za-z0-9_-]+):\s*$", line)
        if match:
            if current is not None:
                jobs[current] = "\n".join(lines)
            current = match.group(1)
            lines = []
        elif current is not None:
            lines.append(line)
    if current is not None:
        jobs[current] = "\n".join(lines)
    return jobs


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    workflow_dir = root / ".github/workflows"
    errors: list[str] = []
    workflows = sorted(workflow_dir.glob("*.yml"))
    if not workflows:
        errors.append("no workflow files found")

    for path in workflows:
        text = path.read_text(encoding="utf-8")
        for match in re.finditer(r"\./(scripts/[A-Za-z0-9_./-]+\.(?:sh|py))", text):
            relative = match.group(1)
            script = root / relative
            if not script.is_file():
                errors.append(f"{path.name}: referenced script missing: {relative}")
            elif relative.endswith(".sh") and not os.access(script, os.X_OK):
                errors.append(f"{path.name}: referenced shell script is not executable: {relative}")
        for match in re.finditer(r"^\s*-?\s*uses:\s*([^\s#]+)", text, re.MULTILINE):
            action = match.group(1)
            if action.startswith("./") or action.startswith("docker://"):
                continue
            if not re.search(r"@[0-9a-f]{40}$", action):
                errors.append(f"{path.name}: action is not pinned to a full commit SHA: {action}")
        for forbidden in re.finditer(r"(?<![\w-])npm\s+(?:ci|install|run|test)\b|(?<![\w-])npx\s", text):
            errors.append(f"{path.name}: npm commands are forbidden after pnpm migration: {forbidden.group(0).strip()}")
        if "check-osv.sh" in text and "install-osv-scanner.sh" not in text:
            errors.append(f"{path.name}: OSV scans must install via scripts/verify/install-osv-scanner.sh")
        if "actions/setup-node@" in text:
            if "pnpm/action-setup@" not in text:
                errors.append(f"{path.name}: workflows using setup-node must install pnpm via pnpm/action-setup")
            if text.count("actions/setup-node@") != text.count("pnpm/action-setup@"):
                errors.append(f"{path.name}: every setup-node step must have a matching pnpm/action-setup step")
            if "cache: pnpm" not in text:
                errors.append(f"{path.name}: setup-node cache must be pnpm")
            if "crates/net-ui/web/pnpm-lock.yaml" not in text:
                errors.append(f"{path.name}: setup-node cache path must reference crates/net-ui/web/pnpm-lock.yaml")
            if "pnpm install --frozen-lockfile" not in text:
                errors.append(f"{path.name}: frontend installs must use pnpm install --frozen-lockfile")

    continuous = workflow_dir / "continuous-verification.yml"
    if not continuous.is_file():
        errors.append("missing continuous-verification.yml")
    else:
        jobs = job_blocks(continuous.read_text(encoding="utf-8"))
        reproducible = jobs.get("reproducible", "")
        if "verify-reproducible.sh" not in reproducible:
            errors.append("continuous-verification reproducible job does not run verify-reproducible.sh")
        if "actions/setup-node@" not in reproducible:
            errors.append("continuous-verification reproducible job must install Node for the embedded frontend")
        if (
            "crates/net-ui/web" not in reproducible
            or "pnpm run build" not in reproducible
            or "pnpm run lint" not in reproducible
            or "pnpm run typecheck" not in reproducible
        ):
            errors.append(
                "continuous-verification reproducible job must build, lint, and typecheck crates/net-ui/web bundle"
            )
        if "pnpm install --frozen-lockfile" not in reproducible:
            errors.append("continuous-verification reproducible job must install with pnpm --frozen-lockfile")
        if "libwebkit2gtk-4.1-dev" not in reproducible or "libgtk-3-dev" not in reproducible:
            errors.append(
                "continuous-verification reproducible job must install Linux Tauri dependencies for desktop reproducibility"
            )
        if reproducible.find("pnpm run build") > reproducible.find("verify-reproducible.sh"):
            errors.append("continuous-verification reproducible job must build frontend before verify-reproducible.sh")
        long_fuzz = jobs.get("long-fuzz", "")
        if "fuzz-long.sh" not in long_fuzz:
            errors.append("continuous-verification long-fuzz job must run fuzz-long.sh")
        for artifact in ("fuzz/corpus", "fuzz/artifacts"):
            if artifact not in long_fuzz:
                errors.append(f"continuous-verification long-fuzz job must retain {artifact}")
        coverage = jobs.get("coverage", "")
        if "scripts/verify/coverage.sh" not in coverage:
            errors.append("continuous-verification coverage job must run scripts/verify/coverage.sh")
        if "target/coverage" not in coverage or "upload-artifact@" not in coverage:
            errors.append("continuous-verification coverage job must upload target/coverage")
        if "cargo-llvm-cov" not in coverage or "cargo-nextest" not in coverage:
            errors.append("continuous-verification coverage job must install cargo-llvm-cov and cargo-nextest")

    ci = workflow_dir / "ci.yml"
    if not ci.is_file():
        errors.append("missing ci.yml")
    else:
        jobs = job_blocks(ci.read_text(encoding="utf-8"))
        ui = jobs.get("ui", "")
        if "pnpm run test:docs" not in ui:
            errors.append("ci.yml ui job must run the docs-site Playwright smoke (pnpm run test:docs)")
        if not any(line.strip() == "run: pnpm run test" for line in ui.splitlines()):
            errors.append("ci.yml ui job must run the Playwright UI test suite (pnpm run test)")
        semgrep = jobs.get("semgrep", "")
        if "--require-hashes" not in semgrep or ".github/requirements/semgrep.txt" not in semgrep:
            errors.append("ci.yml semgrep job must install from the hash-pinned requirements file")
        if "semgrep==" in semgrep:
            errors.append("ci.yml semgrep job must not install semgrep directly from a version pin")
        license_job = jobs.get("license", "")
        if "--require-hashes" not in license_job or ".github/requirements/reuse.txt" not in license_job:
            errors.append("ci.yml license job must install from the hash-pinned requirements file")
        if "reuse==" in license_job:
            errors.append("ci.yml license job must not install reuse directly from a version pin")
        if "license" not in jobs.get("ci-required", ""):
            errors.append("ci-required must depend on the license job")
        changes = jobs.get("changes", "")
        if "rm -rf scripts/ci" not in changes or (
            'git archive "$PR_BASE" scripts/ci | tar -x -C .' not in changes
        ):
            errors.append(
                "ci.yml changes job must replace the whole scripts/ci directory from PR_BASE before running Python"
            )
        if "git show \"$PR_BASE:scripts/ci/" in changes:
            errors.append(
                "ci.yml changes job must not restore only selected scripts/ci files from PR_BASE"
            )
        if "python3 -I -m unittest discover -s scripts/ci -p 'test_*.py'" not in changes:
            errors.append(
                "ci.yml changes job must run affected-CI tests in isolated Python mode"
            )
        if "python3 -I scripts/ci/affected.py" not in changes:
            errors.append(
                "ci.yml changes job must run the trusted affected-CI selector in isolated Python mode"
            )
        if "python3 scripts/ci/affected.py" in changes or "$RUNNER_TEMP/affected.py" in changes:
            errors.append(
                "ci.yml changes job must run only the trusted isolated scripts/ci/affected.py"
            )
        integration = jobs.get("system-integration", "")
        if "scripts/verify/system-integration.sh" not in integration:
            errors.append("ci.yml system-integration job must run scripts/verify/system-integration.sh")
        if "target/system-integration-artifacts" not in integration:
            errors.append("ci.yml system-integration job must upload system integration artifacts")
        if "SYSTEM_SKIP_UI" in integration:
            errors.append("ci.yml system-integration job must run the full UI-enabled harness, not skip UI")
        frontend_build = jobs.get("frontend-build", "")
        if (
            "frontend-dist" not in frontend_build
            or "pnpm run build" not in frontend_build
            or "pnpm run typecheck" not in frontend_build
            or "pnpm run lint" not in frontend_build
        ):
            errors.append(
                "ci.yml frontend-build job must build, lint, typecheck, and upload the shared frontend bundle"
            )
        if "pnpm install --frozen-lockfile" not in frontend_build:
            errors.append("ci.yml frontend-build job must install with pnpm --frozen-lockfile")
        for consumer_name, consumer in (("ui", ui), ("live-e2e", jobs.get("live-e2e", "")), ("system-integration", integration)):
            if "download-artifact@" not in consumer or "frontend-dist" not in consumer:
                errors.append(f"ci.yml {consumer_name} job must consume the shared frontend-dist artifact")
        live_e2e = jobs.get("live-e2e", "")
        if "scripts/release/live-e2e.sh" not in live_e2e:
            errors.append("ci.yml live-e2e job must run scripts/release/live-e2e.sh")
        if "live-e2e" not in jobs.get("ci-required", ""):
            errors.append("ci-required must depend on the live-e2e job")
        ci_required = jobs.get("ci-required", "")
        if "frontend-build" not in ci_required:
            errors.append("ci-required must depend on the frontend-build job")
        if "QUANTLINKS_DESKTOP_BIN" not in (jobs.get("desktop", "") + integration):
            errors.append("ci.yml must run desktop --diagnostics-smoke with QUANTLINKS_DESKTOP_BIN")
        if "feature-coverage-report.json" not in jobs.get("verification", ""):
            errors.append("ci.yml verification job must upload feature-coverage-report.json")
        package_json_path = root / "crates/net-ui/web/package.json"
        package_json = package_json_path.read_text(encoding="utf-8")
        if "playwright.docs.config.ts" not in package_json:
            errors.append("net-ui package.json must expose the docs-site Playwright script")
        package_manifest = json.loads(package_json)
        if not str(package_manifest.get("packageManager", "")).startswith("pnpm@"):
            errors.append("net-ui package.json must pin packageManager to pnpm")
        if "lint" not in package_manifest.get("scripts", {}):
            errors.append("net-ui package.json must expose a lint script")
        if not (root / "crates/net-ui/web/pnpm-lock.yaml").is_file():
            errors.append("missing crates/net-ui/web/pnpm-lock.yaml")
        if (root / "crates/net-ui/web/package-lock.json").exists():
            errors.append("legacy crates/net-ui/web/package-lock.json must be removed")
        if not (root / "crates/net-ui/web/.oxlintrc.json").is_file():
            errors.append("missing crates/net-ui/web/.oxlintrc.json for strict lint checks")
        scheduled_jobs = job_blocks(
            continuous.read_text(encoding="utf-8")
        ) if continuous.is_file() else {}
        scheduled_integration = scheduled_jobs.get("system-integration", "")
        for os_name in ("ubuntu-latest", "macos-15-intel", "windows-latest"):
            if os_name not in scheduled_integration:
                errors.append(
                    f"continuous-verification system-integration matrix missing {os_name}"
                )
        if "system-integration.sh" not in scheduled_integration:
            errors.append(
                "continuous-verification system-integration job must run system-integration.sh"
            )

    build_binaries = workflow_dir / "build-binaries.yml"
    if not build_binaries.is_file():
        errors.append("missing build-binaries.yml")
    else:
        text = build_binaries.read_text(encoding="utf-8")
        for needle in [
            "workflow_dispatch:",
            "packaging/linux/build-release.sh",
            "packaging/macos/build-universal.sh",
            "packaging/windows/build-release.ps1",
            "scripts/release/smoke-package.sh",
            "quantlinks-netd",
            "test-build-",
        ]:
            if needle not in text:
                errors.append(f"build-binaries.yml missing required build/test step: {needle}")
        for forbidden in [
            "gh release",
            "git push",
            "git tag",
            "prepare-release:",
            "attach-release-assets:",
            "contents: write",
        ]:
            if forbidden in text:
                errors.append(f"build-binaries.yml must not publish or cut a release: {forbidden}")

    cut_release = workflow_dir / "cut-release.yml"
    if not cut_release.is_file():
        errors.append("missing Cut release workflow .github/workflows/cut-release.yml")
    else:
        text = cut_release.read_text(encoding="utf-8")
        for needle in [
            "workflow_dispatch:",
            "if: github.ref == 'refs/heads/main'",
            "environment: release-cut",
            "RELEASE_CUT_TOKEN",
            "scripts/release/cut-release.py",
            "--dry-run",
            "--prepare-only",
            "--push-only",
        ]:
            if needle not in text:
                errors.append(f"cut-release.yml missing required setting/step: {needle}")
    release = workflow_dir / "release.yml"
    if not release.is_file():
        errors.append("missing release.yml")
    else:
        text = release.read_text(encoding="utf-8")
        for needle in [
            "authorize-release:",
            "prepare-release:",
            "attach-release-assets:",
            "scripts/release/cut-release.py --print-version",
            "scripts/release/generate-release-notes.py",
            "gh release create",
            "--draft",
            "gh release upload",
            "--upload-list",
            "release-upload-files.txt",
            "isDraft",
        ]:
            if needle not in text:
                errors.append(f"release.yml missing draft-release safeguard: {needle}")
        if "find release -type f" in text:
            errors.append("release.yml must not upload the flattened evidence tree")
        if 'gh release create "$GITHUB_REF_NAME"' in text:
            errors.append("release.yml must not publish directly; create a draft release for review")
        if "DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends /dist/quantlinks_*.deb" not in text:
            errors.append("release.yml Linux smoke container must resolve and install package runtime dependencies")
        if "./scripts/verify/release-guard.sh" not in text:
            errors.append("release.yml guard job must run ./scripts/verify/release-guard.sh")
        cut_release_py = (root / "scripts/release/cut-release.py").read_text(encoding="utf-8")
        if "scripts/verify/release-guard.sh" not in cut_release_py:
            errors.append("cut-release.py preflight must run scripts/verify/release-guard.sh")

    publish = workflow_dir / "publish.yml"
    if not publish.is_file():
        errors.append("missing publish.yml")
    else:
        text = publish.read_text(encoding="utf-8")
        for needle in [
            "release:",
            "types: [published]",
            "environment: crates.io",
            "id-token: write",
            "rust-lang/crates-io-auth-action@",
            "scripts/release/publish-crates.py",
            "--verify-isolated",
            "cargo publish --dry-run --locked -p quantlinks-net-crypto",
            "CARGO_REGISTRY_TOKEN",
        ]:
            if needle not in text:
                errors.append(f"publish.yml missing required setting/step: {needle}")
        if "workflow_dispatch:" in text:
            errors.append("publish.yml must only run from release tags, not workflow_dispatch")

    pages = workflow_dir / "pages.yml"
    if not pages.is_file():
        errors.append("missing GitHub Pages workflow .github/workflows/pages.yml")
    else:
        text = pages.read_text(encoding="utf-8")
        for needle in [
            "push:",
            "branches: [main]",
            "workflow_dispatch:",
            "actions/configure-pages@",
            "actions/upload-pages-artifact@",
            "actions/deploy-pages@",
            "docs/site",
            "github-pages",
        ]:
            if needle not in text:
                errors.append(f"pages.yml missing required setting/action: {needle}")
        jobs = job_blocks(text)
        build = jobs.get("build", "")
        deploy = jobs.get("deploy", "")
        if "contents: read" not in build:
            errors.append("pages.yml build job must grant contents: read")
        if "actions/configure-pages@" in build and not re.search(
            r"^\s+pages:\s*(?:read|write)\s*$", build, re.MULTILINE
        ):
            errors.append(
                "pages.yml build job must grant pages: read for actions/configure-pages"
            )
        if "id-token: write" in build:
            errors.append("pages.yml id-token: write must remain limited to the deploy job")
        if not re.search(r"^\s+pages:\s*write\s*$", deploy, re.MULTILINE):
            errors.append("pages.yml deploy job must grant pages: write")
        if not re.search(r"^\s+id-token:\s*write\s*$", deploy, re.MULTILINE):
            errors.append("pages.yml deploy job must grant id-token: write")

    repro_script = (root / "scripts/release/verify-reproducible.sh").read_text(encoding="utf-8")
    if "crates/net-ui/web/dist/index.html" not in repro_script:
        errors.append("verify-reproducible.sh must fail fast with a clear missing frontend bundle error")

    fuzz_smoke = (root / "scripts/verify/fuzz-smoke.sh").read_text(encoding="utf-8")
    if "cargo check --locked --release --manifest-path fuzz/Cargo.toml --bins" not in fuzz_smoke:
        errors.append("fuzz-smoke.sh must include release-profile fuzz bin compilation check")
    dev_script = (root / "scripts/dev.sh").read_text(encoding="utf-8")
    if "--dev-gates" not in dev_script:
        errors.append("scripts/dev.sh debug runs must open development gates with --dev-gates")
    ci_jobs = job_blocks(ci.read_text(encoding="utf-8"))
    if "rust-lint" not in ci_jobs.get("ci-required", ""):
        errors.append("ci-required must depend on the rust-lint job")
    if "release-guard" not in ci_jobs.get("ci-required", ""):
        errors.append("ci-required must depend on the release-guard job")
    if "./scripts/verify/release-guard.sh" not in ci_jobs.get("release-guard", ""):
        errors.append("ci.yml release-guard job must run ./scripts/verify/release-guard.sh")

    scorecard = workflow_dir / "scorecard.yml"
    if not scorecard.is_file():
        errors.append("missing scorecard.yml")
    else:
        text = scorecard.read_text(encoding="utf-8")
        for needle in [
            "ossf/scorecard-action@",
            "scripts/ci/filter-scorecard-sarif.py",
            "github/codeql-action/upload-sarif@",
            "publish_results: false",
            "schedule:",
            "workflow_dispatch:",
        ]:
            if needle not in text:
                errors.append(f"scorecard.yml missing required setting/step: {needle}")
        if "pull_request:" in text:
            errors.append("scorecard.yml must not run on pull_request")
        analysis = job_blocks(text).get("analysis", "")
        if 'filter-scorecard-sarif.py results.sarif --output "$RUNNER_TEMP/filtered.sarif"' not in analysis:
            errors.append(
                "scorecard.yml must write the filtered SARIF to a fresh $RUNNER_TEMP/filtered.sarif"
            )
        if "sarif_file: ${{ runner.temp }}/filtered.sarif" not in analysis:
            errors.append("scorecard.yml must upload the filtered SARIF to code scanning")
        if "path: ${{ runner.temp }}/filtered.sarif" not in analysis:
            errors.append("scorecard.yml must retain the filtered SARIF artifact")

    if errors:
        for error in errors:
            print(f"workflow-preflight: {error}", file=sys.stderr)
        return 1
    print(f"workflow-preflight: validated {len(workflows)} workflows and release prerequisites")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
