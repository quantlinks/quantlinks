#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Validate and import macOS signing credentials into an ephemeral keychain."""

import argparse
import base64
import binascii
import os
import pathlib
import secrets
import shutil
import subprocess
import sys
import tempfile


REQUIRED_ENV = [
    "MACOS_CERTIFICATE_P12_BASE64",
    "MACOS_CERTIFICATE_PASSWORD",
    "MACOS_SIGN_IDENTITY",
    "APPLE_ID",
    "APPLE_TEAM_ID",
    "APPLE_APP_PASSWORD",
]


class SigningError(Exception):
    """Signing setup error."""


def credential_mode(env: dict[str, str], *, optional: bool) -> str:
    values = {name: env.get(name, "").strip() for name in REQUIRED_ENV}
    present = [name for name, value in values.items() if value]
    if optional and not present:
        return "disabled"
    missing = [name for name, value in values.items() if not value]
    if missing:
        raise SigningError(
            "incomplete macOS signing credentials; set all of "
            + ", ".join(REQUIRED_ENV)
            + " or none (missing: "
            + ", ".join(missing)
            + ")"
        )
    try:
        decoded = base64.b64decode(values["MACOS_CERTIFICATE_P12_BASE64"], validate=True)
    except (binascii.Error, ValueError) as error:
        raise SigningError(f"MACOS_CERTIFICATE_P12_BASE64 is not valid base64: {error}") from error
    if not decoded:
        raise SigningError("MACOS_CERTIFICATE_P12_BASE64 decoded to an empty certificate")
    return "enabled"


def run_security(args: list[str], *, input_text: str | None = None) -> subprocess.CompletedProcess[str]:
    security = shutil.which("security")
    if not security:
        raise SigningError("macOS security tool is not available")
    result = subprocess.run(
        [security, *args],
        check=False,
        text=True,
        input=input_text,
        capture_output=True,
    )
    if result.returncode != 0:
        command = args[0] if args else "command"
        raise SigningError(f"security {command} failed: {result.stderr.strip()}")
    return result


def keychain_path() -> pathlib.Path:
    return pathlib.Path(os.environ.get("MACOS_KEYCHAIN_PATH", "") or pathlib.Path(
        os.environ.get("RUNNER_TEMP", tempfile.gettempdir())
    ) / "quantlinks-signing.keychain-db")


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
        append_github_env({"MACOS_SIGNING_ENABLED": "false"})
        print("macos-signing: credentials not configured; building ad-hoc signed artifacts")
        return 0
    keychain = keychain_path()
    keychain_password = secrets.token_hex(24)
    certificate_file: pathlib.Path | None = None
    created = False
    try:
        if keychain.exists():
            subprocess.run(
                ["security", "delete-keychain", str(keychain)],
                check=False,
                text=True,
                capture_output=True,
            )
        keychain.parent.mkdir(parents=True, exist_ok=True)
        run_security(["create-keychain", "-p", keychain_password, str(keychain)])
        created = True
        run_security(["set-keychain-settings", "-lut", "21600", str(keychain)])
        run_security(["unlock-keychain", "-p", keychain_password, str(keychain)])
        certificate_bytes = base64.b64decode(env["MACOS_CERTIFICATE_P12_BASE64"], validate=True)
        descriptor, certificate_name = tempfile.mkstemp(prefix="quantlinks-cert-", suffix=".p12")
        os.close(descriptor)
        certificate_file = pathlib.Path(certificate_name)
        certificate_file.chmod(0o600)
        certificate_file.write_bytes(certificate_bytes)
        run_security(
            [
                "import",
                str(certificate_file),
                "-k",
                str(keychain),
                "-P",
                env["MACOS_CERTIFICATE_PASSWORD"],
                "-T",
                "/usr/bin/codesign",
                "-T",
                "/usr/bin/security",
            ]
        )
        run_security(
            [
                "set-key-partition-list",
                "-S",
                "apple-tool:,apple:,codesign:",
                "-s",
                "-k",
                keychain_password,
                str(keychain),
            ]
        )
        existing = run_security(["list-keychains", "-d", "user"]).stdout
        existing_chains = [line.strip().strip('"') for line in existing.splitlines() if line.strip()]
        run_security(["list-keychains", "-d", "user", "-s", str(keychain), *existing_chains])
        identities = run_security(["find-identity", "-v", "-p", "codesigning", str(keychain)]).stdout
        if env["MACOS_SIGN_IDENTITY"] not in identities:
            raise SigningError(
                f"signing identity {env['MACOS_SIGN_IDENTITY']!r} was not found in imported keychain"
            )
        append_github_env(
            {
                "MACOS_SIGNING_ENABLED": "true",
                "MACOS_KEYCHAIN_PATH": str(keychain),
            }
        )
        print("macos-signing: imported developer certificate into ephemeral keychain")
        return 0
    except SigningError:
        if created:
            subprocess.run(
                ["security", "delete-keychain", str(keychain)],
                check=False,
                text=True,
                capture_output=True,
            )
        raise
    finally:
        if certificate_file is not None:
            certificate_file.unlink(missing_ok=True)


def cleanup(env: dict[str, str]) -> int:
    keychain = keychain_path()
    if env.get("MACOS_SIGNING_ENABLED") == "true" and keychain.exists():
        security = shutil.which("security")
        if security:
            subprocess.run(
                [security, "delete-keychain", str(keychain)],
                check=False,
                text=True,
                capture_output=True,
            )
        keychain.unlink(missing_ok=True)
        print("macos-signing: removed ephemeral signing keychain")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["validate", "setup", "cleanup"])
    parser.add_argument("--optional", action="store_true")
    args = parser.parse_args()
    try:
        if args.command == "validate":
            mode = credential_mode(dict(os.environ), optional=args.optional)
            print(f"macos-signing: credentials {mode}")
            return 0
        if args.command == "setup":
            return setup(dict(os.environ), optional=args.optional)
        return cleanup(dict(os.environ))
    except SigningError as error:
        print(f"macos-signing: error: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
