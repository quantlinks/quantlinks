# Linux packaging notes

- `../systemd/quantlinks-netd.service`: installs under `/usr/bin/netd` or a
  distro package path; requests only `CAP_NET_ADMIN`.
- `build-release.sh`: reproducible release staging. `WITH_COMPIO=1` additionally
  builds the Linux-only `net-transport-io/compio` `io_uring` completion worker;
  runtime capability probing falls back to synchronous workers when `io_uring`
  is unavailable or blocked by seccomp.
- GSO/GRO and batched `sendmmsg`/`recvmmsg` are runtime-probed by
  `net-transport-io`; rejection falls back to per-packet sends/receives without
  lowering cryptographic policy.
