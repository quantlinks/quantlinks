# quantlinks threat model notes

This document records explicit residual risks, non-claims, and security
boundaries for the implemented routing/privacy foundations. It is updated
alongside privacy features; see the architecture whitepaper for the full system
model, the [security policy](../SECURITY.md) for vulnerability reporting and
disclosure, [limits.md](limits.md) for hard limits/cutoffs, and
[observability-guide.md](observability-guide.md) for redaction and support
bundle handling.

The identity-native mesh, consent-based telemetry, and private support-sharing
slices specified in [mesh-links-design.md](mesh-links-design.md) and ADRs
0029–0033 are exercised by Rust tests, CLI/API, and system integration: mesh
link handshake/sessions with retransmission and pending timeouts, daemon mesh routing/forwarding, multi-interface configuration and
regional presets, automatic discovery/link setup, role-scoped per-neighbour
priority queues, periodic scoped announces, airtime-gated radio transmission,
radio/frame-transport shutdown coordination, constrained resumable resource
transfers with public API/CLI, fast-path QUIC TUN bridge lifecycle and daemon
NAT rendezvous/UDP hole-punching/relay fallback, consent-gated telemetry with
authenticated public ingest, rotating unlinkable enrollment/submission and
node-side submission client, bounded export-queue purge, sender-side support
share and inbox submission flows, scoped support-inbox/agent-read paths, and
persisted delegation inbox enqueue/revoke. Residual risks below are explicit
boundaries; live board validation and external assurance activities are tracked
measurements/reviews rather than code paths.

## Profile C garlic/onion routing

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
  batching, or padding schedules in this profile; no traffic-analysis-resistance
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

## Explicit non-goals for Profile C

- Cover traffic/mix batching research, mobile UI, and relay deployment tooling
  are out of scope for this profile.
- Residual timing/volume correlation under a global passive adversary and
  guard compromise/Sybil selection risks are documented rather than claimed
  solved.


## Live attack-surface audit

The live attack-surface audit reviewed the live transport, workload, role,
packaging, and update/telemetry surfaces and records
the verification evidence and residual risk for each:

- **Local IPC and peer credentials (`net-local-ipc`, `net-api`, `net-supervisor`):**
  user-scoped endpoints, per-launch bearer/session tokens, peer credential
  checks, and bounded request schemas are exercised by API/IPC tests and TSan;
  malformed protobuf/JSON/local envelopes are fuzzed. Residual risk: same-user
  processes remain in the local trust boundary, and OS credential APIs differ
  across platforms.
- **Loopback web/Tauri renderer boundary (`net-ui`, `net-web`):** strict CSP
  (`default-src 'self'`, no inline/eval/remote http), no raw token display or
  storage, Host/Origin/token enforcement, and file/asset path traversal
  rejection are checked by live Playwright E2E, UI/security tests, v2 gateway
  vectors, and fuzz targets. Residual risk: WebView engine divergence and
  accessibility quality are not eliminated by tests.
- **Plugin WIT/resources (`net-plugins`):** manifests are signed and validated
  against schema limits; resource patterns and runtime limits are deny-by-
  default; malformed manifests/IPC and resource-boundary inputs are fuzzed;
  quota abuse soak tests prove fail-closed accounting. Residual risk: Wasmtime/
  WASI 0.3 maturity and upstream JIT/component-model defects remain upstream
  dependencies.
- **Wintun/keystore/subprocess boundaries (`net-vpn`, `net-keystore`,
  `net-transport-io`):** approved unsafe crates are isolated behind documented
  `SAFETY` blocks; ASan/LSan, Miri boundary models, Wintun architecture/match
  checks, and resolver/TUN integration tests cover adapters. Residual risk:
  kernel driver/keystore behavior and Windows MSVC tooling are deployment-
  dependent; no kernel memory-safety claim is made.
- **DNS/TUN/firewall state (`net-resolver`, `net-vpn`, `node-daemon`):**
  restorable resolver/firewall/route state, kill-switch behavior, and crash
  recovery are exercised by daemon journal restart soaks and resolver/TUN
  lanes. Residual risk: mutable host network configuration can be changed by
  other privileged software outside the daemon.
