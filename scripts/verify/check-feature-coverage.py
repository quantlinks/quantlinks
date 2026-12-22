#!/usr/bin/env python3
"""Feature acceptance coverage gate.

Every control-plane action in ``net-api`` must be registered here with at
least one test tier and an existing evidence file. The gate catches new or
removed RPCs drifting from the acceptance matrix and prints tracked gaps that
still depend on unit/Rust-only coverage.
"""

from __future__ import annotations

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


def action_rpcs(root: pathlib.Path) -> list[str]:
    text = (root / "crates/net-api/src/actions.rs").read_text(encoding="utf-8")
    return re.findall(r'rpc:\s*"([^"]+)"', text)


def main() -> int:
    root = pathlib.Path(__file__).resolve().parents[2]
    manifest_path = root / "scripts/verify/feature-coverage.json"
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"feature-coverage: cannot read {manifest_path}: {error}", file=sys.stderr)
        return 1

    if manifest.get("schema_version") != 1:
        print("feature-coverage: schema_version must be 1", file=sys.stderr)
        return 1
    actions = manifest.get("actions")
    if not isinstance(actions, dict):
        print("feature-coverage: actions must be an object", file=sys.stderr)
        return 1

    rpcs = action_rpcs(root)
    if not rpcs:
        print("feature-coverage: no action RPCs found in net-api", file=sys.stderr)
        return 1
    rpc_set = set(rpcs)
    manifest_set = set(actions)
    errors: list[str] = []
    for rpc in sorted(rpc_set - manifest_set):
        errors.append(f"action {rpc} is missing from feature-coverage.json")
    for rpc in sorted(manifest_set - rpc_set):
        errors.append(f"feature-coverage.json lists unknown action {rpc}")

    tier_counts = dict.fromkeys(sorted(ALLOWED_TIERS), 0)
    gaps: list[tuple[str, str]] = []
    non_live: list[str] = []
    for rpc in sorted(rpc_set & manifest_set):
        entry = actions[rpc]
        if not isinstance(entry, dict):
            errors.append(f"{rpc}: entry must be an object")
            continue
        tiers = entry.get("tiers")
        if not isinstance(tiers, list) or not tiers:
            errors.append(f"{rpc}: tiers must be a non-empty list")
            tiers = []
        unknown_tiers = [tier for tier in tiers if tier not in ALLOWED_TIERS]
        if unknown_tiers:
            errors.append(f"{rpc}: unknown tiers {unknown_tiers}")
        for tier in tiers:
            if tier in tier_counts:
                tier_counts[tier] += 1
        if tiers and not any(tier in LIVE_TIERS for tier in tiers):
            non_live.append(rpc)
        evidence = entry.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            errors.append(f"{rpc}: evidence must be a non-empty list")
        else:
            for relative in evidence:
                if not isinstance(relative, str) or not (root / relative).is_file():
                    errors.append(f"{rpc}: evidence file missing: {relative}")
        gap = entry.get("gap")
        if gap is not None:
            if not isinstance(gap, str) or not gap.strip():
                errors.append(f"{rpc}: gap must be a non-empty string when present")
            else:
                gaps.append((rpc, gap))

    if errors:
        for error in errors:
            print(f"feature-coverage: {error}", file=sys.stderr)
        return 1

    print(
        "feature-coverage: "
        f"{len(rpcs)} actions mapped; "
        + ", ".join(f"{tier}={tier_counts[tier]}" for tier in sorted(tier_counts))
    )
    if non_live:
        print(
            "feature-coverage: no live tier yet: " + ", ".join(non_live),
            file=sys.stderr,
        )
    for rpc, reason in gaps:
        print(f"feature-coverage: tracked gap {rpc}: {reason}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
