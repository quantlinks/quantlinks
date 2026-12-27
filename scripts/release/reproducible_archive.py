#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Create deterministic tar.gz or zip archives with fixed metadata."""

import gzip
import io
import os
import pathlib
import sys
import tarfile
import zipfile

FIXED_EPOCH = int(os.environ.get("SOURCE_DATE_EPOCH", "0") or "0")
ZIP_DATE = (1980, 1, 1, 0, 0, 0)


def files(root: pathlib.Path, exclude: pathlib.Path) -> list[pathlib.Path]:
    return sorted(
        path for path in root.rglob("*") if path.is_file() and path.resolve() != exclude
    )


def file_mode(path: pathlib.Path, relative: str) -> int:
    if relative.startswith("bin/") or relative.endswith(".sh") or (path.stat().st_mode & 0o111):
        return 0o755
    return 0o644


def tar_gz(source: pathlib.Path, output: pathlib.Path) -> None:
    entries = files(source, output)
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("wb") as raw:
        with gzip.GzipFile(filename="", mode="wb", fileobj=raw, compresslevel=9, mtime=0) as gz:
            with tarfile.open(fileobj=gz, mode="w", format=tarfile.USTAR_FORMAT) as archive:
                for path in entries:
                    relative = path.relative_to(source).as_posix()
                    info = archive.gettarinfo(str(path), arcname=relative)
                    info.uid = 0
                    info.gid = 0
                    info.uname = ""
                    info.gname = ""
                    info.mtime = FIXED_EPOCH
                    info.mode = file_mode(path, relative)
                    with path.open("rb") as handle:
                        archive.addfile(info, handle)


def zip_archive(source: pathlib.Path, output: pathlib.Path) -> None:
    entries = files(source, output)
    output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path in entries:
            relative = path.relative_to(source).as_posix()
            info = zipfile.ZipInfo(relative, date_time=ZIP_DATE)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = file_mode(path, relative) << 16
            info.create_system = 3
            archive.writestr(info, path.read_bytes())


def main() -> int:
    if len(sys.argv) != 4 or sys.argv[1] not in {"tar", "zip"}:
        print("Usage: reproducible_archive.py <tar|zip> <source-dir> <output>", file=sys.stderr)
        return 2
    source = pathlib.Path(sys.argv[2]).resolve()
    output = pathlib.Path(sys.argv[3]).resolve()
    if not source.is_dir():
        print(f"error: source directory {source} does not exist", file=sys.stderr)
        return 1
    if sys.argv[1] == "tar":
        tar_gz(source, output)
    else:
        zip_archive(source, output)
    print(f"wrote deterministic archive {output}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
