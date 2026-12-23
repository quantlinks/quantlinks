# Private and group VPNs

quantlinks VPN datagrams use RFC 9221 QUIC datagrams over the authenticated
VPN ALPN plane and ML-DSA-87 identity auth on E1+ links. Overlay traffic never
uses the host default route: only authorized overlay prefixes are installed,
and the kill switch is bound to tunnel liveness.

![Network surface with VPN settings and provenance](../assets/screenshots/network-vpn.png "Network surface and VPN settings")

## Configure VPN and routes

1. Open **Network** to review effective `network.*`, `routing.*`, `resolver.*`,
   and `vpn.*` keys with their provenance chain.
2. Stage the desired TOML patch and use **Plan configuration → review →
   confirm → Apply**. Example keys:

```toml
[vpn]
enabled = true
kill_switch = true
split_tunnel = false
dns_mode = "split"
routes = ["0200::/7", "fd00::/8"]
```

3. Toggle **Kill switch** on Network only stages `vpn.kill_switch`; it never
   applies immediately. When enabled, non-tunnel traffic is blocked while the
   tunnel is down and host firewall state is repaired on reconnect.
4. Use **Resolver leak test** on Diagnostics or `netctl leak-test` after
   changing VPN or resolver settings.
5. Inspect **Fast-path tunnels** on Diagnostics for authenticated QUIC
   sessions (session, path, remote, TUN attachment/MTU, datagram counters).

![Fast-path tunnel diagnostics](../assets/screenshots/diagnostics-tunnels.png "Fast-path tunnels diagnostics")

## Capability model for groups

Self-certifying prefixes (IPv6 `0200::/7` derived from public keys, DN42-style
IPv4 `172.20.0.0/14` `/27` segments, and `fd00::/8` `/48`–`/64` segments) are
bound to a group root. Prefix forwarding requires a verified pq-UCAN
`vpn/forward` chain to that group root and honors revocation gossip.

Platform capabilities are reported honestly: Linux requires
`CAP_NET_ADMIN` for TUN; macOS requires a utun device (split tunneling needs a
Network Extension entitlement/notarization); Windows requires the
architecture-matched Wintun DLL (split tunneling needs a signed WFP callout).
Unsupported split-tunnel builds report `Unavailable`.

## Current workflow boundary

The low-level path pieces are implemented and covered by tests: TUN platform
abstraction, VpnDatagram transport and MTU clamp, prefix authorization,
route isolation, kill switch, journal restore, leak probe, fast-path QUIC/TUN
bridge, and a CLI rendezvous primitive:

```sh
netctl --state-dir "$STATE" --role desktop fastpath-rendezvous begin \
  --candidate 198.51.100.10:4433 --relay 198.51.100.20:4433 --json
netctl --state-dir "$STATE" --role desktop leak-test --json
```

There is **not yet** a turnkey user-facing two-site VPN setup flow: group
creation/invites, `vpn/forward` issuance, and session start/TUN attachment are
not exposed as one CLI/UI workflow. Until that control-plane workflow lands
(tracked hardening work), treat this guide as configuration and diagnostics
for the implemented primitives, not a click-through site-to-site installer.
VPN/TUN workloads are rejected on E0 and field-relay roles. See
[networking-guide.md](../networking-guide.md#vpn-routes-and-kill-switch).
