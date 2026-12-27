# quantlinks-net-overlay

Discovery and mesh routing foundations: E2+ Kademlia DHT records and
routing, single-attempt non-blocking unannounce, rendezvous/routing-profile
plumbing, Profile A direct multipath orchestration with relay fallback, and
Profile B compact spanning-tree mesh. The crate is sans-io: time, delivery,
and transport hooks are injected deterministically.

## DHT and records

- Mutable signed records live under `SHA-384("mutable-key" || publicKey)` with
  ML-DSA-87 signatures and strict monotonic `seq` counters; lower/equal
  sequences are rejected with `SeqRollback`.
- Immutable records derive their key from content (`SHA-384("immutable-key" ||
  value)`) and verify content-addressing on decode/store.
- `DhtNode::new`/`put_record`/`find_closest_peers` enforce the
  `HardCutoff::DhtDiscovery` envelope guard (E2+ only); E0/E1 fail closed.
- `RoutingTable` implements XOR-distance k-buckets with closest-peer lookup.
- `SignedPeerBinding` binds identity DID, short handle, direct/relay socket
  addresses, and sequence into a mutable DHT record.
- Namespaced mutable records use
  `SHA-384("mutable-key" || namespace || publicKey)` so one identity can
  publish independent signed records with separate sequence counters.
- `SignedServiceCatalog` carries bounded service descriptors (id, kind, label,
  locator, publication/expiry times) for one identity as a namespaced mutable
  DHT record. Descriptors are verified by signature, identity/handle binding,
  namespace, and strict monotonic sequence before use.

## Unannounce

`SuspendController` is a deterministic single-attempt `suspend()` state machine:
`begin_suspend` emits one request+deadline without blocking, rejects a second
attempt in the same cycle (no retries), times out via `advance`, and allows
standby/contact-window transitions immediately even while an attempt is in
flight.

## Rendezvous and Profile A

- `plan_rendezvous` selects targeted DHT (Profile A E2+), LAN multicast/IBSS
  (Profile B), or fails closed below cutoffs; flat global announce flooding is
  always forbidden.
- Profile A `select_profile_a_paths` scores direct E2+ paths by RTT, loss,
  bandwidth, ECN, and max-path limits; `select_profile_a_with_relay` falls back
  through a `RelayFallback` hook (default `LowestLatencyRelay`) when direct
  paths are unavailable.

## Profile B spanning-tree mesh

- Signed soft-state `MeshBeacon`s carry tree edges and neighbor link metrics;
  `MeshTreeCrdt` merges edges with LWW generation/rank ordering, retains
  generation highwater against stale resurrection, and prunes expiry.
- `choose_parent` performs link/hop-dependent parent selection with cycle
  avoidance; `MeshSimulation` runs deterministic churn, partition, and heal
  scenarios over signed beacons delivered only over active links.
- `greedy_route` routes greedily over the tree using tree distances;
  `LanMulticast` models receiver-driven multicast and IBSS delivery;
  `cgnat_policy`/`cgnat_relay_address` define symmetric-CGNAT parent relay
  fallback.

## Tests and fuzz

- `tests/phase8_overlay.rs`: DHT signature/seq rollback/immutable/cutoff tests,
  seq monotonicity property, routing table, unannounce timeout/transitions,
  peer-binding/rendezvous/Profile A/relay fallback, mesh routing/LAN/CGNAT, and
  churn/partition convergence simulation.
- `tests/phase31_service_descriptors.rs`: signed service catalog roundtrip,
  invalid/duplicate/oversized descriptor rejection, namespace binding,
  announcement/lookup delivery, and replayed sequence rejection.
- `tests/fuzz_smoke.rs` and `fuzz/fuzz_targets/decode_dht_record.rs`.


## Profile C privacy routing

- `privacy` provides `ProfileCPolicy`/`profile_c_policy` and
  `enforce_profile_c_session`: Profile C anonymous sessions require E2, disable
  0-RTT, disable DHT persistence, reject metadata-leaking announce/fallback, and
  make no cover-traffic claim.
- `GuardSet`/`GuardAllocator` keep long-lived guards separate from public
  floodfills and never reuse a guard across isolated anonymous sessions;
  `GuardSelectionHook`/`SubnetDiversityHook` provide Sybil/eclipse diversity
  hooks. `RandomizedBuildDelay` samples delays from an injectable `RandomSource`
  (`DeterministicRng` for tests).
- `F2fDarknet` restricts F2F mode to trusted DID allowlisted peers and verifies
  signed peer bindings.
- `tunnel` provides `TunnelCell`/`GarlicBundle` strict frame codecs,
  `SessionMux` multiplexing, the 3-hop `Tunnel` build/teardown state machine,
  `TunnelSimulation` for unidirectional traffic/dropped hops/telemetry, and
  `LatencyPolicy` exposed as policy/telemetry without an SLA.
- Threat-model residual risks (global passive correlation, no cover traffic,
  guard/Sybil limits) are documented in `docs/threat-model.md`. Fuzz target
  `decode_tunnel_cell` covers tunnel cell/frame parsing.

## Live RPC driver

`OverlayPacket` provides a bounded canonical datagram codec for DHT put/get/
value, targeted announce/unannounce, service catalog announcements, mesh
beacons, garlic tunnel cells, and revocation gossip. `OverlayDriver` dispatches
packets into the sans-io `DhtNode` and `MeshTreeCrdt` state, enforces E2+ DHT
cutoffs and E0 tunnel cutoffs, verifies records/beacons/bindings/service
catalogs, and queues outbound RPCs for the runtime transport loop.
