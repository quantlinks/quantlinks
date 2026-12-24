# quantlinks-net-transport-proto

Deterministic sans-io session engine on top of `noq-proto 1.7.0` (published
crate, `default-features = false`, `rustls-aws-lc-rs`; no `ring`).

- **ALPN planes**: control, chat, blobs, web, media, VPN datagrams are separate
  `Plane` values and ALPN byte strings; policy filters allowed planes.
- **Session engine**: version negotiation, auth-mode policy (raw public key,
  self-signed X.509 wrapper, application-level did:key control stream),
  3x RFC 9000 anti-amplification budget for large PQ flights, constrained
  profile chain caps/resumption preference, certificate compression hook, E0
  handshake rejection, and suite-floor/envelope downgrade rejection through
  `net-envelope::NegotiatedTranscript`.
- **Capability binding**: `ControlFrame::CapabilityInvocation` carries a signed
  `net-auth::InvocationBinding` bound to the TLS exporter hash and active path.
  Resumption and path migration clear the bound capability so path-A authority
  never persists on path B without re-evaluation.
- **0-RTT guards**: only idempotent blob range requests are admitted, only on
  E2+, only when enabled, never on Profile C/anonymous sessions, with a nonce
  replay cache; capability/CRDT/chat/resolver/control operations are rejected.
- **Transport tuning**: `TransportTuning` builds a `noq-proto::TransportConfig`
  with BBR3 (CUBIC fallback), multipath path count, observed-address/QAD hooks,
  datagram buffers, and constrained/high-BDP stream windows (8–16 MiB).
- **qlog snapshots**: deterministic `QlogEvent` JSON snapshots via `insta`
  (`tests/snapshots/transport__session_events.snap`).
- **Tests/fuzz**: deterministic handshake/resumption/migration/multipath/time
  tests, 0-RTT property tests, `tests/fuzz_smoke.rs` deterministic corpus, and
  `fuzz/fuzz_targets/decode_transport_control.rs` / `mutate_transport.rs`.

The crate is sans-io: it forbids `std::fs`, `std::net`, `std::env`, and
`std::time` (enforced by ast-grep). OS sockets/offload live in
`net-transport-io`.
