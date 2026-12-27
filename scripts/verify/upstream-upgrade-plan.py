#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Generate an executable pinned-upstream upgrade plan from supply-chain pins."""

import argparse
import json
import pathlib


LANES = {
    "noq": ["cargo test --locked -p quantlinks-net-transport-proto", "./scripts/verify/fuzz-smoke.sh", "./scripts/verify/kani.sh"],
    "noq-proto": ["cargo test --locked -p quantlinks-net-transport-proto", "./scripts/verify/fuzz-smoke.sh", "./scripts/verify/kani.sh"],
    "wasmtime": ["cargo test --locked -p quantlinks-net-plugins", "cargo test --locked -p quantlinks-net-verification --test conformance"],
    "wasmtime-wasi": ["cargo test --locked -p quantlinks-net-plugins", "cargo test --locked -p quantlinks-net-verification --test conformance"],
    "libcrux-ml-kem": ["cargo test --locked -p quantlinks-net-crypto --test providers --features providers-libcrux", "cargo test --locked -p quantlinks-net-verification --test conformance"],
    "libcrux-ml-dsa": ["cargo test --locked -p quantlinks-net-crypto --test providers --features providers-libcrux", "cargo test --locked -p quantlinks-net-verification --test conformance"],
    "h3": ["cargo test --locked -p quantlinks-net-web --test phase27_web_live", "./scripts/verify/fuzz-smoke.sh"],
    "prost": ["cargo test --locked -p quantlinks-net-api", "cargo test --locked -p quantlinks-net-verification --test conformance"],
    "tonic": ["cargo test --locked -p quantlinks-net-api", "cargo test --locked -p quantlinks-net-plugins"],
    "aws-lc-rs": ["cargo test --locked -p quantlinks-net-crypto --test kat", "./scripts/verify/supply-chain-review.sh"],
    "kani": ["./scripts/verify/check-kani-compat.py", "./scripts/verify/kani.sh"],
    "typst": ["./docs/whitepaper/build.sh", "./scripts/lint.sh whitepaper"],
    "tauri": [
        "cargo clippy --locked --manifest-path crates/net-ui/src-tauri/Cargo.toml --all-targets -- -D warnings",
        "python3 scripts/verify/check-lockfiles.py",
    ],
    "tauri-build": [
        "cargo clippy --locked --manifest-path crates/net-ui/src-tauri/Cargo.toml --all-targets -- -D warnings",
        "python3 scripts/verify/check-lockfiles.py",
    ],
    "glib": ["python3 scripts/verify/check-lockfiles.py"],
}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--pins", default="docs/supply-chain-pins.json")
    parser.add_argument("--output", default="target/supply-chain/upgrade-plan.md")
    args = parser.parse_args()
    root = pathlib.Path(__file__).resolve().parents[2]
    pins_path = pathlib.Path(args.pins)
    if not pins_path.is_absolute():
        pins_path = root / pins_path
    data = json.loads(pins_path.read_text(encoding="utf-8"))
    desktop = data.get("desktop", {})
    desktop_pins = dict(desktop.get("exact_pins", {}))
    desktop_pins.update(desktop.get("advisory_floors", {}))
    entries = []
    for name, version in (
        sorted(data["cargo"].items())
        + sorted(data["tools"].items())
        + sorted(desktop_pins.items())
    ):
        lanes = LANES.get(name)
        if not lanes:
            print(f"upgrade-plan: no verification lane defined for pinned {name}")
            return 1
        entries.append((name, version, lanes))
    lines = [
        "# Pinned-upstream upgrade plan",
        "",
        "Generated from `docs/supply-chain-pins.json`. Review `docs/release-engineering.md`",
        "for the full checklist; each version bump must run its lane before merge.",
        "",
        "| Upstream | Current pin | Verification lanes |",
        "| --- | --- | --- |",
    ]
    for name, version, lanes in entries:
        commands = "; ".join(f"`{lane}`" for lane in lanes)
        lines.append(f"| {name} | {version} | {commands} |")
    lines.append("")
    output = pathlib.Path(args.output)
    if not output.is_absolute():
        output = root / output
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text("\n".join(lines), encoding="utf-8")
    print(f"upgrade-plan: wrote {len(entries)} pinned upstream lanes to {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
