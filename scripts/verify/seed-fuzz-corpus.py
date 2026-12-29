#!/usr/bin/env python3
# SPDX-FileCopyrightText: 2026 quantlinks contributors
# SPDX-License-Identifier: AGPL-3.0-only
"""Seed deterministic fuzz corpus inputs for local and scheduled fuzz runs.

The seeds cover empty, boundary-sized, and structured header inputs for every
untrusted decoder/mutation target. Existing corpus entries are never deleted.
"""

import argparse
import hashlib
import pathlib


TARGETS = [
    "decode_access_inputs",
    "decode_air_framing",
    "decode_api_frames",
    "decode_auth_objects",
    "decode_blob_manifest",
    "decode_ceremony_bundle",
    "decode_config_inputs",
    "decode_contact_plan",
    "decode_dht_record",
    "decode_media_bundle",
    "decode_merkle_proof",
    "decode_network_wire",
    "decode_objects",
    "decode_parcel_frame",
    "decode_plugin_inputs",
    "decode_policy_bundle",
    "decode_raptorq_symbol",
    "decode_sync_objects",
    "decode_transport_control",
    "decode_tunnel_cell",
    "decode_update_objects",
    "decode_vpn_packets",
    "decode_web_objects",
    "decompress_blob",
    "mutate_quic_packets",
    "mutate_transport",
    "mutate_udp_datagrams",
    "open_record",
]

LENGTHS = [0, 1, 2, 4, 6, 8, 16, 32, 64, 128, 255, 512]
PREFIXES = [
    b"",
    b"\x00",
    b"\x01\x00",
    b"\xff" * 4,
    b"\xc0\x00\x00\x00\x01\x08\x06\xb8\x58\xec\x6f\x80\x45\x2b\x00\x00",
    b"quantlinks-fuzz-seed",
]


def seed_bytes(target: str, index: int, length: int, prefix: bytes) -> bytes:
    if len(prefix) >= length:
        return prefix[:length]
    needed = length - len(prefix)
    out = bytearray(prefix)
    counter = 0
    while len(out) < length:
        digest = hashlib.sha384(
            f"{target}:{index}:{counter}".encode("utf-8")
        ).digest()
        take = min(needed - (len(out) - len(prefix)), len(digest))
        out.extend(digest[:take])
        counter += 1
    return bytes(out[:length])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="fuzz/corpus")
    args = parser.parse_args()
    root = pathlib.Path(args.out)
    total = 0
    for target in TARGETS:
        directory = root / target
        directory.mkdir(parents=True, exist_ok=True)
        for index, (length, prefix) in enumerate(
            (length, PREFIXES[i % len(PREFIXES)])
            for i, length in enumerate(LENGTHS)
        ):
            path = directory / f"seed-{index:02d}"
            if not path.exists():
                path.write_bytes(seed_bytes(target, index, length, prefix))
                total += 1
    print(f"seed-fuzz-corpus: seeded {total} files across {len(TARGETS)} targets in {root}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
