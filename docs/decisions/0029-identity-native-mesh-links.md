# 0029 — Identity-native mesh and link layer, wire-incompatible with Reticulum

- **Status:** accepted; implementation in progress — link handshake/sessions with retransmission and timeouts, internal single-radio interface registry, role-scoped flood filtering, periodic scoped announces, and airtime-gated radio sends landed (multi-interface config/UI, regional presets, automatic discovery/link setup, role-scoped per-neighbour queues, and NAT/relay rendezvous remain open; see [mesh-links-design.md](../mesh-links-design.md))
- **Date:** 2026-12-21
- **Deciders:** maintainers / owner

## Context

quantlinks has working RNode/KISS serial modems, post-quantum identities,
airtime policy, parcels, FEC, DTN custody, QUIC and VPN primitives, but no live
layer joining them. The only radio messaging path uses display-name endpoints,
raw parcel frames, static UDP peers, and a bridge that bypasses airtime
enforcement. Reticulum-style use — plug in a radio, discover peers, route across
multiple hops, exchange data, and open high-speed peer paths — is not available.

The goal is to provide the same jobs as Reticulum on quantlinks' own
post-quantum, identity-native stack. Communicating with existing RNS/LXMF/rncp
peers is a separate objective and would change the design.

## Decision

Build one interface-agnostic mesh and link layer owned by the daemon:

- an interface registry with typed capabilities and scoped routing roles;
- identity-derived endpoints and discovery hints that do not place full
  post-quantum keys or signatures in a single constrained announce;
- authenticated session establishment before data is accepted, with paired E0
  nodes continuing to use the off-air ratchet;
- a packet plane with scoped announces, expiring path tables, deduplicated
  forwarding, hop limits, and policy-gated airtime for every transmission;
- a common link API with constrained links (reliable framing, FEC, resumable
  resources) and fast links (QUIC streams and datagrams with quantlinks
  authentication);
- direct QUIC peer paths with relay-coordinated hole punching, encrypted relay
  fallback, and TUN integration.

Reticulum wire formats are not implemented. The existing cross-envelope
messaging bridge remains a prototype and is not exposed as the secure radio
mesh entry point.

## Consequences

### Positive

- One identity, routing, and link model serves messages, files, content, and
  VPN traffic.
- Radio and IP paths share addressing and security semantics without forcing
  QUIC or interactive workloads onto constrained links.
- Direct peer paths reduce dependence on public hubs; relays cannot read data.
- Existing investment in parcels, DODAG, airtime, QUIC, and TUN is reused.

### Negative / costs

- Several new protocol and runtime components are required before the first
  usable mesh slice exists.
- Relay operation and NAT traversal add operational complexity and abuse
  controls.
- No interoperability with Reticulum applications.
- Large post-quantum announcements force a discovery-hint plus authenticated
  session model rather than Reticulum's signed-announce model.

### Follow-ups

- Settle packet headers, endpoint address derivation, and link handshake wire
  formats in implementation ADRs before freezing them.
- Add virtual-time, PTY modem, hardware, NAT, and negative authorization tests.
- Keep the proposed deployment plan in
  [mesh-links-design.md](../mesh-links-design.md) current as stages land.

## Alternatives considered

- **Embed or wrap rsReticulum:** gives immediate parity but introduces classical
  cryptography, a second identity and routing stack, and defeats the
  post-quantum design goal.
- **Implement RNS wire compatibility:** requires adopting Reticulum addressing,
  announce, link, and application protocols; incompatible with the strict suite
  and wire-budget goals.
- **Extend the existing messaging bridge:** display-name addressing, static
  peers, and plaintext framing cannot provide authenticated multi-hop mesh or
  arbitrary link workloads.
