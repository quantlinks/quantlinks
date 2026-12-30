#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Feature acceptance coverage gate.

Maps every shipped control-plane surface derived from source metadata to at
least one test tier with verifiable evidence: ``net-api`` action RPCs, ``netctl``
commands, UI routes, config sections, and node roles. Evidence must be a test or
verification script (not a source file) and must contain the recorded anchor so
stale or hollow mappings fail. The UI web contract is also checked so the
hand-written Playwright mock server cannot drift from the real dispatch table.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import re
import sys

ALLOWED_TIERS = {
    "live-e2e",
    "system-integration",
    "rust-integration",
    "rust-unit",
}
LIVE_TIERS = {"live-e2e", "system-integration"}
TEST_PATH_PATTERNS = (
    re.compile(r"^crates/[^/]+/tests/"),
    re.compile(r"^crates/net-ui/web/tests/"),
    re.compile(r"^scripts/verify/"),
    re.compile(r"^scripts/ci/"),
)
SECTIONS = (
    "actions",
    "ui_routes",
    "cli_commands",
    "config_sections",
    "roles",
    "services",
)
EXTRA_SERVICES = (
    "telemetry-ingest",
    "mesh-links",
    "fastpath-tun",
    "resource-transfers",
    "resolver-firewall",
    "radio-modem",
    "gateway-http3",
)


def action_rpcs(root: pathlib.Path) -> list[str]:
    text = (root / "crates/net-api/src/actions.rs").read_text(encoding="utf-8")
    return re.findall(r'rpc:\s*"([^"]+)"', text)


def cli_commands(root: pathlib.Path) -> dict[str, list[str]]:
    text = (root / "crates/netctl/src/command.rs").read_text(encoding="utf-8")
    specs: dict[str, list[str]] = {}
    for match in re.finditer(
        r'CommandSpec\s*\{\s*command:\s*"([^"]+)",\s*api_methods:\s*&\[([^\]]*)\]',
        text,
    ):
        methods = re.findall(r'"([^"]+)"', match.group(2))
        specs[match.group(1)] = methods
    return specs


def ui_routes(root: pathlib.Path) -> list[str]:
    text = (root / "crates/net-ui/web/src/views.ts").read_text(encoding="utf-8")
    surface_block = text.split("export const SURFACES", 1)[1].split("export const DOC_ANCHORS", 1)[0]
    return re.findall(r'route:\s*"([^"]+)"', surface_block)


def config_sections(root: pathlib.Path) -> list[str]:
    text = (root / "crates/net-config/src/schema.rs").read_text(encoding="utf-8")
    block = text.split("pub struct ConfigDocument {", 1)[1].split("\n}", 1)[0]
    fields = re.findall(r"^\s*pub\s+([a-z_]+):", block, flags=re.MULTILINE)
    return [field for field in fields if field != "version"]


def node_roles(root: pathlib.Path) -> list[str]:
    text = (root / "crates/node-daemon/src/role.rs").read_text(encoding="utf-8")
    key_block = text.split("pub const fn key(self) -> &'static str {", 1)[1].split("\n    }", 1)[0]
    return re.findall(r'=>\s*"([a-z-]+)"', key_block)


def services(root: pathlib.Path) -> list[str]:
    text = (root / "crates/node-daemon/src/workloads.rs").read_text(encoding="utf-8")
    workloads = re.findall(r'pub const WORKLOAD_[A-Z_]+: &str = "([^"]+)"', text)
    return sorted(set(workloads) | set(EXTRA_SERVICES))


def web_contract(root: pathlib.Path) -> tuple[set[str], set[str], set[str]]:
    api_text = (root / "crates/net-ui/web/src/api.ts").read_text(encoding="utf-8")
    dispatch_text = (root / "crates/net-ui/src/web.rs").read_text(encoding="utf-8")
    dispatch_block = dispatch_text.split("pub fn dispatch_backend_call", 1)[1].split(
        "\n}\n", 1
    )[0]
    mock_text = (root / "crates/net-ui/web/tests/server.mjs").read_text(encoding="utf-8")
    mock_api = mock_text.split("function handleApi", 1)[1].split(
        "function serveStatic", 1
    )[0]
    return (
        set(re.findall(r'call\("([^"]+)"', api_text)),
        set(re.findall(r'"([a-z_]+)"\s*=>', dispatch_block)),
        set(re.findall(r'case "([^"]+)"', mock_api)),
    )


