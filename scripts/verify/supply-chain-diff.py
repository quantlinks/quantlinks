#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Record advisory/licence/ban output and diff it against an optional baseline."""

import argparse
import difflib
import pathlib


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--current", required=True)
    parser.add_argument("--baseline", default="")
    parser.add_argument("--output", required=True)
    args = parser.parse_args()
    current = pathlib.Path(args.current).read_text(encoding="utf-8").splitlines(keepends=True)
    baseline_text = ""
    if args.baseline and pathlib.Path(args.baseline).is_file():
        baseline_text = pathlib.Path(args.baseline).read_text(encoding="utf-8")
    diff = list(
        difflib.unified_diff(
            baseline_text.splitlines(keepends=True),
            current,
            fromfile=args.baseline or "no-baseline",
            tofile=args.current,
        )
    )
    header = []
    if not baseline_text:
        header.append(
            "supply-chain-diff: no baseline artifact supplied (set SUPPLY_CHAIN_BASELINE for a diff); current output recorded\n"
        )
    pathlib.Path(args.output).write_text("".join(header + diff), encoding="utf-8")
    print(f"supply-chain-diff: wrote {args.output} ({len(diff)} diff lines)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
