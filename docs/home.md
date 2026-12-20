# quantlinks documentation

quantlinks is a cross-platform, post-quantum peer-to-peer network and service
stack. It unifies encrypted chat, direct file transfer, decentralized web
hosting, private and group VPNs, sandboxed services, and real-time or
asynchronous voice and video over one post-quantum identity, capability, and
transport substrate.

The same system is designed to run from broadband and fiber links down to
constrained 5 bps radio, optical, and store-and-forward links. Every path,
workload, capability, and policy decision is explicit about its envelope,
routing profile, wire cost, and authority.

## What you can do

- **Connect and collaborate:** direct peer messaging, file transfer, shared
  sites, group rooms, and media sessions with capability-scoped access.
- **Route by envelope:** QUIC multipath on broadband and fiber, compact mesh
  and garlic/onion routing for privacy, and asynchronous parcels on constrained
  or deep-space links.
- **Host services:** publish signed sites, run sandboxed plugins, persist CRDT
  rooms, and operate self-hostable relay, gateway, bootstrap, propagation,
  update, and telemetry roles.
- **Operate safely:** verify signed releases and updates, review redacted
  support bundles, inspect live diagnostics and OS metrics, and keep telemetry
  opt-in and disabled by default.

## Design principles

- **Post-quantum by default:** the strict CNSA 2.0 suite (ML-KEM-1024,
  ML-DSA-87, AES-256-GCM, SHA-384/SHA-512, LMS/XMSS release signing) with no
  classical-only wire fallback.
- **One identity and authority model:** capabilities, delegation, revocation,
  configuration, and policy share one provenance chain across roles and
  transports.
- **Explicit management plane:** one privileged daemon owns identity keys, TUN
  devices, sockets, and host routing while CLI, desktop, web, and plugins stay
  unprivileged clients behind the versioned local API.
- **Self-hostable commons:** every role ships in this repository with no vendor
  account, paid tier, mandatory relay, or open-core split.

Start with [Quick start](quickstart.md), review [Install](install.md), or read
the [User guide](user-guide.md) and [Operator guide](operator-guide.md). The
architecture specification and contributor documentation are linked from the
navigation.

> **Prototype notice:** builds are under active development and have not
> undergone an independent external security review.
