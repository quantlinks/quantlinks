# 0004 — Platform UDP drivers and runtime split for `net-transport-io`

- **Status:** accepted
- **Date:** 2026-12-17
- **Deciders:** maintainers

## Context

The datapath needs a cross-platform UDP implementation for QUIC Multipath bulk flows and
future VPN datagrams. Linux offers GSO/GRO and batched `sendmmsg`/`recvmmsg`
with an optional `io_uring` path, Windows offers overlapped `WSASendMsg`/
`WSARecvMsg` with IOCP but defaults to coalescing offloads, and macOS exposes
only `sendmsg`/`recvmsg` on the stable ABI (the `_x` variants are undocumented).
Workspace policy allows `unsafe` only in approved platform crates and requires
every unsafe block to carry a documented `SAFETY` justification.

## Decision

- All OS socket syscalls live behind `UdpDriver` in `net-transport-io`'s
  platform modules (`platform/linux.rs`, `platform/bsd.rs`,
  `platform/windows.rs`), with a safe standard-library fallback for other
  targets.
- Linux uses `sendmmsg`/`recvmmsg` with runtime fallback to per-packet
  `sendto`/`recvmsg`, probes `UDP_SEGMENT` and `UDP_GRO`, coalesces equal-size
  same-destination runs into GSO `sendmsg` with a `UDP_SEGMENT` cmsg, and splits
  GRO receives using the kernel-supplied stride. Any runtime rejection disables
  that feature and falls back gracefully.
- Optional compio `io_uring` support is feature-gated (`compio` feature on Linux
  only) and capability-probed via kernel version and `io_uring_setup`; a failed
  probe or seccomp denial reports the capability as unavailable.
- Windows creates an IOCP, associates the overlapped standard-library socket,
  resolves `WSASendMsg`/`WSARecvMsg` through `WSAIoctl`, waits on completions
  with cancellable timeouts, and explicitly disables URO/USO with
  `UDP_RECV_MAX_COALESCED_SIZE=0` and `UDP_SEND_MSG_SIZE=0`.
- macOS/BSD uses only `sendmsg`/`recvmsg`; `sendmsg_x`/`recvmsg_x` are never
  used.
- The control plane uses tokio; bulk disk-to-socket paths choose the compio
  completion worker when available and fall back to synchronous workers.
  Multi-flow sharding uses one independent socket and worker slot per
  connection.
- Pacing, constrained-path window shrink, socket buffer sizing, and transport
  tuning validation remain deterministic and pure; no wall-clock-dependent test
  thresholds are used.

## Consequences

- No new crypto or native TLS dependencies are introduced (`cargo deny` remains
  authoritative).
- `net-transport-io` is listed in the ast-grep `no-unsafe-outside-platform-crates`
  allowlist; every unsafe block in the crate requires a `SAFETY` comment and is
  kept small and local to syscall boundaries.
- Platform CI on Linux, macOS, and Windows exercises compilation and loopback
  tests; Linux additionally compiles the optional compio feature. `scripts/netns-smoke.sh`
  provides the root netns loss/latency integration check.
