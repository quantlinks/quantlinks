#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Remove Scorecard checks that are tracked outside the Scorecard workflow.

Checks such as Branch-Protection and Code-Review are repository/process
settings we do not gate on, Maintained is time-based, CII-Best-Practices is an
optional badge, and Vulnerabilities reports RustSec informational advisories
whose exceptions are tracked by the OSV scan and dependency policy. Keep those
out of GitHub code scanning so the remaining alerts stay actionable.
"""

from __future__ import annotations

import argparse
import json
import pathlib
import sys

IGNORED_RULES = (
    "Branch-Protection",
    "Code-Review",
    "CII-Best-Practices",
    "Maintained",
    "Vulnerabilities",
)


def _ignored_rule(rule: object, ignored: set[str]) -> bool:
    """Return whether a SARIF rule matches an ignored Scorecard check.

    Scorecard SARIF uses ids such as ``MaintainedID`` and names such as
    ``Maintained``. Either form is enough to drop the check.
    """
    if not isinstance(rule, dict):
        return False
    return rule.get("id") in ignored or rule.get("name") in ignored


def filter_sarif(document: dict, ignored: set[str]) -> int:
    """Remove ignored rules and their results from a SARIF document."""
    removed = 0
    runs = document.get("runs")
    if not isinstance(runs, list):
        raise ValueError("SARIF document missing runs list")
    for run in runs:
        if not isinstance(run, dict):
            continue
        tool = run.get("tool")
        driver = tool.get("driver") if isinstance(tool, dict) else None
        rules_by_id: dict[object, dict] = {}
        if isinstance(driver, dict):
            rules = driver.get("rules")
            if isinstance(rules, list):
                kept = []
                for rule in rules:
                    if isinstance(rule, dict) and rule.get("id") is not None:
                        rules_by_id[rule.get("id")] = rule
                    if _ignored_rule(rule, ignored):
                        removed += 1
                        continue
                    kept.append(rule)
                driver["rules"] = kept
        results = run.get("results")
        if isinstance(results, list):
            kept_results = []
            for result in results:
                if not isinstance(result, dict):
                    kept_results.append(result)
                    continue
                rule_id = result.get("ruleId")
                if rule_id in ignored or _ignored_rule(rules_by_id.get(rule_id), ignored):
                    removed += 1
                    continue
                kept_results.append(result)
            run["results"] = kept_results
    return removed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sarif_file", help="SARIF file to filter")
    parser.add_argument(
        "--output",
        help="write the filtered SARIF here instead of replacing the input",
    )
    parser.add_argument(
        "--ignore",
        action="append",
        default=None,
        help="additional rule id to remove (repeatable)",
    )
    args = parser.parse_args()
    path = pathlib.Path(args.sarif_file)
    try:
        document = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        print(f"scorecard-sarif: cannot read {path}: {error}", file=sys.stderr)
        return 1
    if not isinstance(document, dict):
        print(f"scorecard-sarif: {path} is not a JSON object", file=sys.stderr)
        return 1
    ignored = set(IGNORED_RULES)
    if args.ignore:
        ignored.update(args.ignore)
    try:
        removed = filter_sarif(document, ignored)
    except ValueError as error:
        print(f"scorecard-sarif: {error}", file=sys.stderr)
        return 1
    output_path = pathlib.Path(args.output) if args.output else path
    try:
        output_path.write_text(
            json.dumps(document, indent=2) + "\n", encoding="utf-8"
        )
    except OSError as error:
        print(f"scorecard-sarif: cannot write {output_path}: {error}", file=sys.stderr)
        return 1
    print(f"scorecard-sarif: filtered {removed} ignored entries from {path} into {output_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
