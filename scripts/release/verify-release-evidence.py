#!/usr/bin/env python3
"""Verify release evidence checksums, provenance, SBOM, and manifest templates."""

import argparse
import hashlib
import json
import pathlib
import sys


ARCHIVE_SUFFIXES = (".tar.gz", ".zip", ".deb", ".rpm", ".dmg", ".exe", ".msi", ".pkg")
UPLOAD_FILES = (
    "SHA384SUMS",
    "SHA384SUMS.sigstore.json",
    "sbom.cdx.json",
    "provenance.json",
    "cargo-deny.txt",
)
UPLOAD_ARTIFACT_SUFFIXES = ARCHIVE_SUFFIXES + (".unsigned-manifest.json", ".sha384")
UPLOAD_PLATFORM_DIRS = ("release-linux", "release-macos", "release-windows")
EXCLUDED_FROM_HASH_LISTS = {
    "provenance.json",
    "SHA384SUMS",
    "SHA384SUMS.sigstore.json",
    "cargo-deny.txt",
}


def fail(errors: list[str], message: str) -> None:
    errors.append(message)


def select_upload_files(evidence_dir: pathlib.Path) -> list[pathlib.Path]:
    """Select flattened GitHub release assets, excluding internal payload trees."""
    selected = [evidence_dir / name for name in UPLOAD_FILES]
    for platform_name in UPLOAD_PLATFORM_DIRS:
        platform_dir = evidence_dir / platform_name
        if not platform_dir.is_dir():
            continue
        selected.extend(
            path
            for path in sorted(platform_dir.iterdir())
            if path.is_file() and path.name.endswith(UPLOAD_ARTIFACT_SUFFIXES)
        )
    return selected


def duplicate_upload_names(paths: list[pathlib.Path]) -> dict[str, list[pathlib.Path]]:
    by_name: dict[str, list[pathlib.Path]] = {}
    for path in paths:
        by_name.setdefault(path.name, []).append(path)
    return {name: values for name, values in sorted(by_name.items()) if len(values) > 1}


