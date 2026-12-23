# Identity-native mesh, fast links, telemetry, and support sharing

> **Status:** partially implemented; this document is the target design and
> the table below tracks which stages have landed and what remains open. The
> current build implements the control plane contracts, telemetry consent and
> authenticated ingest core, private support-inbox transport and authorized
> agent-read paths, mesh link handshake/session runtime with retransmission and
> pending timeouts, an internal single-radio interface registry, periodic
> scoped announces, airtime-gated radio transmission, virtual-time mesh
> routing, constrained resumable resource transfers, fast-path QUIC TUN bridge
> lifecycle, rotating unlinkable credential primitives, bounded export-queue
> primitives, sender-side share package helpers, and diagnostics/UI visibility.
> Remaining follow-ups include multi-interface configuration/UI and regional
> radio presets, automatic RNode discovery/link setup and role-scoped
> per-neighbour queues, general NAT rendezvous/hole-punching, node-side
> telemetry export/submission clients and unlinkable enrollment UX, sender-side
> private sharing UI/CLI and transport binding, delegation inbox enqueue, and
> full paired remote administration. The decisions are recorded in ADRs
> [0029](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0029-identity-native-mesh-links.md)
> through [0032](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0032-schema-driven-control-plane.md). See
> [Using the app](app-guide.md) for current user workflows.

## Goal

Make quantlinks useful as an independent alternative to Reticulum for the jobs
people use Reticulum for, without adopting Reticulum's wire formats:

1. attach an RNode or compatible modem, form a multi-hop mesh automatically, and
   exchange messages and resources using quantlinks identities and security;
2. establish authenticated high-speed peer paths for streams, file transfer,
   and VPN tunnels, using direct QUIC when possible and a relay when not;
3. configure and observe everything through a first-class web UI and API, with
   documentation generated from the same schema;
4. keep telemetry off by default, authenticated whenever it leaves the node,
   and publish public telemetry only through an explicit, minimized projection;
5. let a user privately share a reviewed support bundle with an authorized
   developer inbox, including access by an authorized support agent.

The design prioritizes security and speed: no new unauthenticated listeners, no
plaintext application data at relays, no dependency from packet forwarding on
the UI or telemetry, and no per-packet asymmetric cryptography.

## Non-goals

- Wire compatibility with Reticulum, LXMF, rncp, or other RNS applications. A
  compatibility adapter would be a separate product.
- Running QUIC, TUN, live media, or high-rate file transfer over an E0 radio
  link. Radio links support small asynchronous messages and resumable resources.
- A built-in telemetry collector, public leaderboard, or third-party analytics
  endpoint. Telemetry is configured by the node owner.
- Guaranteed delivery, latency, or anonymity. Relay fallback protects
  confidentiality and authenticity, not traffic-analysis resistance.

## Current gaps and implemented slices

Implemented and covered by tests/UI:

- Identity-native mesh link handshake and ratcheted sessions with hello
  retransmission and pending-handshake timeouts, learned path diagnostics
  (`mesh_paths`), daemon message/resource forwarding over `Link` frames,
  periodic scoped announces, an internal single-radio interface registry with
  role-scoped flood filtering, and virtual-time multi-hop mesh tests.
- Airtime-gated daemon radio transmission: automatic mesh/messaging bridge and
  resource sends pass through the signed regulatory profile and persisted
  airtime ledger; emergency stop now stops the frame-transport and radio
  workers.
- Constrained chunked resource transfer coordination with persistent resume
  state and Diagnostics progress cards.
- Fast-path QUIC session lifecycle and cooperative TUN datagram bridge with
  Diagnostics session/TUN counters and emergency-stop shutdown.
- Consent-gated telemetry: owner-scoped grant/revoke, authenticated collector
  core with rotating unlinkable credential primitives, threshold-suppressed
  public datasets, bounded HTTP ingest service, daemon lifecycle/status, and a
  bounded export queue that purges immediately on revoke.
- Private support sharing: encrypted signed packages, signed invite/grant
  transport, a sender-side share package helper, persisted inbox policy/reader
  grants, one-time bundle reads with untrusted-content agent envelopes, and
  Diagnostics UI controls.

Remaining gaps before the full design lands:

- The daemon links mesh link sessions and the fast-path TUN bridge, and has an
  internal registry derived from the single `[radio]` config, but there is no
  multi-interface config/action/UI, in-band regional radio preset setup,
  automatic three-node RNode discovery/link setup, or role-scoped per-neighbour
  queues yet.
