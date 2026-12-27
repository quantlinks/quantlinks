# Quantlinks app guide

This guide is pinned to the running UI build. Every control links to the section
that describes its effect and authority.

## Overview {#overview}

The Overview shows the advertised node role, active preset, derived connection
state (Direct, Relay, Degraded, or Blocked), and active peers. Configuration
generation, envelope, queue depth, airtime utilization, suite id/state,
contact-window state, duty-cycle compliance, and policy provenance sit under
**Technical details**. The per-path throughput/RTT table is derived from the
push event stream; Refresh reloads live state from the local API.

A **Connection dashboard** summarizes connection state, active peers, live
latency, Tx/Rx throughput, encryption health, tunnel attachment, and quick VPN
controls (overlay toggle, split vs. full tunnel, DNS mode, route list, and the
kill-switch/firewall block) plus port, NAT, and reachability diagnostics with
plain-language hints. Tx/Rx rates are derived client-side from deltas of
daemon-owned byte counters and show a measuring state until a second sample is
available. The exit-node preference selects a contact with a known mesh
endpoint (or Auto to let the daemon choose) and is applied through the same
plan/confirmation flow. The VPN card shows the currently applied settings and
flags unsaved draft changes until they are planned and applied. Dashboard
metrics refresh automatically while the window is visible and idle. VPN
changes are staged as a plan and require explicit confirmation before apply. The **setup guide** shows up to four first-run
steps derived from live state:
finish guided setup, run a connection check, add a contact, and send a first
message. Hiding the checklist does not skip the guided setup wizard. The
preference is stored locally in this client. **Check connection** runs only read-only calls (status, config
explain, doctor inspect, leak test, and diagnostics) and lists suite, duty
cycle, doctor, leak test, peer/path, telemetry, and routing findings with links
to the relevant surface. It never repairs or changes anything. The **Privacy
and sharing summary** is read-only and links to existing controls for
telemetry, kill switch, routing profile, DHT, resolver, and support sharing.

Daemon roles restrict which surfaces are valid; see the roles table in the
website documentation. `HeadlessRelay` and `Appliance` nodes expose relay
administration without a user identity, and `FieldRelay` nodes are restricted
to the E0 parcel plane.

## Guided setup {#setup}

The **Guided setup** surface is a three-step first-run wizard: node identity,
network and protection, and review and connect, followed by a completion card.
It uses smart defaults tuned for 10 Gbps fiber (fast-transfer preset, automatic
NAT traversal via relay-assisted paths, and peer discovery) while keeping every
value editable. The identity step shows the daemon-reported local identity and
encryption suite and lets you choose a display name. Canonical daemon-managed
keystore references (`keystore:node` and `keystore:user`) stay under
**Advanced**; the wizard never creates keys and raw private keys never
enter the renderer or configuration. The network step asks for a network mode
(online, LAN-only, or constrained) and whether to enable the VPN. Storage path,
preset, NAT, discovery, split or full tunnel, DNS mode, kill switch, and
exit-node preference stay under **Advanced**. Those VPN settings still go
through plan and apply. The review step summarizes the choices in plain
language, keeps the exact TOML patch under an optional Advanced disclosure,
requests a config plan automatically, shows the typed diff, and requires the
confirmation checkbox before applying. On success it saves a non-secret
"Guided setup" connection profile, runs the read-only connection check, and
shows your `p2p://contact` pairing link with a scannable QR code plus shortcuts
to chat, the dashboard, and contacts. Draft progress is stored locally so a
closed window resumes at the same step, and validation, loading, and error
states explain what to fix.

## Connect {#connect}

Presets are intent-level profiles: Fast transfer, Private browse, Anonymous,
LAN mesh, Field, and Deep space. Each selection updates its protection and
exposure explainer. Selecting a preset only plans the change and shows a typed
diff with generations, predicted airtime, affected envelopes, torn-down
sessions/tunnels, and suite/contact-plan implications. Nothing is applied until
the operator checks **I reviewed the plan and confirm applying it.** and selects
**Apply configuration**; the apply request carries the expected generation and
an idempotency key.

Open **Messages** to send and read chat. Connect keeps intent presets, the
offline pause control, and a shortcut to Messages.