def canonical_sbom_digest(sbom: dict) -> bytes | None:
    """Hash the canonical CycloneDX serialization used by net-update manifests."""
    if not isinstance(sbom, dict):
        return None
    try:
        metadata = sbom.get("metadata")
        canonical = {
            "bomFormat": sbom["bomFormat"],
            "specVersion": sbom["specVersion"],
            "version": sbom["version"],
            "metadata": (
                None
                if metadata is None
                else {"tool": metadata["tool"], "tool_version": metadata["tool_version"]}
            ),
            "components": [
                {
                    "type": component["type"],
                    "name": component["name"],
                    "version": component["version"],
                    "licenses": [{"id": license_entry["id"]} for license_entry in component["licenses"]],
                }
                for component in sbom["components"]
            ],
        }
    except (KeyError, TypeError):
        return None
    encoded = json.dumps(canonical, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    return hashlib.sha384(encoded).digest()


def digest(path: pathlib.Path, algorithm: str) -> str:
    hasher = hashlib.new(algorithm)
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def verify(evidence_dir: pathlib.Path, release_id: str, channel: str) -> list[str]:
    errors: list[str] = []
    files = sorted(path for path in evidence_dir.rglob("*") if path.is_file())
    relative_files = {path.relative_to(evidence_dir).as_posix(): path for path in files}
    if not files:
        return ["evidence directory contains no files"]

    for required in ("sbom.cdx.json", "provenance.json", "SHA384SUMS", "cargo-deny.txt"):
        path = evidence_dir / required
        if not path.is_file() or path.stat().st_size == 0:
            fail(errors, f"missing or empty required evidence file: {required}")
    if errors:
        return errors

    signature_path = evidence_dir / "SHA384SUMS.sigstore.json"
    if signature_path.is_file():
        try:
            bundle = json.loads(signature_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            fail(errors, f"invalid SHA384SUMS.sigstore.json: {error}")
            bundle = {}
        if not isinstance(bundle, dict):
            fail(errors, "SHA384SUMS.sigstore.json must be a JSON object")
        else:
            media_type = bundle.get("mediaType")
            if not isinstance(media_type, str) or "sigstore.bundle" not in media_type:
                fail(errors, "SHA384SUMS.sigstore.json is missing a Sigstore bundle mediaType")
            if not isinstance(bundle.get("verificationMaterial"), dict):
                fail(errors, "SHA384SUMS.sigstore.json is missing verificationMaterial")
            if not isinstance(bundle.get("messageSignature"), dict):
                fail(errors, "SHA384SUMS.sigstore.json is missing messageSignature")

    try:
        sbom = json.loads((evidence_dir / "sbom.cdx.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        fail(errors, f"invalid sbom.cdx.json: {error}")
        sbom = {}
    if not isinstance(sbom, dict):
        fail(errors, "sbom.cdx.json must be a JSON object")
        sbom = {}
    if sbom.get("bomFormat") != "CycloneDX" or sbom.get("specVersion") != "1.5":
        fail(errors, "sbom.cdx.json must be CycloneDX 1.5")
    components = sbom.get("components")
    if not isinstance(components, list) or not components:
        fail(errors, "sbom.cdx.json must contain components")
    elif any(
        not isinstance(component, dict)
        or not isinstance(component.get("name"), str)
        or not isinstance(component.get("version"), str)
        for component in components
    ):
        fail(errors, "sbom.cdx.json contains invalid component entries")
    sbom_digest_expected = canonical_sbom_digest(sbom)
    if sbom_digest_expected is None:
        fail(errors, "sbom.cdx.json is missing fields required for canonical hashing")

    try:
        provenance = json.loads((evidence_dir / "provenance.json").read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as error:
        fail(errors, f"invalid provenance.json: {error}")
        provenance = {}
    if provenance.get("_type") != "https://in-toto.io/Statement/v1":
        fail(errors, "provenance.json must be an in-toto Statement v1")
    if provenance.get("predicateType") != "https://slsa.dev/provenance/v1":
        fail(errors, "provenance.json must use SLSA provenance v1")
    predicate = provenance.get("predicate")
    external: dict[str, object] = {}
    if isinstance(predicate, dict):
        build = predicate.get("buildDefinition")
        if isinstance(build, dict):
            external_parameters = build.get("externalParameters")
            if isinstance(external_parameters, dict):
                external = external_parameters
    if release_id and external.get("release_id") != release_id:
        fail(errors, f"provenance release_id {external.get('release_id')!r} != {release_id!r}")
    if channel and external.get("channel") != channel:
        fail(errors, f"provenance channel {external.get('channel')!r} != {channel!r}")

    subjects = provenance.get("subject")
    subject_map: dict[str, dict] = {}
    if not isinstance(subjects, list) or not subjects:
        fail(errors, "provenance.json must contain subjects")
    else:
        for subject in subjects:
            if not isinstance(subject, dict) or not isinstance(subject.get("name"), str):
                fail(errors, "provenance subject entry is malformed")
                continue
            name = subject["name"]
            if name in subject_map:
                fail(errors, f"duplicate provenance subject {name}")
            subject_map[name] = subject

    sums: dict[str, str] = {}
    for line_number, line in enumerate(
        (evidence_dir / "SHA384SUMS").read_text(encoding="utf-8").splitlines(), 1
    ):
        if not line.strip():
            continue
        parts = line.split(None, 1)
        if len(parts) != 2 or len(parts[0]) != 96:
            fail(errors, f"SHA384SUMS:{line_number} malformed line")
            continue
        checksum, name = parts[0], parts[1].strip()
        if name in sums:
            fail(errors, f"SHA384SUMS duplicate entry {name}")
        sums[name] = checksum

    expected_names = set(relative_files) - EXCLUDED_FROM_HASH_LISTS
    for name in sorted(expected_names - set(sums)):
        fail(errors, f"SHA384SUMS missing {name}")
    for name, checksum in sorted(sums.items()):
        path = relative_files.get(name)
        if path is None:
            fail(errors, f"SHA384SUMS lists missing file {name}")
            continue
        actual = digest(path, "sha384")
        if actual != checksum:
            fail(errors, f"SHA384SUMS mismatch for {name}")
        subject = subject_map.get(name)
        if subject is None:
            fail(errors, f"provenance missing subject {name}")
            continue
        digests = subject.get("digest")
        if not isinstance(digests, dict):
            fail(errors, f"provenance subject {name} missing digest")
            continue
        if digests.get("sha384") != actual:
            fail(errors, f"provenance sha384 mismatch for {name}")
        if digests.get("sha256") != digest(path, "sha256"):
            fail(errors, f"provenance sha256 mismatch for {name}")
    for name in sorted(set(subject_map) - set(sums)):
        fail(errors, f"provenance lists file not in SHA384SUMS: {name}")

    for relative, path in sorted(relative_files.items()):
        if relative.endswith(".signed-manifest.json") or relative.endswith(".sig"):
            continue
        is_archive = relative.endswith(ARCHIVE_SUFFIXES)
        manifest_suffix = ".unsigned-manifest.json"
        if is_archive and not (path.parent / f"{path.name}{manifest_suffix}").is_file():
            fail(errors, f"missing unsigned manifest template for {relative}")
    for relative in sorted(relative_files):
        if not relative.endswith(".unsigned-manifest.json"):
            continue
        artifact_relative = relative[: -len(".unsigned-manifest.json")]
        artifact_path = relative_files.get(artifact_relative)
        if artifact_path is None:
            fail(errors, f"unsigned manifest has no matching artifact: {relative}")
            continue
        try:
            manifest = json.loads(relative_files[relative].read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError) as error:
            fail(errors, f"invalid manifest {relative}: {error}")
            continue
        if manifest.get("schema_version") != 1:
            fail(errors, f"{relative} schema_version must be 1")
        if release_id and manifest.get("release_id") != release_id:
            fail(errors, f"{relative} release_id mismatch")
        if channel and manifest.get("channel") != channel:
            fail(errors, f"{relative} channel mismatch")
        if not isinstance(manifest.get("counter"), int) or manifest.get("counter", 0) < 1:
            fail(errors, f"{relative} counter must be positive")
        artifact_digest = manifest.get("artifact_sha384")
        actual_digest = list(bytes.fromhex(digest(artifact_path, "sha384")))
        if artifact_digest != actual_digest:
            fail(errors, f"{relative} artifact_sha384 does not match artifact")
        if manifest.get("full_release_hash") != artifact_digest:
            fail(errors, f"{relative} full_release_hash does not match artifact_sha384")
        sbom_digest = manifest.get("sbom_sha384")
        if not isinstance(sbom_digest, list) or len(sbom_digest) != 48:
            fail(errors, f"{relative} sbom_sha384 must be a 48-byte digest list")
        elif sbom_digest_expected is not None and sbom_digest != list(sbom_digest_expected):
            fail(errors, f"{relative} sbom_sha384 does not match sbom.cdx.json")
    return errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--evidence-dir", required=True)
    parser.add_argument("--release-id", default="")
    parser.add_argument("--channel", default="", choices=["", "stable", "beta", "nightly"])
    parser.add_argument("--upload-list", default="")
    args = parser.parse_args()
    evidence_dir = pathlib.Path(args.evidence_dir)
    if not evidence_dir.is_dir():
        print(f"release-evidence: error: missing evidence directory {evidence_dir}", file=sys.stderr)
        return 1
    errors = verify(evidence_dir, args.release_id, args.channel)
    if errors:
        print("release-evidence: failed", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    if args.upload_list:
        upload_paths = select_upload_files(evidence_dir)
        missing = [path for path in upload_paths if not path.is_file()]
        duplicates = duplicate_upload_names(upload_paths)
        if missing or duplicates:
            print("release-evidence: failed to select upload files", file=sys.stderr)
            for path in missing:
                print(f"  - missing upload file: {path}", file=sys.stderr)
            for name, paths in duplicates.items():
                rendered = ", ".join(str(path) for path in paths)
                print(f"  - duplicate release asset name {name}: {rendered}", file=sys.stderr)
            return 1
        pathlib.Path(args.upload_list).write_text(
            "".join(f"{path}\n" for path in upload_paths), encoding="utf-8"
        )
    print("release-evidence: checksums, provenance, SBOM, and manifest templates verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