- The live cross-envelope messaging worker sends raw parcel frames over
  configured UDP peers and an attached modem. Display-name endpoints, static
  UDP peers, and the raw radio bridge remain prototype paths rather than the
  full identity-addressed secure radio mesh entry point. Link/interface
  configuration UI and public API surfaces remain follow-ups.
- `net-transport-io` contains a live QUIC endpoint, `net-vpn` contains TUN and
  tunnel policy, and `net-overlay` contains path-selection and signed peer
  binding logic; the daemon composes fast-path QUIC/TUN sessions, and
  rendezvous wire messages exist in `net-fastpath`/`net-overlay`, but general
  NAT traversal, hole punching, and relay rendezvous are not yet exposed as a
  one-step daemon workflow.
- The reference telemetry collector accepts unauthenticated local HTTP OTLP for
  development and `quantlinks-telemetry-ingest` implements authenticated public
  ingestion with an interim admin token; rotating unlinkable credential
  primitives exist, but node-side export/public-submission runtimes, collector
  TLS/proxy and revocation runbooks, and the ingest config/CLI surface remain
  open before exposing public ingestion outside tests/local operation.
- Support bundles are prepared, reviewed, written locally, and exposed through
  support-inbox/agent APIs and the Diagnostics card; a sender-side share helper
  exists, but the interactive "share privately" UI/CLI and transport binding
  (QR/code verification, transfer progress, receipts) and dedicated runbooks
  remain follow-ups.
- The pending capability delegation inbox is in-memory and has a daemon enqueue
  method but no public API action, persistence, or live enqueue path yet.
- Remote paired-device administration is specified but local loopback web admin
  with per-launch credentials remains the only enabled administration mode.

## Architecture

### Three planes

- **Data plane:** interfaces, path routing, links, resource transfer, and QUIC
  tunnels. It must not depend on the web UI or telemetry.
- **Control plane:** typed configuration and action API, capability
  authorization, plan/apply/rollback, and audit. The web UI and CLI are both
  clients; neither gets privileged shortcuts.
- **Telemetry plane:** typed records with privacy classifications, local
  diagnostics, authenticated private export, and separately constructed public
  datasets. Export never runs on the packet hot path.

Sans-io protocol state machines stay in library crates. The daemon owns
identity custody, sockets, serial ports, TUN devices, policy enforcement, and
persistence.

### Interfaces and endpoints

Replace the single E0 radio modem role with an interface registry. Each
interface declares type, MTU, estimated rate, cost, half-duplex or broadcast
behavior, and a routing role (`local`, `relay`, or `uplink`). Supported classes
start with RNode serial, KISS serial, UDP/QUIC direct, LAN discovery, and a
relay client; BLE and RNode TCP can follow.

Applications address identity-derived endpoints, never display names, IP
addresses, or interface names. A destination address is bound to a public-key
identity and includes enough randomness or length to make collisions
negligible. Existing key, DID, handle, and pq-UCAN machinery is reused.

### Radio packet mesh

A new packet header carries destination endpoint, source endpoint, hop limit,
packet type, and route metadata. Parcels and link frames travel inside it, so
relays cannot read application data.

- Neighbours discover each other with scoped announces. Interface roles bound
  propagation; there is no global flat flood.
- Nodes maintain an expiring path table with metrics. Path requests and
  responses reuse DODAG/Trickle concepts on radio and DHT records only on E2+
  paths. Forwarding deduplicates packets and enforces hop limits and rate
  limits.
- Ordinary connected meshes work without a signed contact plan. Contact plans
  remain for scheduled or disconnected DTN links. Custody queues messages for
  an unreachable peer and drains them when a path appears.
- Every transmission, including forwarded traffic, passes through the airtime
  ledger, LBT/backoff, regulatory policy, and per-neighbour queues.
- Radio configuration ships with signed regional presets, so a user chooses a
  region and radio profile instead of constructing a policy bundle by hand.

Full ML-DSA-87 keys and signatures do not fit in one LoRa announce. Announces
are therefore discovery hints only. Before any data is accepted, peers
establish an authenticated ML-KEM session through a multi-frame exchange and
then use symmetric ratchets. Nodes paired by the existing off-air ceremony keep
the zero-asymmetric-on-air E0 mode. This preserves post-quantum security while
keeping announcements small.

### Links, resources, and path capabilities

One `Link` API exposes request/response, reliable streams, and datagrams.
Capabilities come from the selected path:

