# Non-gating loopback throughput baseline

Recorded 2026-12-17 on:

- Host: Apple Silicon (`aarch64-apple-darwin`), macOS Darwin 27.3.0
- Toolchain: `rustc 1.100.1` (pinned in `rust-toolchain.toml`)
- Command: `cargo run --release -p quantlinks-net-transport-io --example throughput_smoke`

Result:

```text
throughput_smoke: packets=20000/20000 elapsed_ms=3798.69 throughput_mib_s=6.03 packets_per_sec=5265
```

The smoke benchmark is lockstep send/receive loopback over 1,200-byte payloads
in batches of 32 with high-BDP socket buffers and offload probing enabled. It
has no assertions on wall-clock thresholds and is not part of CI gating; it
exists to make regressions visible during development.
