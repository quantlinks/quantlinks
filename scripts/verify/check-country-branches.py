#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Reject country enums, core country branches, and country-named policy bundles."""

import pathlib
import re
import sys

FORBIDDEN = [
    re.compile(r"\benum\s+[A-Za-z0-9_]*Country[A-Za-z0-9_]*\b"),
    re.compile(r"\b(?:CountryCode|Iso3166|ISO_?3166|CountryTable|CountryBranch)\b"),
    re.compile(r"\b(?:allowed_countries|country_table|country_branch|country_code|match_country)\b"),
    re.compile(r"\bcountry\s*(?:==|!=)\s*[{\"']"),
]
ISO_COUNTRY_CODES = {
    "US", "GB", "DE", "FR", "RU", "CN", "IN", "JP", "KR", "BR", "CA", "AU",
    "IR", "KP", "SY", "CU", "BY", "VE", "MM", "SD", "SS", "YE", "SO", "LY",
}


def strip_comments_and_strings(line: str) -> str:
    # Remove // comments and quoted string contents for branch/enum detection.
    line = line.split("//", 1)[0]
    out = []
    in_string = False
    escaped = False
    for char in line:
        if in_string:
            if escaped:
                escaped = False
            elif char == "\\":
                escaped = True
            elif char == '"':
                in_string = False
            continue
        if char == '"':
            in_string = True
            continue
        out.append(char)
    return "".join(out)


def main() -> int:
    errors: list[str] = []
    scanned = 0
    for path in sorted(pathlib.Path("crates").rglob("*.rs")):
        if "tests" in path.parts or path.parts[0] != "crates":
            continue
        scanned += 1
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            code = strip_comments_and_strings(line)
            for pattern in FORBIDDEN:
                if pattern.search(code):
                    errors.append(f"{path}:{number}: forbidden country branch/enum: {line.strip()}")
    bundles = pathlib.Path("crates/net-policy/bundles")
    if bundles.is_dir():
        for path in sorted(bundles.glob("*.json")):
            stem = path.stem.upper().replace("_", "-")
            if stem in ISO_COUNTRY_CODES or any(part in ISO_COUNTRY_CODES for part in stem.split("-")):
                errors.append(f"{path}: policy bundle is named by country code")
    if errors:
        print("country-branch-lint: failed", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print(f"country-branch-lint: {scanned} core Rust files checked; no country enums/branches found")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
