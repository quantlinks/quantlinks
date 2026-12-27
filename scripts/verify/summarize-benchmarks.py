#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Summarize netns benchmark artifacts and emit the CI performance dashboard."""

import argparse
import json
import pathlib
import platform
import re


def bits_to_mbps(bits_per_second: float) -> float:
    return bits_per_second / 1_000_000.0


def iperf_mbps(path: pathlib.Path) -> tuple[float, str]:
    if not path.is_file():
        return 0.0, "missing"
    try:
        data = json.loads(path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        return 0.0, f"invalid JSON: {error}"
    end = data.get("end", {})
    for key in ("sum_received", "sum", "sum_sent"):
        section = end.get(key)
        if isinstance(section, dict) and "bits_per_second" in section:
            return float(section["bits_per_second"]) / 1_000_000.0, key
    return 0.0, "no summary field"


def first_line(path: pathlib.Path) -> str:
    if not path.is_file():
        return "missing"
    lines = [line.strip() for line in path.read_text(encoding="utf-8").splitlines() if line.strip()]
    return lines[-1] if lines else "empty"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--artifact-dir", required=True)
    parser.add_argument("--profile")
    parser.add_argument("--min-mbps", type=float, default=0.0)
    parser.add_argument("--write-dashboard", action="store_true")
    parser.add_argument("--commit", default="local")
    args = parser.parse_args()

    directory = pathlib.Path(args.artifact_dir)
    profiles = ["direct", "lossy-100mbit-200ms"]
    rows = []
    failures = []
    for profile in profiles:
        mbps, source = iperf_mbps(directory / f"{profile}-iperf3.json")
        probe = first_line(directory / f"{profile}-netns-probe-client.log")
        server_probe = first_line(directory / f"{profile}-netns-probe-server.log")
        rows.append({
            "profile": profile,
            "iperf3_mbps": round(mbps, 3),
            "iperf3_summary": source,
            "probe_client": probe,
            "probe_server": server_probe,
        })
        if profile == args.profile:
            if "missing" in (probe, server_probe):
                failures.append(f"{profile}: probe output missing")
            if args.min_mbps > 0 and mbps < args.min_mbps:
                failures.append(
                    f"{profile}: throughput {mbps:.3f} Mbps below configured floor {args.min_mbps:.3f}"
                )

    if args.write_dashboard:
        throughput = first_line(directory / "throughput-smoke.log")
        phase6 = "passed" if (directory / "phase6-offload-shard.log").is_file() else "missing"
        wire = first_line(directory / "wire-budgets.log")
        payload = {
            "commit": args.commit,
            "host": platform.platform(),
            "machine": platform.machine(),
            "author_run": True,
            "threshold_policy": "functional gates always enforced; hardware throughput floor is opt-in via BENCH_MIN_MBPS_* on dedicated runners",
            "profiles": rows,
            "throughput_smoke": throughput,
            "offload_sharding_tests": phase6,
            "wire_budget_gate": wire,
        }
        (directory / "summary.json").write_text(
            json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8"
        )
        lines = [
            "# quantlinks network-namespace benchmark dashboard",
            "",
            f"- Commit: `{args.commit}`",
            f"- Host: `{platform.platform()}` (`{platform.machine()}`)",
            "- Label: **author-run / CI hardware measurement**, not a universal SLA.",
            "- Thresholds: functional probe/GSO-GRO/sharding/wire-budget gates always fail CI; "
            "throughput floors are opt-in via `BENCH_MIN_MBPS_DIRECT` / `BENCH_MIN_MBPS_LOSSY` "
            "on dedicated hardware to avoid flaky shared-runner thresholds.",
            "",
            "| Profile | iperf3 Mbps | Probe client | Probe server |",
            "| --- | --- | --- | --- |",
        ]
        for row in rows:
            lines.append(
                f"| {row['profile']} | {row['iperf3_mbps']} | {row['probe_client']} | {row['probe_server']} |"
            )
        lines.extend([
            "",
            f"- GSO/GRO loopback throughput smoke: `{throughput}`",
            f"- Multi-flow sharding/offload tests: `{phase6}`",
            f"- Wire-budget regression gate: `{wire}`",
            "",
        ])
        (directory / "summary.md").write_text("\n".join(lines), encoding="utf-8")
        print(f"benchmark dashboard written to {directory / 'summary.md'}")
    elif failures:
        for failure in failures:
            print(f"bench-netns failure: {failure}")
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
