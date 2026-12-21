# quantlinks control plane guide

This guide is pinned to the running UI build. Every control links to the section
that describes its effect and authority.

## Overview {#overview}

The Overview shows the advertised node role, active preset, configuration
generation, envelope, queue depth, airtime utilization, suite state, active
contact window, per-path throughput/RTT derived from the push event stream, and
policy provenance. Refresh reloads live state from the local API. Daemon roles
restrict which surfaces are valid; see the roles table in the website
documentation. `HeadlessRelay` and
`Appliance` nodes expose relay administration without a user identity, and
`FieldRelay` nodes are restricted to the E0 parcel plane.

## Connect {#connect}

Presets are intent-level profiles: Fast transfer, Private browse, Anonymous,
LAN mesh, Field, and Deep space. Each selection updates its protection and
exposure explainer. Selecting a preset only plans the change and shows a typed
diff with generations, predicted airtime, affected envelopes, torn-down
sessions/tunnels, and suite/contact-plan implications. Nothing is applied until
the operator checks the confirmation box and applies; the apply request carries
the expected generation and an idempotency key.

The Connect surface also includes the live Messages composer and inbox/outbox
view. Enter a destination identifier and message body; the daemon automatically
selects E0 store-and-forward parcels for constrained/5 kbps links or a direct
E3+ stream for broadband links, learns E0 peers from inbound frames, and relays
across envelopes when a node is not the destination. The card shows the local
identity, resolved store-and-forward location, byte usage/quota, configured
message expiry, and recent inbound/outbound/relayed records with envelope,
status, and body. Transport settings in `[messaging]`/`[store_forward]` are
available from Settings with provenance; automatic UDP/radio frame exchange
reports status in Diagnostics (`frame-transport` subsystem and
`daemon_messaging_*` metrics).

## Capability delegation {#delegation}

Every pending capability delegation is presented as an effect preview, not as
a token: it states what the grantee may do, the resource scope, and when the
authority expires. The provenance chain names each step from the root session
to the requesting device or plugin. Revoking a delegation is scoped to that
request and takes effect immediately for future use.

Raw encodings, CIDs, byte ranges, and capability encodings stay behind the
Developer disclosure. Raw bearer tokens and key material are never displayed in
any surface, log view, or support bundle preview.

## Workloads {#workloads}

Transfers, sites, media sessions, and plugins are supervised workloads. Tables
report lifecycle state, terminal cause, restart count, token scope, and plugin
fuel, memory, and disk accounting. Failed workloads retain their cause so an
operator can distinguish a crash loop from a policy refusal.

## Network and plan/apply {#network}

The Network surface shows effective network, routing, resolver, and VPN keys
with their complete provenance chain. The kill switch control stages
`vpn.kill_switch` into the desired TOML draft and never applies immediately.
The kill switch is bound to tunnel liveness rather than a daemon-local refusal
to forward. Editing desired TOML and selecting **Plan configuration** produces a
typed diff, predicted airtime cost per day, affected envelopes, torn-down
sessions/tunnels, and suite or contact-plan implications.

Editing the draft after planning invalidates the plan so a stale diff cannot be
applied. Apply requires an explicit confirmation checkbox and sends the
expected generation and an idempotency key; stale plans fail instead of
overwriting newer state. Emergency stop requires a separate confirmation
checkbox and clears the transmit queue (including an already-empty queue),
tears down tunnels, restores host network state, and preserves identity and
regulatory ledgers.

## Policy and suite status {#policy}

Policy provenance reports effective signed policy bundles and the layer chain
that produced each value. Suite status distinguishes active, deprecated, and
disabled suites. A policy layer may restrict a lower layer but never loosen it;
the Plan view surfaces any suite or policy implication before apply.

## Resilience {#resilience}

Resilience shows the selected mode, contact plan, contact-window state, airtime
utilization, store-and-forward location/quota/message-expiry settings, and
delivery estimates derived from transfer events. Deep-space mode offers
asynchronous media and parcels instead of full-duplex sessions. E0 constrained
messages and E3 broadband messages use the same identity model automatically;
store-and-forward queues apply the configured location, storage quota, and
message expiry. Delivery estimates are shown before a bulk fetch begins so a
slow link does not begin work that exceeds the airtime budget.

## Diagnostics {#diagnostics}

Diagnostics contains the bounded qlog/log viewer, link-budget view, resolver
leak test, support-bundle review/write, doctor inspection or repair, the signed
release update workflow, the unified service diagnostics dashboard, collected
metrics, and aggregated application/source probes.

- A support bundle must first be prepared as a redacted preview showing its
  digest, artifacts, and redaction counts. Writing requires a reviewer
  identifier, matching expected digest, and explicit confirmation. Redaction
  excludes key material, tokens, plaintext payloads, and peer addresses by
  default.
- Doctor repair is a destructive mutation and requires explicit confirmation.
- The update workflow accepts signed manifest JSON or an allowlisted manifest
  URL and a daemon-local artifact path or artifact URL, shows the verified
  release/channel/action, counters, current release, and diff, and enables
  apply only after explicit confirmation of slot activation or rollback. The
  renderer never holds release keys or counter-signing state; the daemon
  verifies signatures, channel, anti-rollback counter, and artifact digests
  before touching A/B slots.
- The dashboard reports service metadata, subsystem status, qlog counters,
  update state, runtime/update/OS metrics, desktop shell metadata, and optional
  configured service probes. The tray tooltip summarizes connection and host
  CPU/memory diagnostics.

## Settings and provenance {#settings}

Settings renders every leaf configuration field from the generated JSON Schema
with its description, default, constraints, effective value, and ordered
provenance layer chain. Editing a field only stages a proposal in memory.
**Stage settings preview** generates a typed TOML patch and opens the Network
surface with that draft; applying still requires Network Plan → diff review →
explicit confirmation. Fields include booleans, enum selects, bounded numeric
inputs, nullable strings/secret handles, and JSON string lists. No settings are
applied directly from this surface.

## Localization and accessibility {#localization}

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale for layout testing. Text is externalized as Fluent messages with
named placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,
RTT, and throughput use locale-aware formatting, while canonicalization and
locale-aware collation use ICU4X. Arabic switches the document to right-to-left
with bidirectional isolation, Simplified Chinese applies strict CJK line
breaking, and the launch fonts are bundled with the application.

Every control is reachable by keyboard and has an accessible name. The skip link
moves focus directly to the main surface, navigation marks the current page, and
contextual help links jump to the pinned documentation anchor for the control.

## Security boundary {#security}

The renderer is an unprivileged client. It holds no identity keys and speaks
only the `net-api` management interface through the desktop shell bridge or the
loopback web bridge. The web bridge is disabled by default, checks Host and
Origin on every request to block DNS rebinding and CSRF, never uses cookie
sessions, and requires the per-launch bearer token on every API call. The
strict Content Security Policy forbids remote code, inline script, and external
network connections. System webviews differ in rendering and accessibility and
are not treated as a memory-safety boundary. Raw tokens are consumed from the
launch URL fragment into memory, never stored or displayed.

## In-app documentation {#docs}

Documentation ships inside the application from versioned markdown pinned to
this build. Every control carries a contextual help link with a deep link to
its anchor, so a released interface cannot point at documentation for a
different version. The full website documentation adds feature, program,
setting, networking, content, plugin, constrained, identity, observability, and
limits guides.
