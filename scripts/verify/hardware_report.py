#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Record host/board metadata for optional hardware measurements.

Reports are always marked `author_run` and never enforce wall-clock energy or
timing thresholds in default CI.
"""

import argparse
import json
import os
import pathlib
import platform
import shutil
import subprocess
import sys


def command_output(args: list[str]) -> str:
    try:
        return subprocess.check_output(args, text=True, stderr=subprocess.DEVNULL).strip()
    except Exception:
        return ""


def collect_metadata() -> dict:
    return {
        "schema": "quantlinks-hardware-measurement-v1",
        "author_run": True,
        "threshold_enforced": False,
        "status": "metadata-only" if os.environ.get("QUANTLINKS_HARDWARE", "0") != "1" else "measured",
        "host": {
            "platform": platform.platform(),
            "machine": platform.machine(),
            "processor": platform.processor() or "unknown",
            "python": platform.python_version(),
            "sysctl_model": command_output(["sysctl", "-n", "hw.model"]),
            "lscpu_model": command_output(["lscpu"]),
        },
        "board": {
            "label": os.environ.get("QUANTLINKS_BOARD", "unspecified"),
            "serial_device": os.environ.get("QUANTLINKS_SERIAL_DEVICE", ""),
            "serial_kind": os.environ.get("QUANTLINKS_SERIAL_KIND", ""),
            "ble_device": os.environ.get("QUANTLINKS_BLE_DEVICE", ""),
        },
        "tooling": {
            "cargo": shutil.which("cargo") or "missing",
            "rustc": command_output(["rustc", "--version"]),
            "git_commit": command_output(["git", "rev-parse", "HEAD"]),
            "source_date_epoch": command_output(["git", "log", "-1", "--format=%ct"]),
        },
        "claims": {
            "energy_per_delivered_byte": "measured only when QUANTLINKS_HARDWARE=1 and an artifact is attached",
            "ml_dsa_87_timing_variance": "measured on the named host/board; never a universal CI threshold",
            "hardware_in_loop": "runs only when a serial/BLE device path is supplied",
        },
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", required=True)
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    output = pathlib.Path(args.output)
    if args.check:
        if not output.is_file():
            print(f"error: missing hardware report {output}", file=sys.stderr)
            return 1
        data = json.loads(output.read_text(encoding="utf-8"))
        required = ["schema", "author_run", "threshold_enforced", "host", "board", "tooling"]
        if any(key not in data for key in required):
            print("error: hardware report missing required metadata", file=sys.stderr)
            return 1
        if data["threshold_enforced"] is not False:
            print("error: hardware report must not enforce a universal threshold", file=sys.stderr)
            return 1
        print(f"hardware-report: metadata valid for {output}")
        return 0
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(collect_metadata(), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    print(f"hardware-report: wrote author-run metadata to {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
