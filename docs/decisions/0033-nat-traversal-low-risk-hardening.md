# 0033 — NAT traversal low-risk hardening and rejected implementations

- **Status:** accepted; implemented candidate address policy, bounded rendezvous
  expiry, allocation-gated relay availability, and documentation of rejected
  NAT-traversal designs
- **Date:** 2026-12-24
- **Deciders:** maintainers / owner

## Context

The fast-path NAT rendezvous flow in `net-fastpath` and `node-daemon` lets peers
exchange UDP candidates through a relay/coordinator, optionally probe direct
candidates, and fall back to an encrypted relay path. Reviewing possible
improvements found several tempting additions that would create new security
exposure: reflection/amplification, UDP SSRF against internal hosts, open
relays, presence tracking, address correlation, and forced relay downgrade.
Those additions must not be introduced, and existing low-risk gaps should be
closed without adding sockets, listeners, or packet types.

## Decision

Keep NAT traversal strictly local and bounded:

- Validate candidate and relay addresses before storing, confirming, or probing
  them. Reject unspecified, multicast, broadcast, reserved, documentation, and
  port-zero addresses; deduplicate candidates; reject loopback for remote
  peer-supplied addresses unless the exchange is explicitly loopback-bound.
- Bound rendezvous exchanges with a TTL (default 60 s, maximum 300 s) and prune
  expired exchanges before use so stale candidate lists cannot be probed later.
- Set `relay_available` only after a `RelayAllocated` message confirms an
  allocation; an address merely appearing in an Offer or Answer is not proof
  that a relay path exists.
- Document rendezvous messages as unauthenticated until the QUIC ML-DSA-87
  handshake completes; do not claim signed offers.
- Record rejected implementations below so future changes do not reintroduce
  them without a security design.

## Rejected implementations

- **Passive UDP punch responder / unauthenticated echo:** would be an open UDP
  reflector and amplification primitive keyed on a plaintext session id, plus a
  liveness/port oracle. Rejected.
- **Simultaneous open or QUIC-Initial probing triggered by unauthenticated
  rendezvous data:** padded 1200-byte Initials sent to attacker-chosen
  addresses are a reflection/amplification vector and enable path-validation
  churn. Rejected.
- **Probing peer-supplied candidates with no address policy:** enables UDP SSRF
  and internal scanning against loopback, link-local, multicast, broadcast, or
  reserved addresses; candidates must pass validation before any send.
  Rejected.
- **Peer-supplied relay addresses or always-warm relay/multipath:** exposes
  traffic metadata to the relay and lets an attacker force traffic through a
  chosen relay. Rejected.
- **Automatic demotion to relay on unauthenticated signals (loss, ICMP):**
  allows a censor or on-path attacker to downgrade traffic onto a relay path.
  Rejected.
- **Trusting QUIC observed-address reports as authoritative candidates:**
  attackers can report arbitrary addresses to induce probes at victims or
  internal hosts, or misreport NAT type to influence path policy. Rejected.
- **Publishing observed public addresses in DHT or long-term-identity signed
  bindings:** creates persistent location correlation and address harvesting.
  Rejected.
- **Long-term-identity-signed rendezvous offers for LAN/DHT discovery:**
  broadcasts a stable identifier for presence tracking and exposes expensive
  ML-DSA-87 signature verification to unsolicited packets (CPU DoS). Rejected.
- **LAN multicast/broadcast auto-discovery without proof and rate limits:**
  spoofed offers fan out probes and leak presence and topology on untrusted
  links. Rejected.
- **Self-hosted "stateless" UDP forwarder:** open relay/reflector abuse unless
  every packet is authorized and quota-bound; still exposes metadata. Rejected.
- **Automatic NAT-type classification from peer reports driving
  `cgnat_policy`/path selection:** manipulable policy downgrade. Rejected.
- **Same-socket punching as a standalone change:** requires authenticated
  exchange-bound candidates and an address policy first; deferred, not
  low-risk.

## Consequences

### Positive

- Remote-supplied candidates can no longer steer probes at unsafe addresses.
- Expired or abandoned rendezvous exchanges cannot be probed or confirmed.
- Relay fallback status reflects an actual allocation rather than a hint.
- Future work has an explicit list of designs rejected for security reasons.

### Negative / costs

- Operators must obtain a `RelayAllocated` message before `relay_available`
  reports true.
- Loopback peer candidates require an explicitly loopback-bound exchange
  (principally local tests).
- Discovery, responder, forwarder, and observed-address improvements remain
  unimplemented until a security design addresses their abuse cases.

### Follow-ups

- If signed rendezvous is revisited, use ephemeral per-session keys or a MAC
  derived from an authenticated channel with expiry, freshness, and peer
  binding.
- Any future responder, forwarder, or discovery mechanism requires explicit
  abuse-case tests before acceptance.

## Alternatives considered

- **Add a lightweight STUN-like responder and automatic discovery:** rejected
  for the amplification, open-reflector, and privacy exposure above.
- **Ship the full direct/relay optimization set at once:** rejected; only the
  bounded validation, lifecycle, and accuracy changes are low risk enough to
  land without new protocol surface.