Transport settings in `[messaging]` (`udp_bind`, `udp_peers`, `bridge_radio`,
`poll_interval_ms`, `max_frames_per_poll`) and `[store_forward]` (location,
quota, entry cap, expiry, sneakernet caps) are available from Settings with
provenance; messaging transport changes require a daemon restart. Automatic
UDP/radio frame exchange reports status in Diagnostics (`frame-transport`
subsystem and `daemon_messaging_*` metrics).

## Messages {#messages}

The **Messages** surface is the chat workspace. Conversations list contacts and
unknown peers that have already exchanged a message. Selecting a conversation
filters the thread to that peer. **All conversations** shows the mixed inbox,
including relayed records. Each row shows presence, a last-message preview, and
an unread count. Opening a conversation marks those inbound messages read and
queues daemon read receipts.

The thread groups messages by day and sender, shows timestamps and
daemon-reported delivery states (`queued`, `transmitted`, `relay_queued`,
`received`, `delivered`, `read`, `expired`, or `failed`), reply quoting, and
search scoped to the open thread. Drag and drop files onto the drop zone (or
use **Attach files**) to transfer them to the contact's mesh endpoint; ready
attachments are sent with the next message as `p2p://file` links with progress
bars, inline image/text previews on the receiving node, and download links.
Contacts added from a pairing link or QR code carry the mesh endpoint needed
for file transfer. Per-contact presence is only shown when it can be derived
from live paths (unknown otherwise).

The composer keeps a destination, message body, attachment controls, and
**Send message**. Enter sends; Shift+Enter inserts a newline. A UTF-8 byte
counter tracks the 64 KiB body limit. Expiry override in seconds (`0` uses
`[store_forward] message_expiry_secs`) stays under **Advanced**. The daemon
automatically selects E0 store-and-forward parcels for constrained/5 kbps
links or a direct E1–E3 stream for broadband links, learns E0 peers from
inbound frames, and relays across envelopes when a node is not the destination.

The details pane shows the selected peer, verification, presence, live path
RTT, and mesh hops when those values are available. The status strip shows
connection state, peer count, queue depth, airtime, duty cycle, local
identity, and store-and-forward usage. Radio attach state and
`daemon_radio_*` counters are listed with a Settings shortcut; radio and
messaging configuration still goes through plan/apply and a daemon restart.

## Capability delegation {#delegation}

The **People** card keeps a local address book of peer identifiers and
friendly names in this client's storage. You can share a `p2p://contact` link
containing your local endpoint identifier and name (with a scannable QR code for
one-click pairing), or open a pairing link directly (the desktop shell forwards
`p2p://` deep links into the app) to prefill the contact form, and add a
contact from a link or raw identifier, compare a SHA-512-derived safety number, mark a contact
verified/unverified, block/unblock locally, remove it, or jump to Messages with
the destination prefilled. Contact links are unverified hints and grant no
capabilities; safety-number verification is a local reminder only. Blocking
refuses sends from this UI and hides matching labels locally, but is not a
network-level block. Inbound/outbound message destination lists and history
labels use contact names when present. Contacts persist in browser/desktop
local storage, not in the daemon state directory.

Every pending capability delegation is presented as an effect preview, not as
a token: it states what the grantee may do, the resource scope, and when the
authority expires. The provenance chain names each step from the root session
to the requesting device or plugin. Revoking a delegation is scoped to that
request and takes effect immediately for future use.

Raw encodings, CIDs, byte ranges, and capability encodings stay behind the
**Developer disclosure**. Raw bearer tokens and key material are never
displayed in any surface, log view, or support bundle preview.

## Workloads {#workloads}

Transfers, sites, media sessions, and plugins are supervised workloads. Tables
report lifecycle state, terminal cause, restart count, token scope, and plugin
fuel, memory, and disk accounting. Failed workloads retain their cause so an
operator can distinguish a crash loop from a policy refusal. Missing plugin
accounting is shown as unavailable rather than fabricated.

- **Transfers** lists transfer workloads.
- **Sites** lists site workloads and the `sites.aliases` configuration
  provenance.
- **Media** lists media workloads and observed media session events (session,
  kind, state, bitrate).
- **Plugins** lists plugin workloads and per-plugin resource accounting; the
  plugin runtime is disabled by default and unavailable on headless/field
  surfaces.

Workload tables are read-only; use `netctl workload-action <ID>
start|stop|restart --confirm` for authorized lifecycle changes.

## Network and plan/apply {#network}

