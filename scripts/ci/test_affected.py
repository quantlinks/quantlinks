#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Unit tests for the affected-CI selector."""

from __future__ import annotations

import importlib.util
import pathlib
import unittest

MODULE_PATH = pathlib.Path(__file__).with_name("affected.py")
SPEC = importlib.util.spec_from_file_location("affected", MODULE_PATH)
assert SPEC and SPEC.loader
affected = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(affected)

DIRS = {
    "crates/net-crypto": "quantlinks-net-crypto",
    "crates/net-auth": "quantlinks-net-auth",
    "crates/node-daemon": "quantlinks-node-daemon",
    "crates/net-verification": "quantlinks-net-verification",
    "crates/net-vpn": "quantlinks-net-vpn",
    "crates/net-transport-io": "quantlinks-net-transport-io",
    "crates/net-air-iface": "quantlinks-net-air-iface",
    "crates/net-ui": "quantlinks-net-ui",
    "crates/net-ui/web": "net-ui-web",
}
REVERSE = {
    "quantlinks-net-crypto": {"quantlinks-net-auth", "quantlinks-node-daemon"},
    "quantlinks-net-auth": {"quantlinks-node-daemon"},
    "quantlinks-node-daemon": set(),
    "quantlinks-net-verification": set(),
    "quantlinks-net-vpn": set(),
    "quantlinks-net-transport-io": set(),
    "quantlinks-net-air-iface": set(),
    "quantlinks-net-ui": set(),
    "net-ui-web": set(),
}


class ClassifyTests(unittest.TestCase):
    def test_docs_only_skips_rust_and_ui(self) -> None:
        result = affected.classify(["docs/mesh-links-design.md"], DIRS, REVERSE)
        self.assertFalse(result["full"])
        self.assertTrue(result["lanes"]["docs"])
        self.assertFalse(result["lanes"]["rust"])
        self.assertFalse(result["lanes"]["ui"])
        self.assertFalse(result["lanes"]["live_e2e"])
        self.assertFalse(result["lanes"]["shell"])
        self.assertEqual(result["packages"], [])

    def test_release_docs_only_selects_docs_without_shell_lane(self) -> None:
        result = affected.classify(["docs/release-engineering.md"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["docs"])
        self.assertFalse(result["lanes"]["shell"])
        self.assertFalse(result["lanes"]["rust"])

    def test_unsafe_crates_select_verification_lane(self) -> None:
        for package, directory in (
            ("quantlinks-net-transport-io", "crates/net-transport-io"),
            ("quantlinks-net-vpn", "crates/net-vpn"),
            ("quantlinks-net-air-iface", "crates/net-air-iface"),
        ):
            with self.subTest(package=package):
                result = affected.classify([f"{directory}/src/lib.rs"], DIRS, REVERSE)
                self.assertIn(package, result["packages"])
                self.assertTrue(result["lanes"]["rust"])
                self.assertTrue(result["lanes"]["verification"])

    def test_feature_metadata_changes_select_verification_lane(self) -> None:
        for path in (
            "crates/net-api/src/actions.rs",
            "crates/netctl/src/command.rs",
            "crates/net-config/src/schema.rs",
            "crates/node-daemon/src/role.rs",
            "crates/node-daemon/src/workloads.rs",
            "crates/net-ui/web/src/api.ts",
            "crates/net-ui/web/src/views.ts",
            "crates/net-ui/web/tests/server.mjs",
            "crates/net-ui/src/web.rs",
            "scripts/verify/feature-coverage.json",
        ):
            with self.subTest(path=path):
                result = affected.classify([path], DIRS, REVERSE)
                self.assertTrue(result["lanes"]["verification"])

    def test_leaf_crate_selects_reverse_dependencies(self) -> None:
        result = affected.classify(["crates/net-crypto/src/lib.rs"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["rust"])
        self.assertEqual(result["packages"], ["quantlinks-net-auth", "quantlinks-net-crypto", "quantlinks-node-daemon"])
        self.assertTrue(result["lanes"]["system_integration"])
        self.assertTrue(result["lanes"]["verification"])
        self.assertTrue(result["lanes"]["fuzz"])
        self.assertTrue(result["lanes"]["kani"])
        self.assertFalse(result["lanes"]["ui"])

    def test_manifest_change_uses_workspace_graph(self) -> None:
        result = affected.classify(["crates/node-daemon/Cargo.toml"], DIRS, REVERSE)
        self.assertEqual(result["packages"], ["quantlinks-node-daemon"])
        self.assertTrue(result["lanes"]["live_e2e"])

    def test_root_and_selector_changes_force_full(self) -> None:
        for path in ("Cargo.lock", "scripts/ci/affected.py", "scripts/lint.sh"):
            with self.subTest(path=path):
                result = affected.classify([path], DIRS, REVERSE)
                self.assertTrue(result["full"])
                self.assertTrue(all(result["lanes"].values()))

    def test_workflow_change_selects_lint_and_daemon_without_full_matrix(self) -> None:
        result = affected.classify([".github/workflows/ci.yml"], DIRS, REVERSE)
        self.assertFalse(result["full"])
        self.assertTrue(result["lanes"]["rust"])
        self.assertIn("quantlinks-node-daemon", result["packages"])
        self.assertTrue(result["lanes"]["shell"])
        self.assertFalse(result["lanes"]["kani"])

    def test_rule_change_does_not_force_full_ci(self) -> None:
        for path in ("rules/no-ambient-io.yml", "semgrep/rules.yml", "rule-tests/no-error-swallowing-test.yml"):
            with self.subTest(path=path):
                result = affected.classify([path], DIRS, REVERSE)
                self.assertFalse(result["full"])
                self.assertFalse(result["lanes"]["rust"])

    def test_verify_script_changes_map_to_specific_lanes(self) -> None:
        result = affected.classify(["scripts/verify/fuzz-smoke.sh"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["fuzz"])
        self.assertFalse(result["lanes"]["system_integration"])
        result = affected.classify(["scripts/verify/system-integration.sh"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["system_integration"])
        self.assertFalse(result["lanes"]["fuzz"])

    def test_ui_change_runs_ui_lanes_without_docs(self) -> None:
        result = affected.classify(["crates/net-ui/web/src/main.ts"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["ui"])
        self.assertTrue(result["lanes"]["desktop"])
        self.assertTrue(result["lanes"]["live_e2e"])
        self.assertFalse(result["lanes"]["docs"])

    def test_fuzz_path_runs_fuzz_lane(self) -> None:
        result = affected.classify(["fuzz/fuzz_targets/decode_parcel_frame.rs"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["fuzz"])
        self.assertFalse(result["lanes"]["rust"])

    def test_whitepaper_does_not_run_rust(self) -> None:
        result = affected.classify(["docs/whitepaper/quantlinks-whitepaper.typ"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["whitepaper"])
        self.assertTrue(result["lanes"]["docs"])
        self.assertFalse(result["lanes"]["rust"])

    def test_whitepaper_embedded_images_select_whitepaper_lane(self) -> None:
        result = affected.classify(["images/logo.jpg"], DIRS, REVERSE)
        self.assertTrue(result["lanes"]["whitepaper"])
        self.assertFalse(result["lanes"]["docs"])
        self.assertFalse(result["lanes"]["rust"])


if __name__ == "__main__":
    unittest.main()
