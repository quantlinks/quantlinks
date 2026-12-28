#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
# Stage 1: reject unsafe code outside approved platform crates and check FFI
# boundaries carry documented SAFETY comments.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

python3 - <<'PY'
import pathlib
import re
import sys

approved = {
    "net-transport-io",
    "net-vpn",
    "net-air-iface",
    "net-access-platform",
}
errors = []
unsafe_word = re.compile(r"\bunsafe\b")
for path in sorted(pathlib.Path("crates").rglob("*.rs")):
    if "tests" in path.parts:
        continue
    relative = path.as_posix()
    parts = path.parts
    crate = parts[1] if len(parts) > 1 else ""
    lines = path.read_text(encoding="utf-8").splitlines()
    for number, line in enumerate(lines, 1):
        stripped = line.split("//", 1)[0]
        code_chars = []
        in_string = False
        escaped = False
        for char in stripped:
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
            code_chars.append(char)
        stripped = "".join(code_chars)
        if not unsafe_word.search(stripped):
            continue
        if crate not in approved:
            errors.append(f"{relative}:{number}: unsafe outside approved platform crates: {line.strip()}")
            continue
        window = "\n".join(lines[max(0, number - 4):number])
        if "SAFETY:" not in window:
            errors.append(f"{relative}:{number}: unsafe block/function lacks adjacent SAFETY comment: {line.strip()}")
if errors:
    print("unsafe-boundaries: failed", file=sys.stderr)
    for error in errors:
        print(f"  - {error}", file=sys.stderr)
    sys.exit(1)
print(f"unsafe-boundaries: approved crates {sorted(approved)} only; SAFETY comments present")
PY
