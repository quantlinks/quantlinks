# Fuzz targets

Fuzz targets cover every untrusted wire/parser/state-machine boundary:
air-interface framing (RNode/KISS/HDLC/AX.25/BLE/serial/Pipe), VPN datagram
and TUN headers, CRDT sync logs/deltas/snapshots/checkpoints, update
manifests/counters/SBOM metadata, management API protobuf/JSON frames,
plugin WIT/manifest/resource boundaries, DNS/DHT/overlay wire objects,
media/parcel/resource-transfer/ceremony/transport objects, and **real `noq-proto` QUIC packet
and coalesced UDP datagram mutation** (`mutate_quic_packets`,
`mutate_udp_datagrams`).

Built with [`cargo-fuzz`](https://github.com/rust-fuzz/cargo-fuzz) (nightly
toolchain):

```sh
cargo install cargo-fuzz
python3 scripts/verify/seed-fuzz-corpus.py --out fuzz/corpus
cargo +nightly fuzz run decode_objects
cargo +nightly fuzz run mutate_quic_packets fuzz/corpus/mutate_quic_packets
```

`./scripts/verify/fuzz-smoke.sh` checks every target and runs deterministic
smoke corpora. `./scripts/verify/fuzz-long.sh` seeds deterministic boundary
inputs, runs bounded scheduled fuzzing, and the continuous-verification
workflow retains `fuzz/corpus` and `fuzz/artifacts` artifacts/caches.
Crashes and artifacts are written to `fuzz/artifacts/<target>/` and must be
committed with a regression test when fixed. Generated corpus directories are
not committed; seed inputs are reproducible from the repository script.