| Path | Messages | Resources/files | Streams | TUN/media |
| --- | --- | --- | --- | --- |
| E0 radio | Store-and-forward parcels | Chunked, resumable, FEC; small bundles only | No | Refused |
| E1 narrowband | Direct or queued | Reliable chunked resource | Small streams | Refused |
| E2/E3 IP | Direct | QUIC streams, resumable | Yes | Yes via QUIC datagrams |

A constrained link runs over radio frames or parcels with selective
retransmission, small windows, and FEC. A fast link uses QUIC streams and
datagrams with quantlinks identity authentication at the application layer.
Messages, blobs, sites, and VPN traffic bind to these APIs instead of creating
their own transports.

### High-speed peer paths

A path manager in the daemon uses the existing live QUIC endpoint and TUN
implementation:

1. discover a peer on the LAN or through a configured relay;
2. exchange signed peer bindings and observed addresses through the relay;
3. attempt direct UDP hole punching and establish authenticated QUIC;
4. fall back to forwarding encrypted QUIC packets through the relay when NAT
   prevents a direct path;
5. measure RTT, loss, and throughput and expose direct or relayed status.

Relays forward ciphertext only. Direct paths are always preferred; relay
fallback exists for reachability, not as the default data path. The DHT is an
optional discovery source later, not a prerequisite for first use.

## Telemetry and privacy

Telemetry egress is opt-in. Local diagnostics needed to operate a node stay on
the device and are controllable from the UI.

| Category | Default | Who can read it | Protection |
| --- | --- | --- | --- |
| Local diagnostics | On-device | Local operator | Loopback/IPC and per-launch token |
| Private export | Off | Configured collector/operator | Mutual node/collector authentication, scoped expiring capability, signed batches |
| Public telemetry | Off, separate dataset | Anyone, by design | Authenticated submission, unauthenticated public read |
| Support bundle | Manual, one-off | Named recipient | Reviewed package, end-to-end encryption, explicit grant |

Private export is pushed to an operator-configured collector. The node verifies
the collector identity and the collector verifies the node. Batches are signed,
scoped, replayed-protected, and encrypted in transit. Reading exported data
requires a separate operator capability. Unauthenticated network telemetry
endpoints are never introduced; the current local OTLP collector remains
loopback-only and development-oriented.

Public telemetry is publication, not sharing with a trusted party. It is built
from a fixed public-safe projection:

- allowed: software version, platform family, interface/radio class and band,
  bucketed uptime, peer-count buckets, path types, delivery counters, and an
  optional coarse geographic cell;
- forbidden: node or peer identities, public keys, callsigns, hostnames, IP
  addresses, SSIDs, service names, GPS coordinates, message or file metadata,
  content, logs, qlog, and per-peer activity;
- timing is coarsened and delayed to avoid presence tracking;
- publication is anonymous by default: nodes sign with a rotating telemetry key
  and submit using single-use unlinkable enrollment credentials, so the
  collector can reject unauthorized submissions without learning which
  authorized node sent a batch;
- aggregates suppress small cells and operator breakdowns below a threshold to
  prevent differencing and inference.

An owner-scoped capability is required to enable export or publication, with
step-up authentication and an exact payload preview. Changing scope requires
new consent. Enabling never backfills old data. Disabling purges queued
batches immediately. The UI states that published aggregates cannot be
recalled, and lists every egress destination, data scope, identity, and last
send with one-click revocation.

## Web control plane

The local web UI stays loopback-only with the per-launch credential and strict
origin checks. Remote administration is off by default; when enabled it uses a
separately bound authenticated listener, paired device credentials such as
passkeys, and short-lived scoped capabilities.

Required surfaces:

- **Network:** interface setup with regional radio presets, relays, discovered
  peers, selected routes with hop/RTT/rate estimates, links, transfers, and
  direct-versus-relayed tunnels.
- **Services:** messages, files, content, and VPN controls.
- **Telemetry and privacy:** local diagnostics, private export, public
  publication, and collector hosting.
- **Security:** identities, paired devices, capabilities, sessions, revocation,
  and administrative audit records.
- **Settings and diagnostics:** schema-driven forms, plan/apply results,
  restart requirements, logs, and support bundles.
- **Support:** inbox creation, invite verification, received bundles, reader
  grants, retention, and audit.

One schema drives configuration validation, API types, UI fields, CLI help, and
generated settings documentation. A completeness gate fails if a setting or
action lacks UI metadata, a privacy class where applicable, or documentation.
Secrets are write-only. The server enforces authorization; hiding a control in
the UI is never a security boundary. Event-driven, coalesced updates and
bounded read models keep the UI from disturbing active transfers.

