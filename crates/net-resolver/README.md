# quantlinks-net-resolver

Split-DNS resolver with local per-peer zones, per-tunnel scoped resolvers and
search domains, explicit clearnet DoQ upstreams, local cache restrictions, and
resolv.conf/platform-equivalent ownership with restore/repair hooks.

## Zones and scoping

- `PeerZone` stores canonicalized per-peer records (`A`/`AAAA`/`TXT`);
  `canonical_name` validates and lowercases names.
- `ResolverConfig` combines peer zones, per-tunnel `ScopedResolver`s bound to
  explicit `DoqUpstream`s, per-tunnel `SearchDomain`s, and explicit clearnet
  DoQ upstreams.
- `SplitDnsResolver::plan_query` and `resolve` select local zone, scoped DoQ,
  or explicit clearnet DoQ; there is no host DNS fallback path. Tunnel queries
  never inherit another tunnel's scoped resolver and fail closed with
  `NoUpstream` when no explicit upstream exists. Resolver traffic on E0 air is
  rejected with `E0AirForbidden`.
- `ResolverCache` accepts population only from `Ceremony` or `E1Plus`; `E0Air`
  population is rejected. Cache entries honor virtual-time expiry.

## resolv.conf ownership

`ResolvConfManager` takes ownership of `/etc/resolv.conf` or the platform
equivalent (`EtcResolvConf`, `MacOsScopedResolver`, `WindowsNrpt`) for tunnel
lifetime via the sandboxed `ResolvConfBackend` trait: it saves the original,
writes rendered search domains/local stub nameserver/DoQ upstream comments,
restores on end, and repairs after crash. `InMemoryResolvConfBackend` is the
deterministic test backend.

## DNS wire codec

`encode_query` and `decode_response` implement strict RFC 1035 wire encoding
and response parsing for A/AAAA/TXT records with bounds checks, compression
pointer loop/depth limits, NXDOMAIN handling, and RCODE validation. Live DoQ
transport is provided by `net-transport-io::LiveDoqClient` using this codec.

## Tests

- `tests/phase13_resolver.rs`: local zones/names, split-DNS scoping and
  no-host-DNS tunnel resolution, cache source/expiry, resolv.conf
  begin/end/repair, and an ignored privileged Linux netns integration test.
