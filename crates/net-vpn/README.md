# quantlinks-net-vpn

Approved platform crate for cross-platform Layer 3 VPN support. Small,
documented `unsafe` blocks wrap OS TUN syscalls in `platform.rs`; every unsafe
block carries a `SAFETY` comment.

## Platform TUN and capabilities

- `PlatformCapabilities::detect()` reports OS, privilege requirement, macOS
  utun 4-byte header behavior, Wintun embed feature status, and the honest
  split-tunneling tier/availability (`LinuxPolicyRouting`,
  `MacOsNetworkExtensionEntitlement`, `WindowsWfpCallout`, or `Unavailable`).
- `TunDevice` abstracts Layer 3 TUN; `MockTun` is the deterministic test
  device; `PlatformTun` opens Linux `/dev/net/tun` or macOS
  `com.apple.net.utun_control` and returns typed privilege/unavailable errors.
  `MacOsUtunCodec` strips/adds the macOS 4-byte family header. On Windows with
  the `wintun-embed` feature, `PlatformTun` dynamically loads an
  architecture-matched `wintun.dll`, creates an adapter/ring session, and maps
  ring read/write/close errors into typed VPN errors. Privileged TUN open tests
  are `#[ignore]`d and skip cleanly in CI.

## VPN transport and addressing

- `VpnDatagram` and `VpnTransport` model RFC 9221 unreliable QUIC datagrams
  over an authenticated session, enforce the E1+ `TunWorkload` cutoff, require
  the `VpnDatagrams` ALPN plane and ML-DSA-87 raw public-key auth, clamp MTU to
  576..=1400, and expose pacing (`TokenBucketPacing`) and BBR-like
  (`BbrCongestionHook`) hooks.
- `select_vpn_path` selects direct Profile A or Profile B CGNAT mesh fallback
  from `NatType`/`CgnatFallback`.
- `VpnPrefix` covers self-certifying `0200::/7` IPv6 addresses derived from
  public keys, DN42-style `172.20.0.0/14` `/27` IPv4 segments, and
  `fd00::/8` `/48`–`/64` IPv6 segments.

## Authorization, kill switch, isolation, leak probe

- `authorize_prefix_chain` verifies a pq-ucan delegation chain to a group root
  and requires a `vpn/forward` capability covering the route prefix;
  `RevocationGossip`/`InMemoryRevocationGossip` carry short-lived revocation
  lists and revoked/expired/unauthorized prefixes are rejected.
- `KillSwitchController` is default-on and binds firewall state to tunnel
  liveness (Up -> `BlockNonTunnel`; Down/Degraded -> `BlockAll`; disabled ->
  `PermitAll`).
- `RouteIsolationGuard` rejects default-route overrides and non-overlay routes;
  `StateJournal`/`VpnRuntimeState` provide crash reconciliation hooks; the
  `LeakTestProbe` reports kill-switch, route-isolation, and resolver-scoping
  checks to diagnostics.

## Tests

- `tests/phase13_vpn.rs`: platform/TUN codec, transport/MTU/hooks/CGNAT
  fallback, prefixes, prefix UCAN/revocation gossip, kill switch/route
  isolation/journal/leak probe, and an ignored privileged TUN probe.