def load_text(root: pathlib.Path, relative: object, label: str, errors: list[str]) -> str | None:
    if not isinstance(relative, str) or not relative:
        errors.append(f"{label}: evidence path must be a non-empty string")
        return None
    if relative.startswith("/") or ".." in pathlib.PurePosixPath(relative).parts:
        errors.append(f"{label}: evidence path must be repository-relative without '..': {relative}")
        return None
    path = root / relative
    if not path.is_file():
        errors.append(f"{label}: evidence file missing: {relative}")
        return None
    text = path.read_text(encoding="utf-8")
    is_test_path = any(pattern.match(relative) for pattern in TEST_PATH_PATTERNS)
    is_inline_test = relative.endswith(".rs") and "#[cfg(test)]" in text
    if not is_test_path and not is_inline_test:
        errors.append(
            f"{label}: evidence must reference a test, test script, or file with inline tests: {relative}"
        )
        return None
    if is_inline_test and not is_test_path:
        test_start = text.find("#[cfg(test)]")
        marker = text[:test_start]
        # Caller checks the needle separately; return only the inline test body
        # so source-only anchors cannot satisfy a test evidence requirement.
        if marker:
            return text[test_start:]
    return text


def check_evidence_list(
    root: pathlib.Path,
    entry: dict,
    key: str,
    label: str,
    errors: list[str],
) -> list[dict]:
    items = entry.get(key)
    if not isinstance(items, list) or not items:
        errors.append(f"{label}: {key} must be a non-empty list")
        return []
    checked: list[dict] = []
    for index, item in enumerate(items):
        item_label = f"{label}.{key}[{index}]"
        if not isinstance(item, dict):
            errors.append(f"{item_label}: must be an object with path and contains")
            continue
        text = load_text(root, item.get("path"), item_label, errors)
        needle = item.get("contains")
        if not isinstance(needle, str) or not needle.strip():
            errors.append(f"{item_label}: contains must be a non-empty string")
            continue
        if text is not None and needle not in text:
            errors.append(f"{item_label}: {item['path']} does not contain {needle!r}")
        checked.append({"path": item.get("path"), "contains": needle})
    return checked


