#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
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

    with tempfile.TemporaryDirectory(prefix="quantlinks-release-evidence-") as temp:
        evidence_dir = pathlib.Path(temp)
        archive = evidence_dir / "quantlinks-linux-x86_64.tar.gz"
        artifact_bytes = b"test release artifact bytes"
        archive.write_bytes(artifact_bytes)
        (evidence_dir / f"{archive.name}.sha384").write_text("artifact checksum\n", encoding="utf-8")
        artifact_sha384 = hashlib.sha384(artifact_bytes).digest()
        sbom = {
            "bomFormat": "CycloneDX",
            "specVersion": "1.5",
            "version": 1,
            "metadata": {"tool": "test", "tool_version": "1"},
            "components": [
                {"type": "library", "name": "net-release", "version": "0.2.0", "licenses": [{"id": "AGPL-3.0-only"}]}
            ],
        }
        # net-release manifests digest the canonical compact SBOM serialization,
        # independent of the pretty-printed file representation.
        sbom_canonical_bytes = json.dumps(sbom, separators=(",", ":"), ensure_ascii=False).encode()
        sbom_bytes = (json.dumps(sbom, indent=2) + "\n").encode()
        manifest = {
            "schema_version": 1,
            "release_id": "v0.2.0",
            "counter": 1,
            "channel": "stable",
            "artifact_sha384": list(artifact_sha384),
            "full_release_hash": list(artifact_sha384),
            "delta": None,
            "sbom_sha384": list(hashlib.sha384(sbom_canonical_bytes).digest()),
        }
        manifest_path = evidence_dir / f"{archive.name}.unsigned-manifest.json"
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        (evidence_dir / "sbom.cdx.json").write_bytes(sbom_bytes)
        (evidence_dir / "cargo-deny.txt").write_text("advisories ok\n", encoding="utf-8")
        sigstore_bundle = {
            "mediaType": "application/vnd.dev.sigstore.bundle.v0.3+json",
            "verificationMaterial": {},
            "messageSignature": {"messageDigest": {"algorithm": "SHA2_256", "digest": "00"}},
        }
        signature_path = evidence_dir / "SHA384SUMS.sigstore.json"
        signature_path.write_text(json.dumps(sigstore_bundle), encoding="utf-8")
        hashed_files = sorted(
            path.relative_to(evidence_dir).as_posix()
            for path in evidence_dir.rglob("*")
            if path.is_file()
            and path.relative_to(evidence_dir).as_posix()
            not in {
                "provenance.json",
                "SHA384SUMS",
                "SHA384SUMS.sigstore.json",
                "cargo-deny.txt",
            }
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
        checksum_names = [line.split(None, 1)[1] for line in (evidence_dir / "SHA384SUMS").read_text(encoding="utf-8").splitlines() if line.strip()]
        require(all("/" not in name for name in checksum_names), "checksum names must be flattened release asset basenames")
        require(all("/" not in subject["name"] for subject in provenance["subject"]), "provenance subjects must be flattened release asset basenames")
        expected_upload_names = sorted([
            "SHA384SUMS",
            "SHA384SUMS.sigstore.json",
            "sbom.cdx.json",
            "provenance.json",
            "cargo-deny.txt",
            archive.name,
            f"{archive.name}.sha384",
            manifest_path.name,
        ])
        selected_names = sorted(path.name for path in evidence.select_upload_files(evidence_dir))
        require(
            selected_names == expected_upload_names,
            "upload selection must exclude internal payload trees and nested SHA384SUMS",
        )
        duplicate_paths = evidence.select_upload_files(evidence_dir) + [archive]
        require(
            archive.name in evidence.duplicate_upload_names(duplicate_paths),
            "duplicate release asset names must be detected",
        )
        tampered_manifest = dict(manifest)
        tampered_manifest["sbom_sha384"] = [0] * 48
        manifest_path.write_text(json.dumps(tampered_manifest), encoding="utf-8")
        require(bool(evidence.verify(evidence_dir, "v0.2.0", "stable")), "tampered sbom digest should fail")
        manifest_path.write_text(json.dumps(manifest), encoding="utf-8")
        broken_path = evidence_dir / "SHA384SUMS"
        broken = broken_path.read_text(encoding="utf-8").replace(
            artifact_sha384.hex(), "0" * 96, 1
        )
        broken_path.write_text(broken, encoding="utf-8")
        require(bool(evidence.verify(evidence_dir, "v0.2.0", "stable")), "corrupt checksum should fail")
        broken_path.write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")
        signature_path.write_text("not json\n", encoding="utf-8")
        require(bool(evidence.verify(evidence_dir, "v0.2.0", "stable")), "malformed Sigstore bundle should fail")
        signature_path.write_text(json.dumps(sigstore_bundle), encoding="utf-8")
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
        "--upload-list",
        "release-upload-files.txt",
        "MACOS_SIGNING_ENABLED",
        "sigstore/cosign-installer@",
        "cosign sign-blob",
        "SHA384SUMS.sigstore.json",
        "id-token: write",
    ]:
        require(needle in workflow, f"release.yml missing {needle}")
    process_doc = (root / "docs/release-process.md").read_text(encoding="utf-8")
    for needle in [
        "MACOS_CERTIFICATE_P12_BASE64",
        "MACOS_CERTIFICATE_PASSWORD",
        "verify-release-evidence.py",
        "ephemeral keychain",
        "cosign verify-blob",
        "SHA384SUMS.sigstore.json",
        "immutable release",
    ]:
        require(needle in process_doc, f"docs/release-process.md missing {needle}")
    print("release-signing: macOS credential validation, evidence verification, and workflow checks passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
