#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Unit tests for the Scorecard SARIF filter."""

from __future__ import annotations

import importlib.util
import pathlib
import unittest

MODULE_PATH = pathlib.Path(__file__).with_name("filter-scorecard-sarif.py")
SPEC = importlib.util.spec_from_file_location("filter_scorecard_sarif", MODULE_PATH)
assert SPEC and SPEC.loader
module = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(module)


class FilterSarifTests(unittest.TestCase):
    def test_removes_ignored_rules_and_results_only(self) -> None:
        document = {
            "runs": [
                {
                    "tool": {
                        "driver": {
                            "rules": [
                                {"id": "Branch-Protection"},
                                {"id": "Pinned-Dependencies"},
                                {"id": "Maintained"},
                            ]
                        }
                    },
                    "results": [
                        {"ruleId": "Branch-Protection", "message": {"text": "ignored"}},
                        {"ruleId": "Pinned-Dependencies", "message": {"text": "kept"}},
                        {"ruleId": "Vulnerabilities", "message": {"text": "ignored"}},
                    ],
                }
            ]
        }
        removed = module.filter_sarif(document, set(module.IGNORED_RULES))
        run = document["runs"][0]
        self.assertEqual([rule["id"] for rule in run["tool"]["driver"]["rules"]], ["Pinned-Dependencies"])
        self.assertEqual([result["ruleId"] for result in run["results"]], ["Pinned-Dependencies"])
        self.assertEqual(removed, 4)

    def test_extra_ignore_rule(self) -> None:
        document = {
            "runs": [
                {
                    "tool": {"driver": {"rules": [{"id": "Extra"}]}},
                    "results": [{"ruleId": "Extra"}],
                }
            ]
        }
        removed = module.filter_sarif(document, {"Extra"})
        self.assertEqual(removed, 2)
        self.assertEqual(document["runs"][0]["tool"]["driver"]["rules"], [])
        self.assertEqual(document["runs"][0]["results"], [])

    def test_missing_runs_rejected(self) -> None:
        with self.assertRaises(ValueError):
            module.filter_sarif({}, set(module.IGNORED_RULES))


if __name__ == "__main__":
    unittest.main()