def check_section(
    root: pathlib.Path,
    name: str,
    expected: list[str],
    manifest: dict,
    errors: list[str],
    *,
    require_live: bool,
) -> dict:
    entries = manifest.get(name)
    if not isinstance(entries, dict):
        errors.append(f"{name} must be an object")
        return {}
    expected_set = set(expected)
    entry_set = set(entries)
    for item in sorted(expected_set - entry_set):
        errors.append(f"{name}: missing coverage entry for {item}")
    for item in sorted(entry_set - expected_set):
        errors.append(f"{name}: unknown coverage entry {item}")

    report_entries: dict[str, dict] = {}
    for item in sorted(expected_set & entry_set):
        label = f"{name}.{item}"
        entry = entries[item]
        if not isinstance(entry, dict):
            errors.append(f"{label}: entry must be an object")
            continue
        tiers = entry.get("tiers")
        if not isinstance(tiers, list) or not tiers:
            errors.append(f"{label}: tiers must be a non-empty list")
            tiers = []
        unknown_tiers = [tier for tier in tiers if tier not in ALLOWED_TIERS]
        if unknown_tiers:
            errors.append(f"{label}: unknown tiers {unknown_tiers}")
        evidence = check_evidence_list(root, entry, "evidence", label, errors)
        negative = check_evidence_list(root, entry, "negative", label, errors)
        gap = entry.get("gap")
        if gap is not None and (not isinstance(gap, str) or not gap.strip()):
            errors.append(f"{label}: gap must be a non-empty string when present")
            gap = None
        if require_live and tiers and not any(tier in LIVE_TIERS for tier in tiers) and gap is None:
            errors.append(f"{label}: requires live-e2e/system-integration coverage or a tracked gap")
        report_entries[item] = {
            "tiers": tiers,
            "evidence": evidence,
            "negative": negative,
            "gap": gap,
        }
    return report_entries


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--report",
        default="target/feature-coverage-report.json",
        help="Path for the machine-readable coverage report (repository-relative or absolute).",
    )
    args = parser.parse_args()
    root = pathlib.Path(__file__).resolve().parents[2]
    manifest_path = root / "scripts/verify/feature-coverage.json"
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"feature-coverage: cannot read {manifest_path}: {error}", file=sys.stderr)
        return 1

    if manifest.get("schema_version") != 2:
        print("feature-coverage: schema_version must be 2", file=sys.stderr)
        return 1

    errors: list[str] = []
    actions = action_rpcs(root)
    if not actions:
        print("feature-coverage: no action RPCs found in net-api", file=sys.stderr)
        return 1
    commands = cli_commands(root)
    if not commands:
        print("feature-coverage: no CLI command specs found in netctl", file=sys.stderr)
        return 1
    routes = ui_routes(root)
    if not routes:
        print("feature-coverage: no UI routes found in net-ui", file=sys.stderr)
        return 1
    sections = config_sections(root)
    if not sections:
        print("feature-coverage: no config sections found in net-config", file=sys.stderr)
        return 1
    roles = node_roles(root)
    if not roles:
        print("feature-coverage: no node roles found in node-daemon", file=sys.stderr)
        return 1
    service_names = services(root)
    if not service_names:
        print("feature-coverage: no services found in node-daemon", file=sys.stderr)
        return 1

    action_set = set(actions)
    for command, methods in sorted(commands.items()):
        for method in methods:
            if method not in action_set:
                errors.append(f"cli_commands.{command}: references unknown action {method}")

    report = {
        "schema_version": 2,
        "actions": check_section(root, "actions", actions, manifest, errors, require_live=True),
        "ui_routes": check_section(
            root, "ui_routes", routes, manifest, errors, require_live=True
        ),
        "cli_commands": check_section(
            root,
            "cli_commands",
            sorted(commands),
            manifest,
            errors,
            require_live=True,
        ),
        "config_sections": check_section(
            root, "config_sections", sections, manifest, errors, require_live=False
        ),
        "roles": check_section(root, "roles", roles, manifest, errors, require_live=False),
        "services": check_section(
            root, "services", service_names, manifest, errors, require_live=False
        ),
    }

    api_methods, dispatch_methods, mock_methods = web_contract(root)
    allowed_web_only = manifest.get("allowed_web_only_methods", [])
    if not isinstance(allowed_web_only, list) or not all(
        isinstance(item, str) for item in allowed_web_only
    ):
        errors.append("allowed_web_only_methods must be a list of strings")
        allowed_web_only = []
    for method in sorted(api_methods - mock_methods):
        errors.append(f"web contract: frontend calls /api/{method} but mock server.mjs lacks it")
    for method in sorted(mock_methods - api_methods):
        errors.append(f"web contract: mock server.mjs handles /api/{method} but frontend never calls it")
    for method in sorted(api_methods - dispatch_methods):
        errors.append(f"web contract: frontend calls /api/{method} but real dispatch lacks it")
    for method in sorted(dispatch_methods - api_methods - set(allowed_web_only)):
        errors.append(f"web contract: real dispatch has unexpected web-only method {method}")
    report["web_contract"] = {
        "frontend_methods": sorted(api_methods),
        "dispatch_methods": sorted(dispatch_methods),
        "mock_methods": sorted(mock_methods),
        "allowed_web_only_methods": sorted(allowed_web_only),
    }

    report_path = pathlib.Path(args.report)
    if not report_path.is_absolute():
        report_path = root / report_path
    report_path.parent.mkdir(parents=True, exist_ok=True)
    report["errors"] = errors
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    if errors:
        for error in errors:
            print(f"feature-coverage: {error}", file=sys.stderr)
        return 1

    tier_counts = dict.fromkeys(sorted(ALLOWED_TIERS), 0)
    gaps: list[tuple[str, str]] = []
    for rpc, entry in report["actions"].items():
        for tier in entry["tiers"]:
            if tier in tier_counts:
                tier_counts[tier] += 1
        if entry["gap"] is not None:
            gaps.append((rpc, entry["gap"]))
    for section in ("ui_routes", "cli_commands", "config_sections", "roles", "services"):
        for entry in report[section].values():
            for tier in entry["tiers"]:
                if tier in tier_counts:
                    tier_counts[tier] += 1
    print(
        "feature-coverage: "
        f"{len(actions)} actions, {len(commands)} CLI commands, {len(routes)} UI routes, "
        f"{len(sections)} config sections, {len(roles)} roles, {len(service_names)} services mapped; "
        + ", ".join(f"{tier}={tier_counts[tier]}" for tier in sorted(tier_counts))
        + f"; report={report_path.relative_to(root) if report_path.is_relative_to(root) else report_path}"
    )
    for rpc, reason in gaps:
        print(f"feature-coverage: tracked gap {rpc}: {reason}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