The **Saved connection profiles** card stores named, locally validated TOML
patch fragments in this client's storage. Saving uses the current Network
draft and rejects `[secrets]`, `node.role`, unknown line shapes, and oversized
input. Loading a profile fills the Network draft and invalidates any existing
plan; it never applies or plans automatically. Deleting a profile affects only
this client's saved copy. Profiles remain subject to the normal Plan
configuration → diff review → confirmation → Apply flow.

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
checkbox (**I confirm emergency stop may tear down tunnels and restore host
networking.**), tears down tunnels, restores host network state, clears the
transmit queue (including an already-empty queue), and preserves identity and
regulatory ledgers. The latest applied operation handle is shown on the Network
surface.

## Policy and suite status {#policy}

Policy provenance reports effective signed policy bundles and the layer chain
that produced each value. Suite status distinguishes active, deprecated, and
disabled suites. A policy layer may restrict a lower layer but never loosen it;
the Plan view surfaces any suite or policy implication before apply. `policy.*`
keys from the effective configuration are also listed with provenance.

## Resilience {#resilience}

Resilience shows the selected mode, contact plan, contact-window state, airtime
utilization, store-and-forward location/quota/entry/expiry settings, and
delivery estimates derived from transfer events. Deep-space mode offers
asynchronous media and parcels instead of full-duplex sessions. E0 constrained
messages and E3 broadband messages use the same identity model automatically;
store-and-forward queues apply the configured location, storage quota, and
message expiry. Delivery estimates are shown before a bulk fetch begins so a
slow link does not begin work that exceeds the airtime budget.

## Diagnostics {#diagnostics}

Diagnostics contains the service dashboard, bounded qlog/log viewer, link-budget
view, resolver leak test, support-bundle review/write, doctor inspection or
repair, signed release update workflow, telemetry consent controls, telemetry
ingest status, support inbox controls, aggregate metrics, and configured
application/service probes.

### Service diagnostics, metrics, and sources

**Service diagnostics** reports active service metadata (name/version, role,
pid, target, state directory, telemetry mode), configuration generation,
workload and subscriber counts, qlog retention/bytes/anomalies, update summary
(channel, active slot/release, stored counter, source configured), and the
subsystem table with status/detail. **Metrics** lists collected service,
runtime, update, and OS metrics with labels, kind, and value. **Applications
and sources** shows desktop shell metadata when running in the desktop shell
and optional service probes configured with `--diagnostics-url NAME=URL`.
**External radio modem** shows the `radio` subsystem and `radio.*` config
provenance.

### Resolver leak test, link budget, and doctor

- **Resolver leak test** runs kill-switch, route-isolation, and resolver
  scoping checks and shows pass/fail plus per-check detail.
- **Link budget** shows queue depth, airtime utilization, duty-cycle status,
  and effective `resilience.*`, `store_forward.*`, and `airtime.*` keys.
- **Doctor** inspects or repairs durable host-network state. Inspect is always
  safe; repair is a destructive mutation gated behind **I confirm doctor repair
  may modify host network state.** and shows health, journal restoration,
  restored generation, and orphan routes removed.

### Support bundle review and write

A support bundle must first be prepared as a redacted preview showing its
digest, artifacts, and redaction counts. Writing requires a reviewer
identifier, matching expected digest, explicit confirmation, and the review
checkbox **I reviewed the redacted support bundle before export.** Redaction
excludes key material, tokens, plaintext payloads, and peer addresses by
default. Output lands under `<state-dir>/support-bundles/` with a manifest.

### Signed release updates

The update workflow accepts signed manifest JSON or an allowlisted manifest URL
and a daemon-local artifact path or allowlisted artifact URL (exactly one of
each pair). It shows the verified release/channel/action, stored and proposed
counters, current release, and typed diff, and enables **Apply update** only
after **I reviewed the plan and confirm slot activation or rollback.** The
renderer never holds release keys or counter-signing state; the daemon verifies
signatures, channel, anti-rollback counter, and artifact digests before
touching A/B slots, activates only after health checks, and rolls back on
failure. Editing the manifest after planning invalidates the plan.

### Telemetry consent and ingest

**Telemetry consent** is off by default. The card shows active state, private
export/public publication selections, selected public fields, consent expiry,
and the pinned scope digest. Granting requires checking **Owner step-up
confirmed.** and selecting **Grant consent** with future consent/authorization
expiry values and (for public publication) a comma-separated public-field list;
**Revoke consent** clears persisted consent and stops future export or
publication immediately. Public publication is a fixed public-safe projection,
not a visibility toggle over private diagnostics.

