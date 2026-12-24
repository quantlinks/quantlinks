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
0029–0032 are implemented and covered by Rust tests, CLI/API, and system
integration: mesh link handshake/sessions with retransmission and pending
timeouts, daemon mesh routing/forwarding, multi-interface configuration and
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
  role-scoped flood filtering are implemented, and automatic radio sends now
  pass through the signed regulatory profile and persisted airtime ledger;
  emergency stop stops the frame-transport and radio workers. Handshake/chunk
  and forwarding tests cover malformed, replayed, and out-of-order inputs.
  Resource frames are sealed through established link sessions instead of raw
  `Link` payloads; multi-interface configuration, regional presets, automatic
  link setup, and role-scoped per-neighbour priority queues are implemented.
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
  are implemented. Residual risk: the HTTP ingest listener is plain HTTP and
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
- **Documentation delivery:** README (alpha status), full user/operator/install/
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