- **Identity-native mesh links (`net-mesh`, `node-daemon`):** chunked
  ML-DSA-87 + ephemeral ML-KEM-1024 handshakes verify endpoint IDs against
  identity public keys before accepting data; data frames are AES-256-GCM
  ratcheted per directional key with replay/gap rejection, and the daemon
  routes bounded `Link` frames through its mesh binding and `MeshLinkRuntime`.
  Handshake retransmission, pending timeouts, periodic scoped announces, and
  role-scoped flood filtering are in place, and automatic radio sends pass
  through the signed regulatory profile and persisted airtime ledger;
  emergency stop stops the frame-transport and radio workers. Handshake/chunk
  and forwarding tests cover malformed, replayed, and out-of-order inputs.
  Resource frames are sealed through established link sessions instead of raw
  `Link` payloads; multi-interface configuration, regional presets, automatic
  link setup, and role-scoped per-neighbour priority queues are active.
  Residual risk: live radio hardware behavior is validated by author-run board
  measurements rather than universal CI hardware; static UDP messaging peers
  authenticate through endpoint-pinned mesh link sessions, and unauthenticated
  raw frame payloads are rejected on every transport path.
- **Fast-path NAT rendezvous (`net-fastpath`, `node-daemon`):** candidate and
  relay addresses are validated before storage or probing (rejecting
  unspecified, multicast, broadcast, reserved, documentation, port-zero, and
  non-loopback-bound loopback addresses), exchanges expire and are pruned,
  and relay availability requires an explicit allocation. Rendezvous messages
  are unauthenticated until the QUIC ML-DSA-87 handshake. Residual risk:
  rendezvous/relay signaling metadata is visible to the coordinator, and
  responder, discovery, observed-address, and forwarding designs remain
  unimplemented; rejected designs and justifications are recorded in
  [ADR 0033](https://github.com/quantlinks/quantlinks/blob/main/docs/decisions/0033-nat-traversal-low-risk-hardening.md).
- **Secure DHT discovery and NAT traversal design (ADR 0036):** the staged
  design requires authenticated, session-bound rendezvous and live relay
  allocation before same-socket QUIC hole punching, then a networked DHT over
  authenticated QUIC with short-lived contact-encrypted mailbox blobs instead
  of plaintext address records. Planned residual risks: DHT nodes can observe
  lookup keys/timing (availability and metadata exposure), relays can observe
  endpoint addresses, Sybil/eclipse nodes can degrade discovery availability
  but not forge signed records, and ML-DSA-87 verification requires per-identity
  and per-endpoint rate limits against CPU exhaustion. E0/E1 and Profile C/F2F
  remain excluded and fail closed; no design step relies on trusted DHT
  routing nodes, peer-reported NAT type, or unauthenticated probing.
- **Consent-gated telemetry and authenticated ingest (`net-telemetry`,
  `net-telemetry-collector`, `node-daemon`, `quantlinks-telemetry-ingest`):**
  telemetry is disabled by default; enabling private export or public
  publication requires an owner-scoped `telemetry:owner` grant with explicit
  step-up, expiry, and persisted consent, and public datasets use a fixed
  public-safe projection with threshold suppression. The reference collector
  and bounded HTTP/1.1 ingest reject oversized/malformed payloads and
  unauthorized writes; standalone `quantlinks-telemetry-ingest` requires an
  admin token for enroll/revoke. Rotating unlinkable credential primitives
  (`enroll_unlinkable`/`sign_with_credential`), bounded `CollectorHttpClient`
  enrollment/submission, daemon `[telemetry]` config/CLI lifecycle, node-side
  public submission client, and a bounded export queue that purges on revoke
  are in place. Residual risk: the HTTP ingest listener is plain HTTP and
  must be deployed on loopback/private networks behind TLS or an authenticated
  proxy; local development OTLP remains loopback-only. Operator steps are in
  [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md).
- **Private support sharing (`net-support`, `node-daemon`):** bundle packages
  are chunked AES-256-GCM ciphertext with an ML-KEM-wrapped content key,
  ML-DSA-87 sender signatures, strict bounded decoding, and one-time scoped
  reader grants persisted under the state directory; agent reads return an
  untrusted-content envelope with tool calls disabled; `ShareSupportBundle` /
  `netctl support-inbox share` seal and sign submissions and
  `SubmitSupportSubmission` / `netctl support-inbox submit` admit them into an
  inbox, with digest/size/verification-code metadata returned for out-of-band
  comparison. Residual risk: verification codes rely on user out-of-band
  comparison; after decryption copies cannot be erased or forwarding
  prevented. Operator guidance is in
  [runbooks/support-sharing.md](runbooks/support-sharing.md).
- **Updater/signed manifests (`net-update`, `net-release`):**
  ML-DSA-87 + LMS/XMSS signature verification, anti-rollback counters stored
  outside the installation, delta target/base binding, SBOM attachment checks,
  and A/B health rollback are covered by conformance v2 vectors, update tests,
  and 48-cycle restart/rollback soak tests. Malformed JSON/metadata is fuzzed.
  The daemon exposes plan/apply only to admin-scoped local sessions with
  idempotency and bounded local artifact handling; the persisted counter-signing
  seed is a user-private local software key. Residual risk: stateful signing key
  custody and HSM procedures remain operator responsibilities; update server
  deployment needs operator TLS; state-directory backups protect anti-rollback
  continuity.
- **OTLP/support-bundle/log redaction (`net-obs`, `node-daemon`, collector):**
  telemetry remains disabled by default and opt-in via sentinel; the reference
  collector defensively redacts payloads and enforces size bounds; tests prove
  secret redaction and no default account/telemetry path. Residual risk:
  redaction is best-effort for arbitrary operator-supplied data; review
  support bundles before export.
- **Token/key non-disclosure:** UI storage/display tests, collector redaction
  tests, packaging secret checks, and fork-rename/asset validation confirm no
  token/key material is emitted into UI surfaces, logs, bundle outputs, or
  update artifacts in the tested paths.

Supply-chain residual risks remain explicit: `cargo-vet` external audit sets
are not claimed; the documented equivalent is pinned-upstream checks,
`cargo-deny`, policy gates, reproducible builds, SBOM/SLSA provenance, and
reviewed upgrade checklists. Hardware energy/timing claims remain author-run
measurements on named hosts/boards with no universal SLA; ML-DSA-87 timing
variance under bursty field load and real radio energy-per-delivered-byte still
require target-hardware measurement before any field claim.

## Security requirements and assurance case

This section states the security requirements the project holds itself to and
the argument that the current implementation meets them. It is the project's
assurance case for its declared scope; it is not a claim of external audit or
of production readiness.

### Trust boundaries

- **Local node boundary:** the privileged `netd` daemon owns identity keys,
  network sockets, TUN devices, and policy; CLI, desktop/web UI, and plugins
  are unprivileged clients behind the versioned local API. Same-user local
  processes are inside the local trust boundary; peer credentials, per-launch
  bearer tokens, loopback binding, Host/Origin checks, and strict CSP limit
  exposure.
- **Peer and relay boundary:** peers, relays, gateways, bootstrap/DHT nodes,
  and update/telemetry servers are untrusted. Messages and control frames are
  validated against bounded wire budgets before allocation; relays forward
  identity-bound encrypted envelopes without gaining content access.
- **Plugin boundary:** user-contributed services run inside the Wasmtime
  component sandbox with deny-by-default WIT capabilities, resource limits,
  signed manifests, and no ambient host authority.
- **Radio/physical boundary:** broadband, mesh, and constrained/DTN links are
  untrusted transport; E0/E1 frames carry signed and ratcheted payloads and
  fail closed on policy, replay, or duty-cycle violations.
- **Supply-chain boundary:** external crates, lockfiles, CI workflows, release
  artifacts, and update manifests are untrusted until verified by locked
  resolution, `cargo-deny` bans/sources/licenses, OSV scanning, reproducible
  builds, checksums/SBOM/SLSA provenance, Sigstore checksums, and the offline
  ML-DSA-87 + LMS/XMSS update signature.

### Security requirements and controls

- **Cryptography:** only publicly published, reviewed algorithms from the
  Suite v1 / CNSA 2.0 registry are enabled by default (ML-KEM-1024,
  ML-DSA-87, AES-256-GCM, SHA-384/SHA-512; stateful LMS/XMSS for offline
  release manifests). Cryptographic primitives are called through
  `net-crypto` and vetted providers rather than reimplemented; all required
  functionality is FLOSS. Default key lengths meet or exceed NIST minimums
  through 2030. Broken or weak algorithms (MD5, SHA-1, RC4, DES, classical-only
  key exchange/signature crates) are excluded by `deny.toml` and semgrep
  policy, and no such fallback is enabled on the wire. Key and nonce
  generation use cryptographically secure randomness from the OS/provider RNG,
  never a predictable generator. E2/E3 and mesh sessions use ephemeral
  ML-KEM-based key establishment for forward secrecy; long-term identity keys
  do not derive session content keys. Security mechanisms remain agile through
  the suite registry, versioned protocol profiles, and documented credential
  rotation/recovery procedures in
  [identity-guide.md](identity-guide.md) and
  [runbooks/identity-rotation.md](runbooks/identity-rotation.md).
- **Network communication:** network transports use mutually authenticated
  QUIC/TLS 1.3 via the pinned `noq` and `rustls`/`aws-lc-rs` stack with
  certificate verification enabled by default and no plaintext or obsolete TLS
  fallback; see [networking-guide.md](networking-guide.md). Distribution and
  update channels use HTTPS or SSH; checksums are covered by signatures rather
  than fetched over unauthenticated HTTP.
- **Input validation and fail-closed policy:** untrusted wire/API/plugin/file
  inputs are length-bounded and rejected on schema, signature, policy, replay,
  or quota violations before side effects. Parsers for transport, API, sync,
  auth, blobs, constrained air frames, update manifests, and plugin boundaries
  have fuzz targets; state machines and cryptographic primitives have
  property/KAT coverage. Invalid configuration, missing spectrum policy,
  expired or replayed update counters, and unauthorized role surfaces fail
  closed.
- **Hardening:** memory-safe Rust is the default, with `unsafe` restricted to
  reviewed platform crates and every block requiring a `SAFETY` comment.
  ASan/LSan, TSan, Miri, Kani, and deterministic system-integration/soak gates
  cover the unsafe and concurrency-prone boundaries. Local HTTP surfaces use
  strict CSP and loopback/Host/Origin checks; host services use least
  privilege, systemd sandboxing, and stable capability boundaries. Secrets and
  keys are excluded from logs, support bundles, UI storage, and CI artifacts.
- **Vulnerability management and release integrity:** private vulnerability
  reporting and coordinated disclosure follow [SECURITY.md](../SECURITY.md).
  All lockfiles are checked by OSV-Scanner with an expiring exception register
  and by `cargo-deny`; see
  [release-engineering.md](release-engineering.md#dependency-and-vulnerability-policy).
  Releases are built reproducibly with SBOM, SLSA provenance, SHA-384
  checksums, a Sigstore signature over `SHA384SUMS`, and offline
  ML-DSA-87 + LMS/XMSS update manifests; see
  [release-process.md](release-process.md) and [update-signing.md](update-signing.md).

### Assurance argument and open gaps

The design applies defence in depth: least authority, deny-by-default
capabilities, fail-closed parsing/policy, end-to-end encryption independent of
relays/gateways, isolated unsafe code, and verified releases. Continuous
verification evidence (tests, fuzzing, property tests, Kani, sanitizers/Miri,
conformance vectors, reproducible builds, and supply-chain gates) is tracked in
[verification.md](verification.md). Known limitations and residual risks are
listed throughout this document and in [limits.md](limits.md); they are part
of the assurance argument, not exceptions to it.

Open gaps are explicit: the project has **not** undergone an independent
external security review; the primary maintainer is currently a single point
of continuity (see the repository's
[MAINTAINERS.md](https://github.com/quantlinks/quantlinks/blob/main/MAINTAINERS.md));
some upstream providers and dependencies have no fixed release for known
informational advisories; and hardware energy/timing and field-radio behavior
remain author-measured rather than universally validated. Closing these gaps
is on the repository's
[roadmap](https://github.com/quantlinks/quantlinks/blob/main/ROADMAP.md).

## Operational hardening

- **CI/reproducibility drift:** scheduled-only failures are now guarded by
  workflow preflight (local script references, pinned action SHAs, frontend
  prerequisite ordering, fuzz artifact retention, Pages configuration), release
  fuzz-bin compilation checks, and explicit missing-bundle errors/log capture in
  the reproducibility script.
- **Host command injection and Windows routes:** route prefixes are validated as
  strict IPv4/IPv6 CIDRs before any OS command plan is built; whitespace,
  control characters, shell/PowerShell metacharacters, missing/oversized prefix
  lengths fail closed before spawning. Windows route add/remove uses documented
  PowerShell `New-NetRoute`/`Remove-NetRoute` plans; native Windows runner smoke
  remains required for SCM/driver/host behavior (not claimed verified on the
  macOS development host).
- **Keystore subprocess boundary:** tests guard invalid identifier rejection and
  prohibit secret material in argv; OS keychain/DPAPI/NRPT runtime behavior still
  depends on native platform sessions and operator smoke validation.
- **Documentation delivery:** README, full user/operator/install/
  CLI/config/troubleshooting set, and a polished searchable GitHub Pages site
  with theme switching, responsive navigation, section tables of contents, and
  code-copy controls are generated from the same checked docs sources; internal
  build-stage labels are excluded from product docs, and no docs claim is
  treated as an external audit or SLA.
- **Dependency and docs UI regression coverage:** the Tauri desktop stack pins
  patched GTK/GLib releases; `scripts/verify/check-lockfiles.py` enforces
  Dependabot coverage of every Cargo/pnpm lockfile, exact Tauri pins, and desktop
  advisory floors; the docs-site Playwright smoke verifies search navigation
  from nested pages, theme persistence, code copy, mobile navigation, and
  RTL/localized layouts in CI.
- **Release signing and evidence:** macOS Developer ID credentials are imported
  into an ephemeral per-job keychain and removed in an `always()` step; partial
  credential configuration fails closed. `scripts/release/verify-release-evidence.py`
  checks checksums, SLSA provenance, CycloneDX SBOM structure, release metadata,
  and unsigned manifest digests before draft publication. Offline ML-DSA-87 +
  LMS/XMSS upgrade manifests remain operator-held; CI never gains private key
  custody.


## Retention and quota soak coverage

Bounded deterministic soak suites assert qlog byte-budget rotation and secret
redaction under burst load, resolver cache expiry/replacement with E0-air
rejection, and blob-store quota/GC cycles never exceed configured accounting.
These close fail-open retention gaps in tested paths; large production-state
memory/throughput and hardware-dependent behavior remain operational monitoring
items rather than universal SLAs.


The following tracked risks are consolidated with the architecture whitepaper
and remain explicit engineering items rather than footnotes:

- **noq maturity:** tracking a fork of upstream Quinn through future QUIC
  extension drafts carries protocol and release risk; conformance/fuzz gates
  cover our controlled surfaces, not upstream implementation maturity.
- **PQ provider maturity:** libcrux is pre-1.0 without audited zeroization
  guarantees and RustCrypto PQ crates lack third-party audit; provider selection
  stays behind `net-crypto` and is exercised by KAT/property gates.
- **Content backend churn:** Loro/Automerge/iroh-adjacent storage traits isolate
  upstream API churn; Merkle verified-streaming wire format is not delegated to
  upstream defaults.
- **WASI/Component Model timing:** Wasmtime/WASI 0.3 stabilization can require
  plugin-host migration; plugin runtime remains capability-deny-by-default.
- **aws-lc-rs build burden:** Windows MSVC N-ASM/C tooling and constrained CI
  runners are a release operational risk; reproducible package scripts pin
  tooling checks.
- **Webview divergence and accessibility:** WebView2/WKWebView/WebKitGTK are
  non-security-boundary renderers; Playwright cross-engine, axe, keyboard, and
  screenshot gates reduce but do not eliminate engine-specific differences.
- **Capability-delegation UX:** the effect-preview/provenance/scoped-revoke
  model is a design position, not a validated usability result; raw tokens remain
  outside renderer/display paths.
- **Post-quantum E0 ceremony usability:** a skipped ceremony downgrades trust to
  TOFU; the UI surfaces this state but does not solve field usability.
- **Suite migration/emergency disable:** a successor suite can be deprecated or
  disabled mid-deployment; overlap windows and floor enforcement bound damage,
  while long-lived offline peers can be stranded.
- **Governance drift:** CLA/open-core/role-removal pressure is countered by
  AGPL-3.0-only, DCO, trademark, dependency-licence, and offline commons gates.
- **AGPL mobile distribution:** direct desktop distribution avoids store
  constraints; mobile stores require an AGPL-compatible channel.
- **Policy/contact-plan/regulatory accuracy:** signed bundles and contact plans
  can still be wrong or unlawful if misconfigured; provenance and validation
  fail closed but do not validate external legal/spectrum facts.
- **Media expectations at 2.56 s:** PTT half-duplex is usable while full-duplex
  conversation is not offered; the UI sets expectations rather than pretending
  otherwise.
- **Locale quality:** launch translations are machine-generated and marked for
  human review; `docs/i18n/review-status.json` and docsgen validation make the
  pending-review status explicit (no locale may claim a reviewer while still
  marked machine-generated), RTL/CJK/pseudo screenshot gates catch layout
  defects, and docs link integrity checks prevent broken published links. These
  gates do not replace human translation review or validate translation quality.
- **Fast/constrained wire divergence:** shared sans-io core, byte-budget gates,
  and separate deterministic simulations bound drift without allowing E0
  concerns onto the fast path.
- **5 bps testability and energy claims:** virtual-time gates replace wall-clock
  multi-hour tests; energy-per-byte hooks and an author-run metadata/model
  harness exist (`scripts/verify/hardware-measurements.sh`) but real target-radio
  energy measurements remain tracked, unmeasured claims rather than SLAs.
- **Regulatory and timing variance:** local transmit-ledger configuration errors
  and ML-DSA-87 timing variance under bursty load require deployment measurement
  and review; the optional timing harness records author-run metadata only, and
  no universal hardware timing SLA is claimed.

## Workflow channel, VPN, media, and sites

- **Workflow channel (`node-daemon/src/workflows`):** messages ride the sealed mesh link through an independent delivery engine and durable outbox; actor identity is the authenticated endpoint, never a claimed name. Requests are bounded, idempotent, and expire; blocks are enforced before storage. Residual risk: a compromised peer endpoint can send valid signed workflow messages within rate and size limits.
- **VPN data plane (`net-vpn/src/group`):** events are ML-DSA-87 signed and hash-chained; packets are bound to network, peer, epoch, and fresh session nonces and checked for source/destination policy on every packet. The privileged TUN helper only opens devices, assigns overlay addresses, and relays validated packets for local users. Residual risk: gateway members see traffic they forward; full-tunnel exit is a trust choice.
- **Local media process (`crates/quantlinks-media`):** codec and device libraries stay out of the daemon; the process connects over a user-scoped authenticated socket, opens devices only for accepted sessions, shows a native capture indicator, and ends capture on process loss, pause, block, or link loss. Residual risk: any same-user process can interact with the local socket if it obtains the per-launch token; device permissions remain OS-controlled.
- **Sites and previews:** signed publication records and manifests bound to publisher identity and sequence prevent rollback; visibility is enforced per authenticated viewer; previews use isolated loopback origins with a sandbox CSP. Residual risk: published content remains viewable after a viewer saves it, and static preview engine behavior depends on the webview.
