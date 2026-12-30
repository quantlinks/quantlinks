#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Validate Windows Authenticode signing credentials with fail-closed partial secrets."""

import argparse
import base64
import binascii
import os
import pathlib
import sys
import tempfile

REQUIRED = ["WINDOWS_CERTIFICATE_PFX_BASE64", "WINDOWS_CERTIFICATE_PASSWORD"]


def mode(env: dict[str, str], *, optional: bool) -> str:
    present = [name for name in REQUIRED if env.get(name, "").strip()]
    if optional and not present:
        return "disabled"
    missing = [name for name in REQUIRED if not env.get(name, "").strip()]
    if missing:
        raise ValueError(
            "incomplete Windows signing credentials; set all of "
            + ", ".join(REQUIRED)
            + " or none (missing: "
            + ", ".join(missing)
            + ")"
        )
    try:
        decoded = base64.b64decode(env["WINDOWS_CERTIFICATE_PFX_BASE64"], validate=True)
    except (binascii.Error, ValueError) as error:
        raise ValueError(f"WINDOWS_CERTIFICATE_PFX_BASE64 is not valid base64: {error}") from error
    if not decoded:
        raise ValueError("WINDOWS_CERTIFICATE_PFX_BASE64 decoded to an empty certificate")
    return "enabled"


def pfx_path() -> pathlib.Path:
    configured = os.environ.get("WINDOWS_CERTIFICATE_PFX_PATH", "")
    if configured:
        return pathlib.Path(configured)
    return pathlib.Path(os.environ.get("RUNNER_TEMP", tempfile.gettempdir())) / "quantlinks-signing.pfx"


def append_env(values: dict[str, str]) -> None:
    path = os.environ.get("GITHUB_ENV", "")
    if not path:
        return
    with pathlib.Path(path).open("a", encoding="utf-8") as handle:
        for key, value in values.items():
            handle.write(f"{key}={value}\n")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["validate", "setup", "cleanup"])
    parser.add_argument("--optional", action="store_true")
    args = parser.parse_args()
    env = dict(os.environ)
    try:
        state = mode(env, optional=args.optional)
        if args.command == "validate":
            print(f"windows-signing: credentials {state}")
            return 0
        if args.command == "cleanup":
            path = pfx_path()
            if env.get("WINDOWS_SIGNING_ENABLED") == "true" or path.exists():
                path.unlink(missing_ok=True)
                print("windows-signing: removed temporary certificate")
            return 0
        if state == "disabled":
            append_env({"WINDOWS_SIGNING_ENABLED": "false"})
            print("windows-signing: credentials not configured; artifacts remain unsigned")
            return 0
        path = pfx_path()
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(base64.b64decode(env["WINDOWS_CERTIFICATE_PFX_BASE64"], validate=True))
        path.chmod(0o600)
        append_env(
            {
                "WINDOWS_SIGNING_ENABLED": "true",
                "WINDOWS_CERTIFICATE_PFX_PATH": str(path),
                "WINDOWS_CERTIFICATE_PASSWORD": env["WINDOWS_CERTIFICATE_PASSWORD"],
                "WINDOWS_TIMESTAMP_URL": env.get("WINDOWS_TIMESTAMP_URL", "http://timestamp.digicert.com"),
            }
        )
        print("windows-signing: staged certificate for Authenticode signing")
        return 0
    except ValueError as error:
        print(f"windows-signing: error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