## Private support sharing

A support bundle sent to a developer is a user-directed encrypted resource, not
telemetry export.

A developer publishes a scoped **support inbox**: a receive endpoint with its
own identity, transfer endpoints, size limits, retention, and signed invite.
Submission and reading are separate permissions:

- an invite lets a user submit to the inbox; the user still grants the named
  developer access to one specific bundle;
- only a local or paired-device reader with `support.inbox.read` can open
  bundles; submission never implies reading access.

The user prepares and reviews the bundle locally, then chooses **Share
privately**, verifies the developer identity through a short code or QR check,
and authorizes the transfer with step-up authentication. A random bundle key
encrypts content with per-chunk AEAD; the key is wrapped to the developer's
ML-KEM key and the manifest is signed by the user. The inbox stores ciphertext
with quotas, expiry, retention, and audit. A relay or propagation node can hold
the encrypted package for later collection but cannot decrypt it.

A grant is scoped to one bundle, one recipient, one download, size, and expiry.
The user may revoke before download. After decryption, copies cannot be erased
and forwarding cannot be prevented cryptographically; the UI says so. A
developer cannot request hidden fields or remote access. If more data is needed,
the user prepares another bundle.

Developers may grant an agent client, CLI, or MCP bridge a scoped, expiring
capability to list and read bundles. Bundle contents are untrusted input: an
agent may summarize, search, and triage, but instructions inside logs or
messages never authorize tool calls. Configuration changes, replies, and file
operations need separate capabilities and normal user approval. When an agent
uses a third-party model, reading a bundle sends content to that provider; the
UI discloses this before the grant. Decryption keys stay in the local daemon.

