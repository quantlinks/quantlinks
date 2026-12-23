# Observability and diagnostics

This guide covers logging, qlog, metrics, opt-in OTLP export, the reference
collector, authenticated public telemetry ingest, telemetry consent, the
private support inbox, diagnostics snapshots, support bundles, doctor repair,
and failure recovery. Telemetry is disabled by default and never required for
core use.

> **Status:** the consent-gated telemetry controls, authenticated collector
> core, bounded HTTP ingest service, rotating unlinkable enrollment/submission,
> node-side public-submission client, bounded export queue with purge-on-revoke,
> support-inbox controls, sender-side share and submission flows, agent-read
> envelope, support-bundle list/read APIs, and collector/support-sharing
> runbooks described below are implemented and covered by tests. The reference
> OTLP collector is loopback-only and separate from the authenticated ingest
> service; deploy ingest on loopback/private networks behind TLS. See
> [Using the app](app-guide.md#diagnostics-and-maintenance) for the exact UI
> workflow and confirmations.

## Telemetry and OTLP export

- By default no OTLP endpoint is configured and no telemetry leaves the host.
- Enable export explicitly with `netd --otlp-endpoint http://host:port/...`
  (or `ObservabilityConfig` in code). The pipeline records structured redacted
  logs and metrics and exports OTLP/HTTP JSON with bounded request sizes.
- The reference collector is opt-in:

```sh
quantlinks-telemetry-collector --listen 127.0.0.1:4318 --smoke
```

It enforces header/body bounds (`--max-body-bytes`), defensively redacts
received payloads, and never enables telemetry by itself. On systemd installs
the unit only starts when `/etc/quantlinks/telemetry-enabled` exists. Both
reference services expose `/healthz` and `/metrics`.

### Encrypted support packages

`net-support::SupportPackage` provides the end-to-end package format for
private sharing:

- Bundle plaintext is split into 16 KiB chunks encrypted with per-chunk
  AES-256-GCM using a random content key, with chunk sequence and package
  metadata bound into associated data.
- The content key is wrapped with a key derived from an ephemeral ML-KEM-1024
  encapsulation to the recipient's public key and the signed manifest
  transcript.
- The sender signs the canonical package body (manifest, wrapped key,
  ciphertext chunks) with ML-DSA-87; the recipient verifies the sender
  signature, recipient/sender policy, expiry, KEM ciphertext, wrapped key, and
  every chunk before returning opaque bundle bytes.
- `support_package_digest` yields the SHA-384 digest of the encoded package
  bytes for `SupportBundleGrant.package_digest` checks. Wire decoding is strict
  and bounded; malformed, truncated, trailing, tampered, wrong-key, and expired
  packages are rejected.

### Signed support inbox transport messages

`net-support::transport` defines the signed wire messages used to move invites
and encrypted bundle submissions between peers:

- `SignedSupportInvite` carries the owner's ML-DSA-87 identity key and
  signature over the canonical invite fields; receivers verify the signature
  and check inbox, recipient, expiry, and unused/revoked state.
- `SignedSupportGrant` signs all one-bundle grant fields including package
  digest, size, recipient, and expiry; `SupportSubmission::create` requires the
  grant digest/size to match the encoded package before signing.
- `SupportSubmission::verify` checks the grant signature, revocation, expiry,
  and exact package digest/size binding before the inbox admits it.
- `prepare_share_submission` performs the sender-side flow: verify the signed
  invite, seal the reviewed bundle package to the recipient, bind the
  one-bundle grant to the package digest/size, sign the submission, and encode
  the wire message. `ShareSupportBundle`/`netctl support-inbox share` expose
  it, returning the transport message, verification code, package size, and
  digest; `SubmitSupportSubmission`/`netctl support-inbox submit` admit the
  signed wire message into a local inbox. See
  [runbooks/support-sharing.md](runbooks/support-sharing.md).
- `SupportTransportMessage` encodes invite and submission messages with a
  strict magic/version/length codec, rejecting trailing, truncated, unknown,
  and oversized messages.

### Support bundle package admission and storage

`node-daemon::support::SupportRuntime` stores admitted encrypted packages for
later authorized agent reads:

- `submit_support_submission(invite_id, submission, now_ms)` verifies the
  signed transport submission (grant signature, expiry/revocation, exact
  package digest and size binding), admits the one-bundle grant through the
  support inbox, and writes the encrypted package bytes atomically under
  `<state-dir>/support-packages/<bundle-id>.bin` with owner-only permissions.
- `read_bundle_package_as_agent(reader, bundle_id, now_ms)` requires the
  reader's `Read` scope, consumes a one-time grant, and returns the bundle
  metadata plus stored ciphertext bytes for decryption by the authorized agent.
- `DaemonState` exposes matching `support_submit_submission` and
  `support_read_bundle_package_as_agent` methods; package files are size-bounded
  and survive daemon restarts.

### Support bundle list and agent read API/UI

The Diagnostics **Support inbox** card also exposes bundle inspection for an
authorized reader:

- `ListSupportBundles` (`support_bundle_list`) requires `session:read` and a
  reader id, returning visible bundle metadata (id, sender, recipient, size,
  digest, one-time/read/revoked flags).
- `ReadSupportBundleAsAgent` (`support_bundle_read_agent`) consumes the
  one-time grant under the reader's `Read` scope and returns the
  untrusted-content agent envelope (`content_untrusted=true`,
  `tool_calls_allowed=false`, reply capability flags, notice).
- `netctl support-inbox list-bundles` and `read-bundle` expose the same calls
  through the local client, and the web UI renders the list/envelope with
  localized labels. `netctl support-inbox invite`, `authorize-reader`, and
  `revoke-reader` cover the owner controls described below.

### Support agent adapter policy

`node-daemon::support_agent` wraps support-bundle reads for local CLI/API/agent
bridges:

- `DaemonState::support_agent_read_bundle` consumes a one-time grant through the
  reader's `Read` scope and returns metadata plus explicit
  `content_untrusted=true`, `embedded_instructions_authoritative=false`, and
  `tool_calls_allowed=false` markers; `allowed_actions` only advertises
  `respond_after_user_approval` when the same reader also holds `Respond`.
- `DaemonState::support_agent_authorize_reply` requires the independent
  `Respond` scope plus a fresh explicit `SupportAgentApproval` (approved flag,
  bounded non-empty approver id, approval timestamp within five minutes); the
  returned authorization keeps content untrusted and tool calls disabled.

### Authenticated telemetry collector

`net-telemetry-collector` provides the authenticated ingestion and public
aggregation core for opt-in public telemetry. It is a library protocol layer;
the development OTLP listener above remains loopback-only and separate.

- Nodes enroll an ML-DSA-87 public key with an owner/admin capability requiring
  scope `telemetry:collector:admin`, step-up authentication, and an unexpired
  authorization; credentials can be revoked immediately or expire.
- Each submission is a bounded public-safe `PublicObservation` batch signed by
  the node over credential id, monotonic sequence, timestamp, and observations.
  The collector rejects unknown/revoked/expired credentials, bad signatures,
  replayed sequences/windows, future-skewed timestamps, and malformed fields.
- Public datasets are per-window aggregates with only threshold-passing cells.
  Threshold counts use distinct contributing credentials, so repeated
  observations from one node cannot satisfy the threshold. Suppressed cells are
  counted, and public output contains no node ids, credential ids, public keys,
  or per-node rows.
- Rotating unlinkable credential primitives are available:
  `CredentialId::generate`, `TelemetryCollector::enroll_unlinkable`, and
  `TelemetrySubmission::sign_with_credential` let a node rotate ephemeral keys
  under random credential ids without binding submissions to its identity key.
  `CollectorHttpClient` exposes bounded HTTP enrollment (`enroll_unlinkable`),
  revocation, signed submission, and public-dataset reads; the daemon stores a
  rotating credential in `<state-dir>/telemetry-credential.json` and exposes
  `telemetry_enroll_unlinkable` / `telemetry_submit_public`. Operator steps are
  in [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md).

### Authenticated public telemetry ingest service

`quantlinks-telemetry-ingest` exposes the collector over bounded HTTP/1.1:

```sh
quantlinks-telemetry-ingest --listen 127.0.0.1:4319 \
  --window-ms 3600000 --threshold 2 --admin-token-file /path/to/admin-token.hex
```

- `GET /healthz` reports service version, request/accepted/rejected counters, and
  whether admin endpoints are enabled.
- `POST /v1/telemetry/submissions` accepts a signed `TelemetrySubmission` JSON
  batch (202 accepted; 400 malformed/invalid, 401 credential/signature, 409
  replay).
- `GET /v1/telemetry/public/{window_start_ms}` returns the threshold-suppressed
  public dataset JSON for that window.
- `POST /v1/admin/enroll` and `POST /v1/admin/revoke` require the
  `x-quantlinks-admin-token` header matching a 32-byte hex token loaded with
  `--admin-token-file`. Without a configured token those routes return 403.
- Request headers/body sizes are bounded, connections are short-lived, and the
  default bind is loopback. `POST /v1/admin/enroll-unlinkable` enrolls a
  rotating credential with an admin token. Expose ingest only on
  loopback/private networks behind TLS or an authenticated tunnel; see
  [runbooks/telemetry-collector.md](runbooks/telemetry-collector.md).

### Daemon telemetry ingest lifecycle

- `TelemetryExportQueue` bounds queued signed export batches by count and byte
  budget, drops the oldest batch under backpressure, and is purged immediately
  when telemetry consent is revoked; `TelemetryRuntime` exposes queue/drain
  methods and `DaemonState::telemetry_submit_public` projects consent-scoped
  observations and submits them through the unlinkable client.
- `node-daemon::telemetry_ingest::TelemetryIngestRuntime` owns a background
  worker around `CollectorServer` with a joinable stop flag. Enable it in
  `[telemetry]` configuration (`ingest_enabled`, `ingest_listen`,
  `ingest_window_ms`, `ingest_threshold`, `ingest_admin_token_file`,
  `public_submit_url`) or run the standalone `quantlinks-telemetry-ingest`
  binary; `netctl telemetry ingest-status` and Diagnostics show its status.
  `netd` starts the configured worker at bootstrap and requires a restart for
  telemetry config changes. Runtime controls:

- `DaemonState::start_telemetry_ingest(listen, window_ms, threshold, config)`
  binds the authenticated ingest service (rejecting invalid collector bounds or
  duplicate starts);
- `TelemetryIngestRuntime::status` returns listen address, window, threshold,
  and request/accepted/rejected counters;
- `DaemonState::telemetry_ingest_status` exposes that snapshot and
  `stop_telemetry_ingest` / drop sets the stop flag, joins the worker, and
  closes the listener;
- `DiagnosticsSnapshot.telemetry_ingest` (proto field 19) and the Diagnostics
  UI Telemetry ingest card display running state, listen address, window,
  threshold, and request/accepted/rejected counters, localized across six
  catalogs; the card shows an empty/disabled state when no embedded ingest
  worker has been started.

### Support inbox controls

The Diagnostics **Support inbox** card now exposes scoped owner controls in
the web UI, backed by `CreateSupportInvite`, `AuthorizeSupportReader`, and
`RevokeSupportReader` API RPCs requiring `session:config`:

- issue a one-use invite for a named recipient (generated invite id, bounded
  lifetime, verification code);
- authorize or replace a reader capability with explicit `list`, `read`,
  `respond`, or `delete` scopes and bounded lifetime;
- revoke a reader immediately;
- each response returns the updated inbox summary, and every action uses
  server-held admin chains so the renderer never sees token material;
- invite creation returns `invite_message_hex` (the signed invite transport
  message) for out-of-band delivery; the sender-side `support-inbox share` and
  inbox admission `support-inbox submit` commands complete private sharing and
  return the package digest, verification code, and receipt state described in
  [runbooks/support-sharing.md](runbooks/support-sharing.md).

### Telemetry consent grant and revoke controls

Telemetry consent can be granted or revoked through the management API, CLI,
and Diagnostics UI:

- `GrantTelemetryConsent` requires the separate `telemetry:owner` admin
  capability (the daemon's root admin chain carries it; the read-only chain
  does not), an explicit `owner_step_up=true` acknowledgement, and an unexpired
  `authorization_expires_at_ms`. It validates the requested private/public
  scope, public-safe field names, and future consent expiry before persisting
  the grant atomically.
- `RevokeTelemetryConsent` requires `telemetry:owner`, clears persisted consent
  immediately, and returns the updated `TelemetryConsentInfo`.
- CLI coverage: `netctl --confirm telemetry grant --private-export
  --public-publish --fields protocol_version,platform_family --expires-at-ms N
  --step-up --authorization-expires-at-ms N` and `netctl telemetry revoke`.
- The Diagnostics UI **Telemetry consent** card renders the same controls with
  localized labels in all shipped locales; grant/revoke responses update the
  card immediately. See [Using the app](app-guide.md#telemetry-consent) for
  the exact field-by-field workflow.

## Control-plane audit trail

Configuration plans and applies append hash-chained records to
`<state-dir>/control-audit.json` (owner-only permissions). Each entry records
sequence, timestamp, action, required `session:config` scope, outcome, and
bounded detail such as generation and change count. Configuration bodies,
session chains, bearer tokens, and key material are never written to the audit
log. The chain is verified on daemon startup; malformed or tampered files stop
startup instead of resetting history. Entries are also mirrored to Diagnostics
logs with an `audit` marker so operators can see them while the dedicated audit
view is developed. The retained log is bounded to 4,096 entries.

## Structured logs and qlog

- `net-obs` provides structured records (`timestamp_ms`, level, target,
  message, fields) and a redaction pipeline with classes `key_material`,
  `session_token`, `plaintext_payload`, and `peer_address`. Redaction markers
  replace matching PEM blocks, bearer tokens, sensitive key names, and peer
  addresses with counted summaries.
- qlog sampling and byte-budgeted rotation keep a bounded in-memory store with
  retention counters, dropped-record counts, and anomaly detection. The
  Diagnostics surface renders the bounded log/qlog table and retention
  counters; `netctl logs --max-lines N` returns a bounded tail (clamped to the
  API maximum), with `--follow` polling for new sequence numbers.
- Redaction is best-effort for arbitrary operator-supplied data; review before
  export and never paste secrets into tickets.

## Metrics and diagnostics snapshot

- The metrics registry records service/runtime/update/host OS metrics. Host
  collection covers CPU usage, memory, disk availability, process, and network
  counters with explicit labels; returned metrics are bounded.
- `netctl diagnostics --json` and the Diagnostics dashboard return:
  - active service metadata (name, version, role, pid, target, state dir,
    telemetry mode, update configured);
  - config generation, virtual time, workload count, subscriber count;
  - subsystem status/details (daemon, update, role subsystems, `fast-path`
    session/TUN/datagram totals, and the `mesh`
    binding: configured/enabled interface counts, local endpoint configuration,
    learned path count with up to four `destination>next_hop@interface` route
    summaries, and received/delivered/forwarded/flooded/dropped/error
    counters). Radio-carried mesh frames use the `QLM1` per-hop sender wrapper;
    the frame-transport worker routes them through the mesh binding and writes
    forwarded frames back to the attached RNode/KISS modem, reporting
    `mesh_rx`/`mesh_tx`; other raw radio frames continue through the existing
    cross-envelope bridge. `DiagnosticsSnapshot.mesh_paths` and the Diagnostics
    UI's Mesh paths card expose structured destination, next-hop, interface,
    hop-count, sequence, and expiry fields for every unexpired learned route.
    Constrained resource transfers are coordinated by the daemon resource
    runtime, flow as `Link` frames over learned mesh paths, and persist partial
    incoming chunks to `<state-dir>/resource-transfers.json` for restart
    resume. `DiagnosticsSnapshot.resource_transfers` and the Diagnostics UI's
    Resource transfers card show direction, state, chunk progress, and byte
    progress for active and recent transfers.
  - telemetry owner-consent status (`DiagnosticsSnapshot.telemetry_consent` and the Diagnostics UI Telemetry consent card): active flag, private/public modes, selected public fields, expiry, and pinned scope digest. Consent is disabled by default, requires an owner-scoped step-up grant, persists atomically under `<state-dir>/telemetry-consent.json`, and can be revoked immediately; the card exposes private/public toggles, public-field selection, consent and authorization expiry inputs, an explicit owner step-up confirmation, and grant/revoke buttons backed by `GrantTelemetryConsent` and `RevokeTelemetryConsent`;
  - support-inbox status (`DiagnosticsSnapshot.support_inbox` and the Diagnostics UI Support inbox card): stable inbox id, pending bundle count, active invites, and authorized readers. Inbox policy and reader capabilities persist under `<state-dir>/support-inbox.json`; reader grants are scoped (`list`, `read`, `respond`, `delete`), expiring, and revocable, and the agent-read path requires `Read` scope while replies require separate `Respond` scope;
  - metrics with labels, kind, and value;
  - logs, qlog retained records/bytes, anomalies, dropped records;
  - update summary (configured, source configured, allowed channel, active
    slot/release, stored counter).
- The desktop shell adds optional service probes configured with repeatable
  `--diagnostics-url name=http://host:port/path` (HTTP only, 2 s timeout,
  bounded payload) and reports shell metadata in the diagnostics dashboard.
  The tray tooltip summarizes connection state and host CPU/memory.

## Support bundles

Support bundles are assembled locally, redacted, and require explicit review
before writing:

1. **Prepare** (`netctl support-bundle prepare --json` or Diagnostics **Prepare
   redacted bundle**) builds a redacted preview with artifact names, aggregate
   redaction counts, SHA-384 digest, and whether it is ready for approval. Each
   artifact is limited to 4 MiB and fails if residual sensitive data remains
   after redaction.
2. **Review** the preview and artifacts locally. Raw key material, session
   tokens, plaintext payloads, and peer addresses are redacted by default.
3. **Write** (`netctl --confirm support-bundle write --reviewer NAME
   --expected-digest HEX --json` or Diagnostics) requires a reviewer id,
   matching expected digest, idempotency key, and explicit confirmation. Output
   lands under `<state-dir>/support-bundles/` with a `bundle-manifest.json`
   recording reviewer, approval time, digest, redaction summary, and artifact
   metadata.

Never include session files, keys, raw tokens, or plaintext payloads in
support bundles or public reports. If a bundle/log unexpectedly contains secret
material, stop export, rotate affected credentials (see
[runbooks/identity-rotation.md](runbooks/identity-rotation.md)), and follow
[runbooks/incident-response.md](runbooks/incident-response.md).

## Doctor, journals, and crash recovery

- `netd` journals intended host-network state in
  `<state-dir>/network-journal.json` before applying route, resolver, or
  firewall changes and reconciles on restart.
- `netd --doctor` / `netctl doctor --json` inspects health,
  restored-from-journal state, restored generation, orphan routes, and resolver
  or firewall repair flags without mutating the host. `--repair` (with
  `--confirm` in `netctl`/UI) repairs journaled leftovers and orphan routes.
- Stale `netd.lock` files from crashes/SIGTERM are recovered using an OS
  advisory lock; a live daemon still rejects a duplicate instance. Stale Unix
  IPC sockets left by a dead listener are removed on bind, while a live
  listener path is preserved.
- State files and directories: `netd-session.json` (user-only credentials),
  `netd.lock`, `network-journal.json`, config/policy files, keystore fallback,
  update slots/counters/key, support bundles, and workload stores.
- The journaled recovery is tested by restart soaks; mutable host network
  configuration can still be changed by other privileged software outside the
  daemon.

## Emergency stop

`netctl --confirm emergency-stop --reason TEXT` or the Network surface triggers an
idempotent emergency stop in deterministic hook order:

1. abort active transfers;
2. tear down tunnels;
3. unannounce services/addresses;
4. restore host routing;
5. restore resolver configuration;
6. restore firewall rules;
7. clear the transmit queue.

Identity keys and airtime/regulatory ledgers are preserved. An empty transmit
queue is treated as already clear so production emergency stop completes all
steps rather than reporting incomplete. Repeated triggers return the cached
report and are idempotent. See [runbooks/orphaned-route-recovery.md](runbooks/orphaned-route-recovery.md)
and [troubleshooting.md](troubleshooting.md) for recovery workflows.

## Verification evidence

qlog retention/rotation and redaction soak tests, embedded diagnostics updates,
and system-integration smoke tests (including live loopback web and stale-state
restart behavior) run in local and scheduled gates. See
[verification.md](verification.md) and [threat-model.md](threat-model.md).
