#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Generate deterministic SHA-384 checksums and SLSA v1 provenance JSON."""

import argparse
import hashlib
import json
import pathlib


def digest(path: pathlib.Path, algorithm: str) -> str:
    hasher = hashlib.new(algorithm)
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            hasher.update(chunk)
    return hasher.hexdigest()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--artifact-dir", required=True)
    parser.add_argument("--output-dir", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--ref", required=True)
    parser.add_argument("--channel", required=True, choices=["stable", "beta", "nightly"])
    parser.add_argument("--release-id", required=True)
    parser.add_argument("--workflow-run", default="local")
    args = parser.parse_args()

    artifact_dir = pathlib.Path(args.artifact_dir)
    output_dir = pathlib.Path(args.output_dir)
    output_dir.mkdir(parents=True, exist_ok=True)
    files = sorted(
        path
        for path in artifact_dir.rglob("*")
        if path.is_file()
        and path.relative_to(artifact_dir).as_posix() not in {"provenance.json", "SHA384SUMS", "cargo-deny.txt"}
    )
    if not files:
        parser.error("artifact directory contains no files")

    subjects = []
    checksum_lines = []
    for path in files:
        relative = path.relative_to(artifact_dir).as_posix()
        sha384 = digest(path, "sha384")
        sha256 = digest(path, "sha256")
        subjects.append({"name": relative, "digest": {"sha384": sha384, "sha256": sha256}})
        checksum_lines.append(f"{sha384}  {relative}")

    provenance = {
        "_type": "https://in-toto.io/Statement/v1",
        "subject": subjects,
        "predicateType": "https://slsa.dev/provenance/v1",
        "predicate": {
            "buildDefinition": {
                "buildType": "https://quantlinks.dev/release/v1",
                "externalParameters": {
                    "channel": args.channel,
                    "release_id": args.release_id,
                    "source": {
                        "repository": "https://github.com/quantlinks/quantlinks",
                        "commit": args.commit,
                        "ref": args.ref,
                    },
                },
                "internalParameters": {
                    "workflow_run": args.workflow_run,
                    "reproducible": True,
                    "release_signing": "offline-hsm-mldsa87-lms-xmss",
                },
                "resolvedDependencies": [
                    {
                        "uri": f"git+https://github.com/quantlinks/quantlinks@{args.commit}",
                        "digest": {"gitCommit": args.commit},
                    }
                ],
            },
            "runDetails": {
                "builder": {"id": "https://github.com/quantlinks/quantlinks/.github/workflows/release.yml"},
                "metadata": {
                    "invocationId": args.workflow_run,
                    "startedOn": "deterministic-from-source-epoch",
                },
            },
        },
    }

    (output_dir / "provenance.json").write_text(
        json.dumps(provenance, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    (output_dir / "SHA384SUMS").write_text("\n".join(checksum_lines) + "\n", encoding="utf-8")
    print(f"wrote {output_dir / 'provenance.json'} and {output_dir / 'SHA384SUMS'}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
