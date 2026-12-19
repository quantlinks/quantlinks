#!/usr/bin/env python3
"""Validate and stage Windows Authenticode signing credentials ephemerally."""

import argparse
import base64
import binascii
import os
import pathlib
import sys
import tempfile


REQUIRED_ENV = [
    "WINDOWS_CERTIFICATE_PFX_BASE64",
    "WINDOWS_CERTIFICATE_PASSWORD",
    "WINDOWS_SIGNING_SUBJECT",
]


class SigningError(Exception):
    """Windows signing setup error."""


def credential_mode(env: dict[str, str], *, optional: bool) -> str:
    values = {name: env.get(name, "").strip() for name in REQUIRED_ENV}
    present = [name for name, value in values.items() if value]
    if optional and not present:
        return "disabled"
    missing = [name for name, value in values.items() if not value]
    if missing:
        raise SigningError(
            "incomplete Windows Authenticode signing credentials; set all of "
            + ", ".join(REQUIRED_ENV)
            + " or none (missing: "
            + ", ".join(missing)
            + ")"
        )
    try:
        decoded = base64.b64decode(values["WINDOWS_CERTIFICATE_PFX_BASE64"], validate=True)
    except (binascii.Error, ValueError) as error:
        raise SigningError(
            f"WINDOWS_CERTIFICATE_PFX_BASE64 is not valid base64: {error}"
        ) from error
    if not decoded:
        raise SigningError("WINDOWS_CERTIFICATE_PFX_BASE64 decoded to an empty certificate")
    return "enabled"


def pfx_path() -> pathlib.Path:
    return pathlib.Path(os.environ.get("WINDOWS_SIGNING_PFX_PATH", "") or pathlib.Path(
        os.environ.get("RUNNER_TEMP", tempfile.gettempdir())
    ) / "quantlinks-signing.pfx")


def append_github_env(values: dict[str, str]) -> None:
    path = os.environ.get("GITHUB_ENV", "")
    if not path:
        return
    with pathlib.Path(path).open("a", encoding="utf-8") as handle:
        for key, value in values.items():
            handle.write(f"{key}={value}\n")


def setup(env: dict[str, str], *, optional: bool) -> int:
    mode = credential_mode(env, optional=optional)
    if mode == "disabled":
        append_github_env({"WINDOWS_SIGNING_ENABLED": "false"})
        print("windows-signing: credentials not configured; building unsigned artifacts")
        return 0
    target = pfx_path()
    target.parent.mkdir(parents=True, exist_ok=True)
    certificate_bytes = base64.b64decode(env["WINDOWS_CERTIFICATE_PFX_BASE64"], validate=True)
    target.write_bytes(certificate_bytes)
    target.chmod(0o600)
    append_github_env(
        {
            "WINDOWS_SIGNING_ENABLED": "true",
            "WINDOWS_SIGNING_PFX_PATH": str(target),
        }
    )
    print("windows-signing: staged Authenticode certificate for this job")
    return 0


def cleanup(env: dict[str, str]) -> int:
    target = pfx_path()
    if env.get("WINDOWS_SIGNING_ENABLED") == "true":
        target.unlink(missing_ok=True)
        print("windows-signing: removed ephemeral signing certificate")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["validate", "setup", "cleanup"])
    parser.add_argument("--optional", action="store_true")
    args = parser.parse_args()
    env = dict(os.environ)
    try:
        if args.command == "validate":
            mode = credential_mode(env, optional=args.optional)
            print(f"windows-signing: credentials {mode}")
            return 0
        if args.command == "setup":
            return setup(env, optional=args.optional)
        return cleanup(env)
    except SigningError as error:
        print(f"windows-signing: error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
