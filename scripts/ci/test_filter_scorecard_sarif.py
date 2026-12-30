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

    def test_removes_scorecard_rule_ids_by_name(self) -> None:
        document = {
            "runs": [
                {
                    "tool": {
                        "driver": {
                            "rules": [
                                {"id": "MaintainedID", "name": "Maintained"},
                                {"id": "PinnedDependenciesID", "name": "Pinned-Dependencies"},
                            ]
                        }
                    },
                    "results": [
                        {"ruleId": "MaintainedID", "message": {"text": "ignored"}},
                        {"ruleId": "PinnedDependenciesID", "message": {"text": "kept"}},
                    ],
                }
            ]
        }
        removed = module.filter_sarif(document, set(module.IGNORED_RULES))
        run = document["runs"][0]
        self.assertEqual(
            [rule["id"] for rule in run["tool"]["driver"]["rules"]],
            ["PinnedDependenciesID"],
        )
        self.assertEqual([result["ruleId"] for result in run["results"]], ["PinnedDependenciesID"])
        self.assertEqual(removed, 2)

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


    def test_cli_writes_a_filtered_copy_when_input_is_read_only(self) -> None:
        import contextlib
        import io
        import sys
        import tempfile
        from unittest import mock

        with tempfile.TemporaryDirectory() as directory:
            source = pathlib.Path(directory) / "results.sarif"
            output = pathlib.Path(directory) / "filtered.sarif"
            source.write_text(
                '{"runs":[{"tool":{"driver":{"rules":[{"id":"Maintained"}]}}}]}',
                encoding="utf-8",
            )
            source.chmod(0o444)
            with mock.patch.object(
                sys,
                "argv",
                [
                    "filter-scorecard-sarif.py",
                    str(source),
                    "--output",
                    str(output),
                ],
            ), contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(module.main(), 0)
            self.assertTrue(output.exists())
            self.assertNotIn("Maintained", output.read_text(encoding="utf-8"))


if __name__ == "__main__":
    unittest.main()