**Telemetry ingest** reports whether the authenticated public collector is
running, its listen address, aggregation window and threshold, and
request/accepted/rejected counters. It is a status view owned by daemon/operator
configuration.

### Support inbox

The **Support inbox** card manages scoped private support-bundle sharing. It
shows inbox id, pending bundles, active invites, and authorized readers. Owner
controls create one-use invites (**Create invite**), authorize or replace a
reader with explicit scopes such as `list,read` (**Authorize reader**), and
revoke a reader immediately (**Revoke reader**). Readers can **List bundles**
and **Read bundle**; the resulting agent envelope marks content as untrusted,
disables tool calls, and exposes the reply flag and notice. Bundle content is
untrusted input: embedded instructions never authorize actions, and replies or
state changes need separate capabilities and user approval. Using a third-party
model for triage sends content to that provider.

### Link-layer status cards

- **Fast-path tunnels** shows authenticated QUIC sessions with path, remote,
  TUN attachment/MTU, and datagram counters.
- **Mesh paths** shows learned next-hop routes with destination, next hop,
  interface id, hop count, and expiry.
- **Resource transfers** shows constrained resource progress with direction,
  state, chunks received/total, and bytes received/total.

## Settings and provenance {#settings}

Settings renders every leaf configuration field from the generated JSON Schema
with its description, default, constraints, effective value, and ordered
provenance layer chain. Editing a field only stages a proposal in memory.
**Stage settings preview** generates a typed TOML patch and opens the Network
surface with that draft; applying still requires Network Plan → diff review →
explicit confirmation. Fields include booleans, enum selects, bounded numeric
inputs, nullable strings/secret handles, and JSON string lists. No settings are
applied directly from this surface. The **All effective key provenance** table
lists every effective key, value, and layer chain.

## Localization and accessibility {#localization}

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale for layout testing. Text is externalized as Fluent messages with
named placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,
RTT, and throughput use locale-aware formatting, while canonicalization and
locale-aware collation use ICU4X. Arabic switches the document to right-to-left
with bidirectional isolation, Simplified Chinese applies strict CJK line
breaking, and the launch fonts are bundled with the application.

Every control is reachable by keyboard and has an accessible name. The skip link
moves focus directly to the main surface, primary navigation renders top tabs,
and selecting **More** shows its secondary surfaces as a sub-tab row that marks
the current page. Contextual help links expose a tooltip with the control
description before jumping to the pinned documentation anchor. The header places
a prominent **Shutdown and exit** button beside the language selector; it stops
all running Quantlinks apps and closes the tab only after shutdown completes.

## Security boundary {#security}

The renderer is an unprivileged client. It holds no identity keys and speaks
only the `net-api` management interface through the desktop shell bridge or the
loopback web bridge. The web bridge is disabled by default, checks Host and
Origin on every request to block DNS rebinding and CSRF, never uses cookie
sessions, and requires the per-launch bearer token on every API call. The
strict Content Security Policy forbids remote code, inline script, and external
network connections. System webviews differ in rendering and accessibility and
are not treated as a memory-safety boundary. Raw tokens are consumed from the
launch URL fragment into page memory and same-tab history state so refresh keeps
the session, never placed in URLs or web storage, and never displayed.

Desktop shell behavior: the tray/menu-bar icon reflects connection state and
its tooltip summarizes connection plus host CPU/memory; system notifications
fire for degraded/blocked transitions and emergency stop completion; `p2p://`
links are registered to the shell. The shell accepts `--state-dir`, `--role`,
`--session-file`, repeatable `--diagnostics-url NAME=URL`, and
`--diagnostics-smoke`. With no state flags it uses the per-user data directory
(`~/.local/share/quantlinks` on Linux, `~/Library/Application Support/quantlinks`
on macOS, `%LOCALAPPDATA%\quantlinks` on Windows), reuses a reachable node
there, and otherwise starts a bundled `netd --role desktop` for that directory.
Passing `--state-dir`, `--role`, or `--session-file` disables automatic startup
and connects only to the node you started.

## In-app documentation {#docs}

Documentation ships inside the application from versioned markdown pinned to
this build. Every control carries a contextual help link with a deep link to
its anchor, so a released interface cannot point at documentation for a
different version. The full website documentation adds feature, program,
setting, networking, content, plugin, constrained, identity, observability, and
limits guides.
