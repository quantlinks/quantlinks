# quantlinks threat model notes

This document records explicit residual risks and non-claims for the
implemented routing/privacy foundations. It is updated alongside privacy
features; see the architecture whitepaper for the full system model.

## Profile C garlic/onion routing (Phase 9)

- **Model:** Profile C uses unidirectional 3-hop tunnels (separate outbound and
  inbound paths), garlic bundling for multiplexed stream cloves, and session
  multiplexing over tunnels. Tunnel build/teardown is a sans-io state machine
  with ordered per-hop acknowledgements.
- **Latency is policy/telemetry, not an SLA:** `LatencyPolicy` exposes expected
  per-hop latency ranges with `sla_guaranteed = false`. Tunnel simulation
  telemetry counts sent/delivered/dropped cells. No latency or throughput
  guarantee is made and latency must be surfaced to callers as policy/telemetry.
- **Global passive adversary residual correlation:** a global passive adversary
  that observes traffic on all links can still perform timing, volume, and
  packet-count correlation attacks against tunnel paths. Profile C reduces
  first-hop knowledge and isolates guards but does not defeat a global passive
  observer.
- **No cover-traffic claim:** Profile C does not implement cover traffic, mix
  batching, or padding schedules in this phase; no traffic-analysis-resistance
  guarantee beyond what is stated is claimed. `ProfileCPolicy` explicitly records
  `cover_traffic_claimed = false`.
- **Guard isolation:** long-lived guards are separated from public floodfills;
  guard assignment for isolated anonymous sessions never reuses a guard across
  sessions by construction, and subnet-diversity hooks provide a Sybil/eclipse
  mitigation checkpoint. Residual risks remain: an adversary that controls
  guard candidates before selection, compromises a chosen guard, or observes
  endpoint timing can still degrade anonymity; guard rotation selection policy
  and deployment diversity are operational responsibilities.
- **No metadata-leaking fallback:** anonymous Profile C sessions require E2
  broadband and disable 0-RTT, DHT persistence, LAN announce, targeted DHT
  announcement, and flat global flooding. Dropped hops in a tunnel cause cell
  loss rather than falling back to direct/metadata-leaking paths.
- **Friend-to-friend darknets (F2F):** F2F mode only authorizes peers on the
  explicit trusted-DID allowlist; non-allowlisted signed peers are rejected.
  Trust in allowlisted peers is explicit and out of scope for anonymity
  guarantees between friends.

## Explicit non-goals in Phase 9

- Cover traffic/mix batching research, mobile UI, and relay deployment tooling
  are out of scope for this phase.
- Residual timing/volume correlation under a global passive adversary and
  guard compromise/Sybil selection risks are documented rather than claimed
  solved.