The implemented setup flow uses the Diagnostics **Support inbox** card (or the
`netctl support-inbox` commands): create an invite for a reader id with a
verification code and lifetime, authorize readers with explicit scopes such as
`list,read`, list bundles as an authorized reader, and read a bundle to obtain
the untrusted-content agent envelope. A dedicated standalone support identity,
QR/code verification UX, and transfer progress/receipts remain follow-ups. See
[observability-guide.md](observability-guide.md) and
[Using the app](app-guide.md#support-inbox).

## Speed requirements

- Telemetry uses per-worker counters and sampled snapshots. Export batches
  asynchronously and drops statistics under backpressure instead of delaying
  packets.
- The UI never waits on data-plane locks in the packet path.
- Asymmetric cryptography is confined to session establishment; packets use
  AEAD with symmetric ratchets. Sessions cache and resume.
- Direct QUIC paths are preferred; relays are fallback. Avoid redundant
  encapsulation.
- Proposed gates, fixed after baseline measurement: enabling telemetry changes
  tunnel throughput by less than 1% and p99 added latency by less than 100 µs on
  reference hardware; UI idle load is negligible.

## Step 0: affected-only CI

Before protocol work, make pull-request feedback proportional to the change.
A first-stage `changes` job runs `scripts/ci/affected.py` to classify changed
files. For Rust, it builds the workspace dependency graph from `cargo metadata`
and selects changed packages plus their reverse-dependency closure. Path rules
select documentation, UI, desktop, live-E2E, system-integration, fuzz,
verification, Kani, sanitizer, privileged-network, whitepaper, and shell lanes.

Changes to root manifests, toolchains, lint scripts, or the selector force the
full suite; workflow changes select shell/verification and node-daemon lanes.
Full validation still runs on pushes to `main`, nightly,
merge queues, manual dispatch, and PRs labeled `ci:full`. Release tags run the
release guard workflow, not the complete CI suite. A single required
`ci-required` fan-out check fails on any failed or cancelled lane and accepts
skipped lanes only from deliberate selection. Branch protection should require
that check.

The local pre-commit hook uses the same selection for staged files, so commits
do not pay the full-suite cost unless shared configuration changed. Local
changed mode runs the always-on scanners and affected local gates; the
CI-only desktop, live-E2E, system-integration, fuzz, sanitizer, and
privileged-network lanes still run in pull-request CI. The selector has fixture
tests for docs-only, dependency closure, manifest, workflow, UI, fuzz, and
whitepaper changes. Every later stage adds its new crates, test paths, schemas,
and UI surfaces to the lane map as part of its exit gate.

## Delivery stages

| Stage | Deliverables | Status | Exit gate |
| --- | --- | --- | --- |
| Step 0. Affected CI | Change classifier, conditional workflow lanes, required fan-out check, full-suite schedule/override, changed pre-commit, selector tests, contributor docs | Implemented | Docs-only selects only docs; affected Rust packages and dependents run; shared changes run full; full suite remains on main/nightly |
| 0. Contracts | These ADRs; telemetry schema and privacy classes; capability scopes; performance baselines; threat-model update | Partial: ADRs, action/schema metadata, privacy classes, and threat-model updates landed; baseline-dependent performance gates remain proposals | Every new field has validation, privacy class, capability, and UI metadata; insecure prototype messaging is fenced off from radio mesh use |
| 1. Control plane | Capability authentication, plan/apply/rollback, complete API, local web shell, generated forms, audit log, paired remote administration | Partial: auth, plan/apply, schema-driven API/forms, audit, loopback admin, telemetry/support controls, delegation enqueue method landed; paired remote administration and delegation public enqueue/persistence are open | Negative authorization tests pass; UI and CLI exercise the same API |
| 2. RNode mesh slice | Interface registry, radio presets, discovery, path routing, multi-hop authenticated messaging, store-and-forward; interface/peer/route UI; local metrics; docs | Partial: link handshake/sessions with retransmission/timeouts, learned paths, daemon routing/forwarding, periodic announces, internal single-radio registry, role-scoped flood filtering, airtime-gated radio send, and virtual-time multi-hop tests landed; multi-interface config/UI, automatic RNode discovery/presets, link setup, role-scoped per-neighbour queues, and link UI are open | Three RNodes discover automatically; A messages C through B; B cannot read it; offline delivery works; airtime limits hold |
| 3. Constrained links | Reliable links, resumable resources, backpressure; transfer UI; metrics; docs | Partial: resumable resource chunk transfer, persistence, diagnostics, and virtual-time tests landed; public transfer API/UI, bulk-over-message priority, and live radio interruption/resume hardware validation are open | Multi-hop radio transfer survives interruption and resumes; bulk traffic yields to messages |
| 4. Fast path and tunnels | Authenticated QUIC endpoint, relay rendezvous, hole punching, relay fallback, stream transfer, TUN/VPN; tunnel UI; metrics; docs | Partial: authenticated fast-path session lifecycle, cooperative TUN datagram bridge, rendezvous wire types/state machine, and diagnostics landed; daemon NAT rendezvous/hole-punching/relay-fallback workflow and public API/UI are open | NATed peers connect directly when possible, fall back to relay, and sustain measured high throughput; LoRa paths refuse tunnels |
| 5. Telemetry and support sharing | Private authenticated collector, public ingestion and aggregates, consent UI, support inbox, private share flow, agent reader capability | Partial: consent UI/API, collector core with rotating unlinkable credential primitives, bounded public ingest, export queue/purge primitive, support inbox, sender share helper, agent read envelope, and UI controls landed; node export/submission runtimes, ingest config/CLI, sender-side private share UX/transport binding, and runbooks remain open | No unauthenticated writes or private reads; public payloads pass schema and inference tests; unauthorized bundle reads fail; disabling purges queued data |
| 6. Hardening | Hardware matrix, fuzzing, independent security review, load/soak tests, localization, release docs | Partial: fuzz/property/sanitizers/soaks/localization exist; board matrix, independent security review, human translation review, and measured performance gates are open | Security findings resolved; performance gates met; operator runbooks tested |

Documentation, web UI coverage, local telemetry, and tests are part of each
stage's exit gate, not follow-up work. Generated settings and API references
come from the schemas. Architecture and privacy documents cover the link model,
interface roles, telemetry classes, public dataset schema, collector operation,
support sharing, and agent authorization. Runbooks cover collector compromise,
credential revocation, public-data correction, and disabling publication.

## Acceptance scenarios

- Plug an RNode into three machines, choose a regional preset in the UI, and
  send a message from A to C through B without static peers or contact plans.
  B cannot read the message; C receives it after a temporary outage; all
  transmissions obey the airtime policy.
- Transfer a small bundle over a two-hop radio path, interrupt it, and resume.
  On a fast path, transfer the same content over QUIC and measure throughput.
- Connect two NATed peers, observe a direct path when punching succeeds and an
  encrypted relay path when it does not, and carry a TUN session over the
  established link.
- Attempt unauthorized collector submission, private telemetry read, support
  inbox read, and configuration change. All fail and are audited. An authorized
  agent can read a granted bundle but cannot execute instructions embedded in
  it.
- Compare telemetry disabled and enabled on the reference throughput test; the
  measured deltas stay within the recorded budgets.
