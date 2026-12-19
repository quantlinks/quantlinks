#!/usr/bin/env python3
"""Self-tests for macOS signing setup and release evidence verification."""

import argparse
import base64
import hashlib
import importlib.util
import json
import pathlib
import sys
import tempfile


def load_module(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def require(condition: bool, message: str) -> None:
    if not condition:
        print(f"release-signing: {message}", file=sys.stderr)
        raise SystemExit(1)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", default="")
    args = parser.parse_args()
    root = pathlib.Path(args.root).resolve() if args.root else pathlib.Path(__file__).resolve().parents[2]
    macos = load_module("quantlinks_macos_signing", root / "scripts/release/macos-signing.py")
    windows = load_module("quantlinks_windows_signing", root / "scripts/release/windows-signing.py")
    evidence = load_module("quantlinks_verify_release_evidence", root / "scripts/release/verify-release-evidence.py")

    require(macos.credential_mode({}, optional=True) == "disabled", "empty optional signing should disable")
    for mode, environment in [
        ("missing", {}),
        ("partial", {macos.REQUIRED_ENV[0]: base64.b64encode(b"cert").decode()}),
        ("invalid base64", {name: "value" for name in macos.REQUIRED_ENV}),
    ]:
        try:
            macos.credential_mode(environment, optional=False)
            require(False, f"{mode} signing credentials should fail")
        except macos.SigningError:
            pass
    full = {name: "value" for name in macos.REQUIRED_ENV}
    full["MACOS_CERTIFICATE_P12_BASE64"] = base64.b64encode(b"certificate").decode()
    require(macos.credential_mode(full, optional=True) == "enabled", "complete signing should enable")

    require(windows.credential_mode({}, optional=True) == "disabled", "empty optional Windows signing should disable")
    windows_full = {
        "WINDOWS_CERTIFICATE_PFX_BASE64": base64.b64encode(b"pfx").decode(),
        "WINDOWS_CERTIFICATE_PASSWORD": "password",
        "WINDOWS_SIGNING_SUBJECT": "CN=Example Publisher",
    }
    require(windows.credential_mode(windows_full, optional=True) == "enabled", "complete Windows signing should enable")
    for environment in [
        {},
        {"WINDOWS_CERTIFICATE_PFX_BASE64": windows_full["WINDOWS_CERTIFICATE_PFX_BASE64"]},
        {
            "WINDOWS_CERTIFICATE_PFX_BASE64": "not-base64!",
            "WINDOWS_CERTIFICATE_PASSWORD": "password",
            "WINDOWS_SIGNING_SUBJECT": "CN=Example Publisher",
        },
    ]:
        try:
            windows.credential_mode(environment, optional=False)
            require(False, "incomplete or invalid Windows signing credentials should fail")
        except windows.SigningError:
            pass

    with tempfile.TemporaryDirectory(prefix="quantlinks-release-evidence-") as temp:
        evidence_dir = pathlib.Path(temp)
        archive_dir = evidence_dir / "release-linux"
        archive_dir.mkdir(parents=True)
        archive = archive_dir / "quantlinks-linux-x86_64.tar.gz"
        artifact_bytes = b"test release artifact bytes"
        archive.write_bytes(artifact_bytes)
        artifact_sha384 = hashlib.sha384(artifact_bytes).digest()
        manifest = {
            "schema_version": 1,
            "release_id": "v0.2.0",
            "counter": 1,
            "channel": "stable",
            "artifact_sha384": list(artifact_sha384),
            "full_release_hash": list(artifact_sha384),
            "delta": None,
            "sbom_sha384": [0] * 48,
        }
        manifest_path = archive_dir / f"{archive.name}.unsigned-manifest.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        sbom = {
            "bomFormat": "CycloneDX",
            "specVersion": "1.5",
            "version": 1,
            "metadata": {"tool": "test", "tool_version": "1"},
            "components": [
                {"type": "library", "name": "net-release", "version": "0.2.0", "licenses": [{"id": "AGPL-3.0-only"}]}
            ],
        }
        (evidence_dir / "sbom.cdx.json").write_text(json.dumps(sbom), encoding="utf-8")
        (evidence_dir / "cargo-deny.txt").write_text("advisories ok\n", encoding="utf-8")
        hashed_files = sorted(
            path.relative_to(evidence_dir).as_posix()
            for path in evidence_dir.rglob("*")
            if path.is_file() and path.name not in {"provenance.json", "SHA384SUMS", "cargo-deny.txt"}
        )
        subjects = []
        checksum_lines = []
        for relative in hashed_files:
            path = evidence_dir / relative
            sha384 = hashlib.sha384(path.read_bytes()).hexdigest()
            sha256 = hashlib.sha256(path.read_bytes()).hexdigest()
            subjects.append({"name": relative, "digest": {"sha384": sha384, "sha256": sha256}})
            checksum_lines.append(f"{sha384}  {relative}")
        (evidence_dir / "SHA384SUMS").write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")
        provenance = {
            "_type": "https://in-toto.io/Statement/v1",
            "subject": subjects,
            "predicateType": "https://slsa.dev/provenance/v1",
            "predicate": {
                "buildDefinition": {
                    "buildType": "https://quantlinks.dev/release/v1",
                    "externalParameters": {"channel": "stable", "release_id": "v0.2.0"},
                }
            },
        }
        (evidence_dir / "provenance.json").write_text(json.dumps(provenance), encoding="utf-8")
        require(evidence.verify(evidence_dir, "v0.2.0", "stable") == [], "valid evidence fixture should verify")
        broken_path = evidence_dir / "SHA384SUMS"
        broken = broken_path.read_text(encoding="utf-8").replace(
            artifact_sha384.hex(), "0" * 96, 1
        )
        broken_path.write_text(broken, encoding="utf-8")
        require(bool(evidence.verify(evidence_dir, "v0.2.0", "stable")), "corrupt checksum should fail")
        broken_path.write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")
        manifest_path.unlink()
        require(bool(evidence.verify(evidence_dir, "v0.2.0", "stable")), "missing manifest should fail")

    workflow = (root / ".github/workflows/release.yml").read_text(encoding="utf-8")
    for needle in [
        "environment: release",
        "scripts/release/macos-signing.py setup --optional",
        "scripts/release/macos-signing.py cleanup",
        "MACOS_CERTIFICATE_P12_BASE64",
        "MACOS_CERTIFICATE_PASSWORD",
        "scripts/release/verify-release-evidence.py",
        "MACOS_SIGNING_ENABLED",
        "scripts/release/windows-signing.py setup --optional",
        "scripts/release/windows-signing.py cleanup",
        "WINDOWS_CERTIFICATE_PFX_BASE64",
        "WINDOWS_SIGNING_SUBJECT",
        "WINDOWS_SIGNING_ENABLED",
    ]:
        require(needle in workflow, f"release.yml missing {needle}")
    process_doc = (root / "docs/release-process.md").read_text(encoding="utf-8")
    for needle in [
        "MACOS_CERTIFICATE_P12_BASE64",
        "MACOS_CERTIFICATE_PASSWORD",
        "verify-release-evidence.py",
        "ephemeral keychain",
        "WINDOWS_CERTIFICATE_PFX_BASE64",
        "WINDOWS_CERTIFICATE_PASSWORD",
        "WINDOWS_SIGNING_SUBJECT",
        "ephemeral PFX",
    ]:
        require(needle in process_doc, f"docs/release-process.md missing {needle}")
    print("release-signing: macOS/Windows credential validation, evidence verification, and workflow checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
