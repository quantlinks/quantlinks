# quantlinks-net-transport-io

Cross-platform UDP datapath, offload/batching, multi-flow connection sharding,
shared buffer pools, pacing/constrained-path hooks, and tokio/compio runtime
workers. This is an approved platform crate: small, documented `unsafe` blocks
wrap OS syscalls; plausible pure parts (buffer pool, pacing, sharding, offload
planning, runtime workers) are safe Rust.

## Platform drivers

| Platform | Datapath | Offload / batching | Fallback |
| --- | --- | --- | --- |
| Linux | `sendmsg`/`recvmsg` with `sendmmsg`/`recvmmsg` batches | `UDP_SEGMENT` GSO coalescing and `UDP_GRO` receive splitting; optional compio `io_uring` capability probe (feature `compio`, kernel >= 5.6) | Individual `sendto`/`recvmsg` when `sendmmsg`/`recvmmsg` or GSO/GRO is unavailable or rejected at runtime |
| Windows | Overlapped `WSASendMsg`/`WSARecvMsg` resolved via `WSAIoctl` and completed through IOCP | IOCP completion port; URO/USO explicitly disabled with `UDP_RECV_MAX_COALESCED_SIZE=0` and `UDP_SEND_MSG_SIZE=0` | Per-packet completion fallback; unsupported option errors tolerated on older Windows |
| macOS/BSD | `sendmsg`/`recvmsg` only | None (conservative plan) | N/A (no undocumented `sendmsg_x`/`recvmsg_x`) |

Every driver binds through `PlatformDriver::bind(addr, &SocketConfig)`, reports
`OffloadCapabilities`, resolves a graceful `OffloadPlan` via
`OffloadPlan::resolve`, and implements the `UdpDriver` trait.

## Sharding and workers

- `BulkFlowSet` binds one independent local UDP socket per shard and stripes
  deterministic chunks round-robin across distinct destination connections.
  `worker_slots()` assigns a distinct worker slot per connection so packet/AEAD
  work can be isolated across cores.
- `BufferPool` provides cloneable fixed-size pooled buffers for multi-queue
  worker threads.
- `WorkerPool` provides synchronous per-worker OS thread hooks for VPN/queue
  handlers.
- `ControlPlane` runs the control plane on tokio (validation, tuning refresh,
  liveness, shutdown) while `select_bulk_worker` chooses the optional Linux
  compio `io_uring` completion worker (`compio` feature) for disk-to-socket bulk
  paths, with synchronous fallback elsewhere.

## Socket tuning, pacing, and constrained paths

- `SocketBuffers` selects 8 MiB standard, 16 MiB high-BDP, or 1 MiB constrained
  buffers; `rmem_max_guidance()` returns the matching Linux sysctl guidance.
- `TokenBucketPacer` is deterministic with injected millisecond time.
- `ConstrainedPathInputs` and `ConstrainedDecision` shrink windows to 64 KiB,
  shrink socket buffers, and adjust pacing from queue-delay, loss, ECN, low
  bandwidth, or proto constrained signals.
- `TransportPolicy` preserves BBR/CUBIC, ECN, and pacing pass-through from
  `net-transport-proto` and validates tuning via `TransportConfig` construction.

## Live QUIC, DoQ, and UDP reactor

- `LiveEndpoint`/`LiveConnection` wrap a real `noq` endpoint over OS UDP with
  TLS 1.3 (rustls + aws-lc-rs, no `ring`), enforced ALPN planes, stream framing,
  and RFC 9221 datagrams. `build_*_config` applies `TransportTuning` to the live
  QUIC stack.
- `LiveDoqClient` implements `net_resolver::DoqQueryBackend` over real
  DNS-over-QUIC streams with explicit root certificates, ALPN `doq`, bounded
  per-step timeouts, and strict DNS message framing.
- `UdpReactor` couples any `UdpDriver` to a `DatagramHandler` with bounded
  receive/transmit batches and idle/backpressure metrics.
- `tests/phase26_live_transport.rs`, `phase26_doq.rs`, and
  `phase26_two_process.rs` exercise loopback handshakes, ALPN rejection,
  stream/datagram I/O, local DoQ collector exchange, and two-process CLI
  server/client communication.

## Tests and benchmark

- `tests/phase6.rs`: loopback driver batch send/receive (IPv4/IPv6), offload
  fallback planning, sharding with distinct local sockets/workers, pacing and
  constrained-path policy, buffer pool reuse, worker isolation, tokio control
  plane, and std UDP interop.
- `tests/compio.rs` (Linux + `compio` feature): disk-to-socket compio worker
  transfer, skipping cleanly when `io_uring` is blocked by seccomp.
- `tests/netns.rs`: Linux namespace/netem tooling probe (skips without user
  namespaces or `tc`); `scripts/netns-smoke.sh` runs a root netns veth transfer
  with `netem delay 20ms loss 2%`.
- `examples/throughput_smoke.rs`: non-gating loopback throughput baseline
  recorded in [BASELINE.md](BASELINE.md).
