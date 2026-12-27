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

The current connection intent section summarizes the active preset, derived
connection state, active peers, and the plain-language reason for that state.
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

Messages is organized into five titled sections: **Inbox and conversation**,
**New message**, **Shared files** (collapsed when empty), **Conversation
details**, and **Manual transport exchange**, all collapsed by default until opened. The details section shows the selected peer,
verification, and presence only; networking and radio data stay on Diagnostics
and Overview. Radio attach state and `daemon_radio_*` counters are listed on
Diagnostics with a Settings shortcut; radio and messaging configuration still
goes through plan/apply and a daemon restart.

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
and the pinned scope digest. Consent is persisted by the daemon in
`telemetry-consent.json`: a granted consent survives page refresh, reconnect,
and daemon restart until explicitly revoked, and the form reloads the persisted
selections instead of resetting them. Revoking writes the cleared state so it
also survives refresh and restart. Granting requires checking **Owner step-up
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
with its label, short hint, description, default, constraints, effective value,
and ordered provenance layer chain. Fields are grouped into task-oriented
sections: Identity and node, Network and messaging transport, DNS and resolver,
Routing, VPN, and security, and an Advanced section (collapsed by default) for
storage, radio, plugins, telemetry, cryptography, and key handles. Editing a
field stages it in the **Review and apply staged changes** bar, which lists each
staged key with its old and new value and stays visible until applied or
discarded. **Plan staged changes** requests a typed TOML diff and shows the
confirmation-gated **Apply staged changes** action directly on Settings; you can
also **Stage settings preview** to open the Network surface with the same draft.
Messaging, store-and-forward, radio, plugin, and telemetry fields are flagged as
requiring a daemon restart. The **All effective key provenance** table (under
Advanced) lists every effective key, value, and layer chain.

## Localization and accessibility {#localization}

Launch locales are English, French, Simplified Chinese, Arabic, Spanish, and a
pseudo-locale for layout testing. Text is externalized as Fluent messages with
named placeholders and CLDR plural and gender selectors. Dates, numbers, bytes,
RTT, and throughput use locale-aware formatting, while canonicalization and
locale-aware collation use ICU4X. Arabic switches the document to right-to-left
with bidirectional isolation, Simplified Chinese applies strict CJK line
breaking, and the launch fonts are bundled with the application.

Every control is reachable by keyboard and has an accessible name. Every titled
page section is collapsed by default and opens when its header is selected. The
skip link moves focus directly to the main surface. Primary navigation uses a left side
rail of task-oriented destinations (Overview, Contacts, Messages, Connect,
Network, Workloads, Policy & Resilience, Diagnostics, Settings, Setup, and
Docs), each with a Lucide icon and subtle motion that respects reduced-motion
preferences; legacy routes such as Transfers, Sites, Media, Plugins, Policy, and
Resilience resolve to the matching page and section. Contextual help links open
the exact pinned documentation section for that control, including options,
defaults, and effects. The header places a prominent **Shutdown and exit**
button beside the language selector; it stops all running Quantlinks apps and
closes the tab only after shutdown completes.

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

## Refresh status {#control-refresh}

The **Refresh** button reloads live status, diagnostics, explanation,
workloads, messages, logs, delegations, and workspace state from the local
net-api boundary without changing configuration. Use it after external changes
or when a live sample is missing. It preserves staged settings, drafts, and
confirmation gates.

## Connection check {#control-connection-check}

**Check connection** runs read-only calls (status, config explain, doctor
inspect, leak test, and diagnostics) and reports suite, duty-cycle, doctor, leak
test, peer/path, telemetry, and routing findings. It never repairs or mutates
anything. Each finding links to the surface that owns the fix.

## Intent preset {#control-connect-preset}

The preset selector and preset buttons choose an intent-level profile: Fast
transfer, Private browse, Anonymous, LAN mesh, Field, or Deep space. Selecting
one updates the protection/exposure explainer and requests a configuration plan.
Nothing is applied until you review the typed diff, check the confirmation box,
and choose **Apply configuration**. Field and Deep space restrict live media and
TUN VPN; LAN mesh disables public discovery; Anonymous enables relay and garlic
mixnet routing.

## Revocation {#control-delegation-revoke}

**Revoke this delegation** invalidates that single pending capability request
immediately for future use. It does not display or require the raw token. The
effect preview, resource scope, expiry, and provenance chain remain visible for
audit, and revocation is scoped to the selected request only.

## Relay routing control {#control-relay}

Relay mode is selected when active peers exist but no direct path is available,
or when an active VPN tunnel has no direct peer path. The Overview and Network
pages explain the derived state and why it applies. The Network relay controls
stage three routing keys:

- `routing.default_profile` — choose `direct-multipath` (prefer direct paths),
  `compact-spanning-mesh` (relay-assisted mesh), `garlic-mixnet` (privacy hops),
  or `constrained-parcel` (E0 constrained links).
- `routing.allow_relay` — default `false`; allows traffic to use relay peers
  when a direct path is unavailable and allows this node to forward relay
  traffic for others.
- `routing.allow_garlic` — default `false`; enables privacy-routed garlic paths
  and requires `routing.allow_relay = true`.

Changing a relay control stages the matching TOML key and invalidates any stale
plan. Review and apply it through Settings or Network plan/apply. To change the
node's preset-level defaults, use Connect; to change persistent values, use
Settings.

## Kill switch {#control-kill-switch}

The **Kill switch** toggle stages `vpn.kill_switch`. When enabled, non-tunnel
traffic is blocked while the tunnel is down; the switch is bound to tunnel
liveness and repairs firewall state on reconnect. It never applies immediately:
plan the configuration, review the diff, confirm, and apply. The default is
`false`.

## Network plan {#control-network-plan}

Edit the desired TOML patch or stage changes from Settings/relay controls, then
select **Plan configuration**. The daemon returns a typed diff with expected and
next generations, predicted airtime, affected envelopes, torn-down sessions and
tunnels, and suite/contact-plan implications. Editing the draft or settings
after planning invalidates the plan so a stale diff cannot be applied.

## Apply configuration {#control-apply-config}

**Apply configuration** is enabled only after **I reviewed the plan and confirm
applying it.** is checked and a current plan exists. The request carries the
expected generation and an idempotency key; a stale generation is rejected
instead of overwriting newer state. Applying reloads live state and clears the
staged settings and plan.

## Settings apply {#control-settings-apply}

Settings stages edits in memory and shows them in the persistent **Review and
apply staged changes** bar with old and new values. **Plan staged changes**
builds the typed TOML patch, requests a plan, and shows the diff and
confirmation-gated **Apply staged changes** button on the same page.
**Stage settings preview** instead opens Network with the draft so you can keep
editing TOML before planning. **Discard staged changes** clears the proposal.
Restart-required entries are labelled in their fields and in the documentation
reference; applying writes the configuration, and the daemon must restart for
those keys to take effect.

## Send message {#control-message-send}

**Send message** queues the message for the selected destination, or sends it
over an active stream when available. Enter sends and Shift+Enter adds a new
line; the body limit is 64 KiB UTF-8. Ready attachments are uploaded and
included as `p2p://file` links. Sending requires a destination and either body
text or a ready attachment; blocked contacts are refused locally.

## Language selector {#control-locale}

The language selector switches the interface between English, French,
Simplified Chinese, Arabic, Spanish, and the pseudo-locale used for expansion
testing. Arabic switches the document to right-to-left and CJK locales apply
strict line breaking. The choice is stored locally in the browser/desktop
profile and can be overridden with the `locale` query parameter.

## Resolver leak test {#control-leak-test}

**Run leak test** checks kill-switch firewall state, route isolation, and
resolver scoping, then reports pass/fail with per-check detail. It is read-only
and does not change firewall, route, or DNS configuration. A failure means one
or more containment checks need review in Network or Settings.

## Doctor inspect and repair {#control-doctor}

**Inspect network state** is read-only and reports health, journal restoration,
restored generation, and orphan routes. **Repair network state** is destructive:
it requires checking **I confirm doctor repair may modify host network state.**
before running, then repairs durable host-network state and restores firewall,
resolver, and routing state. The result is shown in the card and notice region.

## Support bundle {#control-support-bundle}

**Prepare redacted bundle** creates a preview with digest, artifacts, and
redaction counts. **Write approved bundle** requires a reviewer identifier,
matching expected digest, the reviewed disclosure confirmation, and the
redaction checklist. Redaction removes key material, tokens, plaintext payloads,
and peer addresses by default. Output goes under `<state-dir>/support-bundles/`.

## Signed release update {#control-release-update}

Enter either signed manifest JSON or an allowlisted manifest URL, and either a
daemon-local artifact path or an artifact URL (one of each pair, not both).
**Plan update** verifies signature, channel, anti-rollback counter, and digests
and shows release, channel, action, stored/proposed counters, and typed diff.
**Apply update** requires confirming the reviewed plan, activates the A/B slot
only after health checks, and rolls back on failure. Editing the manifest after
planning invalidates the plan.

## Settings reference {#settings-reference}
Each setting below is also linked directly from its contextual help button in Settings. The section name is the task group where the control appears, followed by its TOML key, type, default, options or constraints, and effect. Apply changes from the Settings staged-changes bar; changes in messaging, store-and-forward, radio, plugins, and telemetry require a daemon restart.

## Setting `contribution.download_limit_kbps` {#setting-contribution-download-limit-kbps}

**Control:** `contribution.download_limit_kbps` in the **Network and messaging transport** section.

**Type:** number. **Default:** `0`.

**Effect:** Inbound traffic limit in kilobits per second (`0` means unlimited).

**Options and constraints:** Range: 0 to 10000000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `contribution.storage_limit_mib` {#setting-contribution-storage-limit-mib}

**Control:** `contribution.storage_limit_mib` in the **Network and messaging transport** section.

**Type:** number. **Default:** `0`.

**Effect:** Storage offered to store-and-forward and peer storage in MiB (`0` disables contribution).

**Options and constraints:** Range: 0 to 1048576.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `contribution.upload_limit_kbps` {#setting-contribution-upload-limit-kbps}

**Control:** `contribution.upload_limit_kbps` in the **Network and messaging transport** section.

**Type:** number. **Default:** `0`.

**Effect:** Outbound traffic limit in kilobits per second (`0` means unlimited).

**Options and constraints:** Range: 0 to 10000000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `crypto.require_post_quantum` {#setting-crypto-require-post-quantum}

**Control:** `crypto.require_post_quantum` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `true`.

**Effect:** Require post-quantum primitives.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `crypto.rotation_months` {#setting-crypto-rotation-months}

**Control:** `crypto.rotation_months` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `12`.

**Effect:** Key rotation interval in months (1-120).

**Options and constraints:** Range: 1 to 120.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `crypto.suite_floor` {#setting-crypto-suite-floor}

**Control:** `crypto.suite_floor` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `1`.

**Effect:** Minimum suite ID (non-zero; policy bundles may raise but never lower it).

**Options and constraints:** Range: 1 to 65535.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `dns.stub_enabled` {#setting-dns-stub-enabled}

**Control:** `dns.stub_enabled` in the **DNS and resolver** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Enable the local UDP DNS stub/forwarder.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `dns.stub_listen` {#setting-dns-stub-listen}

**Control:** `dns.stub_listen` in the **DNS and resolver** section.

**Type:** text. **Default:** `127.0.0.1:5353`.

**Effect:** Stub listen address (`host:port` or `ip:port`).

**Options and constraints:** Length: 3 to 255.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `dns.upstream` {#setting-dns-upstream}

**Control:** `dns.upstream` in the **DNS and resolver** section.

**Type:** text. **Default:** `null`.

**Effect:** Optional upstream UDP DNS resolver (`host:port` or `ip:port`).

**Options and constraints:** Length: 3 to 255. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `media.max_video_bitrate_bps` {#setting-media-max-video-bitrate-bps}

**Control:** `media.max_video_bitrate_bps` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `500000`.

**Effect:** Maximum video bitrate in bits per second (100,000-2,000,000).

**Options and constraints:** Range: 100000 to 2000000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `media.max_video_fps` {#setting-media-max-video-fps}

**Control:** `media.max_video_fps` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `2`.

**Effect:** Maximum video frames per second (1-5).

**Options and constraints:** Range: 1 to 5.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `media.ptt_enabled` {#setting-media-ptt-enabled}

**Control:** `media.ptt_enabled` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Enable push-to-talk voice.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `media.video_enabled` {#setting-media-video-enabled}

**Control:** `media.video_enabled` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Enable one-way live video.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `messaging.bridge_radio` {#setting-messaging-bridge-radio}

**Control:** `messaging.bridge_radio` in the **Network and messaging transport** section.

**Type:** boolean. **Default:** `true`.

**Effect:** Automatically bridge live radio modem frames when `[radio]` is enabled.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `messaging.max_frames_per_poll` {#setting-messaging-max-frames-per-poll}

**Control:** `messaging.max_frames_per_poll` in the **Network and messaging transport** section.

**Type:** number. **Default:** `256`.

**Effect:** Maximum outbound frames drained per poll pass (1-1,024).

**Options and constraints:** Range: 1 to 1024.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `messaging.poll_interval_ms` {#setting-messaging-poll-interval-ms}

**Control:** `messaging.poll_interval_ms` in the **Network and messaging transport** section.

**Type:** number. **Default:** `20`.

**Effect:** Transport worker poll interval in milliseconds (1-5,000).

**Options and constraints:** Range: 1 to 5000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `messaging.udp_bind` {#setting-messaging-udp-bind}

**Control:** `messaging.udp_bind` in the **Network and messaging transport** section.

**Type:** text. **Default:** `null`.

**Effect:** Optional UDP bind address (`host:port` or `ip:port`); `null` uses an automatic ephemeral UDP bind.

**Options and constraints:** Length: 3 to 255. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `messaging.udp_peer_ids` {#setting-messaging-udp-peer-ids}

**Control:** `messaging.udp_peer_ids` in the **Network and messaging transport** section.

**Type:** list. **Default:** `[]`.

**Effect:** Expected mesh `EndpointId` (32 hex chars) for each `udp_peers` entry.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `messaging.udp_peers` {#setting-messaging-udp-peers}

**Control:** `messaging.udp_peers` in the **Network and messaging transport** section.

**Type:** list. **Default:** `[]`.

**Effect:** UDP peer endpoints (`host:port`) that receive outbound frames.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `network.allowed_routing_profiles` {#setting-network-allowed-routing-profiles}

**Control:** `network.allowed_routing_profiles` in the **Network and messaging transport** section.

**Type:** list. **Default:** `["direct-multipath"]`.

**Effect:** Allowed routing profiles (non-empty, unique).

**Options and constraints:** At least 1 item(s). Items must be unique.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `network.dht_bootstrap` {#setting-network-dht-bootstrap}

**Control:** `network.dht_bootstrap` in the **Network and messaging transport** section.

**Type:** list. **Default:** `[]`.

**Effect:** DHT bootstrap endpoints (each 1-255 bytes, no control characters).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `network.enable_dht` {#setting-network-enable-dht}

**Control:** `network.enable_dht` in the **Network and messaging transport** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Enable DHT discovery (E2+ only).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `network.interfaces` {#setting-network-interfaces}

**Control:** `network.interfaces` in the **Network and messaging transport** section.

**Type:** list. **Default:** `[]`.

**Effect:** Additional mesh interfaces configured alongside the legacy `[radio]` modem.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `network.listen_port` {#setting-network-listen-port}

**Control:** `network.listen_port` in the **Network and messaging transport** section.

**Type:** number. **Default:** `4433`.

**Effect:** Local listen port (0 = ephemeral).

**Options and constraints:** Range: 0 to 65535.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `network.max_peers` {#setting-network-max-peers}

**Control:** `network.max_peers` in the **Network and messaging transport** section.

**Type:** number. **Default:** `64`.

**Effect:** Maximum connected peers (1-4096).

**Options and constraints:** Range: 1 to 4096.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `node.display_name` {#setting-node-display-name}

**Control:** `node.display_name` in the **Identity and node** section.

**Type:** text. **Default:** `null`.

**Effect:** Optional display name (1-64 printable bytes, no control characters).

**Options and constraints:** Length: 1 to 64. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `node.link_rate_bps` {#setting-node-link-rate-bps}

**Control:** `node.link_rate_bps` in the **Identity and node** section.

**Type:** number. **Default:** `null`.

**Effect:** Optional measured link rate in bits per second for preset validation (must be non-zero when set).

**Options and constraints:** Range: 1 to —. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `node.preset` {#setting-node-preset}

**Control:** `node.preset` in the **Identity and node** section.

**Type:** enum/select. **Default:** `fast-transfer`.

**Effect:** Intent preset.

**Options and constraints:** Allowed values: `fast-transfer`, `private-browse`, `anonymous`, `lan-mesh`, `field`, `deep-space`.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `node.role` {#setting-node-role}

**Control:** `node.role` in the **Identity and node** section.

**Type:** enum/select. **Default:** `desktop`.

**Effect:** Node role.

**Options and constraints:** Allowed values: `desktop`, `headless-relay`, `field-relay`, `appliance`, `ci`.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `plugins.enabled` {#setting-plugins-enabled}

**Control:** `plugins.enabled` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Enable plugin runtime (not available on E0/field-relay).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `plugins.max_disk_bytes` {#setting-plugins-max-disk-bytes}

**Control:** `plugins.max_disk_bytes` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `67108864`.

**Effect:** Maximum plugin disk bytes (non-zero).

**Options and constraints:** Range: 1 to —.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `plugins.max_fuel` {#setting-plugins-max-fuel}

**Control:** `plugins.max_fuel` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `10000000`.

**Effect:** Maximum plugin fuel (non-zero).

**Options and constraints:** Range: 1 to —.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `plugins.max_memory_bytes` {#setting-plugins-max-memory-bytes}

**Control:** `plugins.max_memory_bytes` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `16777216`.

**Effect:** Maximum plugin memory bytes (1 byte to 1,073,741,824 bytes).

**Options and constraints:** Range: 1 to 1073741824.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.bandwidth_khz` {#setting-radio-bandwidth-khz}

**Control:** `radio.bandwidth_khz` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `null`.

**Effect:** Channel bandwidth in kHz (required when enabled).

**Options and constraints:** Range: 1 to 65535. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.baud` {#setting-radio-baud}

**Control:** `radio.baud` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `115200`.

**Effect:** Serial baud rate (non-zero).

**Options and constraints:** Range: 1 to —.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.coding_rate` {#setting-radio-coding-rate}

**Control:** `radio.coding_rate` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `null`.

**Effect:** LoRa coding rate denominator (5-8 for 4/5-4/8).

**Options and constraints:** Range: 5 to 8. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.device` {#setting-radio-device}

**Control:** `radio.device` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Serial device path or COM port (required when enabled).

**Options and constraints:** Length: 1 to 255. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.enabled` {#setting-radio-enabled}

**Control:** `radio.enabled` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Enable the external radio modem.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.frequency_hz` {#setting-radio-frequency-hz}

**Control:** `radio.frequency_hz` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `null`.

**Effect:** Carrier frequency in Hz (required when enabled).

**Options and constraints:** Range: 1 to —. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.kind` {#setting-radio-kind}

**Control:** `radio.kind` in the **Advanced** section (collapsed Advanced section).

**Type:** enum/select. **Default:** `rnode`.

**Effect:** Modem serial protocol.

**Options and constraints:** Allowed values: `rnode`, `kiss`.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.mtu` {#setting-radio-mtu}

**Control:** `radio.mtu` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `255`.

**Effect:** E0 payload MTU in bytes (1-255).

**Options and constraints:** Range: 1 to 255.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.region_preset` {#setting-radio-region-preset}

**Control:** `radio.region_preset` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Optional regional preset used for radio parameters not set explicitly.

**Options and constraints:** Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.spreading_factor` {#setting-radio-spreading-factor}

**Control:** `radio.spreading_factor` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `null`.

**Effect:** LoRa spreading factor (7-12).

**Options and constraints:** Range: 7 to 12. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `radio.tx_power_dbm` {#setting-radio-tx-power-dbm}

**Control:** `radio.tx_power_dbm` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `null`.

**Effect:** Transmit power in dBm (-20 to 30).

**Options and constraints:** Range: -20 to 30. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `resilience.contact_plan_id` {#setting-resilience-contact-plan-id}

**Control:** `resilience.contact_plan_id` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Active contact-plan identifier (1-128 printable bytes, no control characters).

**Options and constraints:** Length: 1 to 128. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `resilience.deep_space_mode` {#setting-resilience-deep-space-mode}

**Control:** `resilience.deep_space_mode` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Deep-space/blackout operation mode.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `resilience.max_rtt_ms` {#setting-resilience-max-rtt-ms}

**Control:** `resilience.max_rtt_ms` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `2000`.

**Effect:** Maximum tolerated RTT in milliseconds (1-600,000).

**Options and constraints:** Range: 1 to 600000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `routing.allow_garlic` {#setting-routing-allow-garlic}

**Control:** `routing.allow_garlic` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Permit garlic mixnet paths (requires `allow_relay = true`).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `routing.allow_relay` {#setting-routing-allow-relay}

**Control:** `routing.allow_relay` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Permit relay paths.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `routing.default_profile` {#setting-routing-default-profile}

**Control:** `routing.default_profile` in the **Routing, VPN, and security** section.

**Type:** enum/select. **Default:** `direct-multipath`.

**Effect:** Default routing profile.

**Options and constraints:** Allowed values: `direct-multipath`, `compact-spanning-mesh`, `garlic-mixnet`, `constrained-parcel`.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `routing.max_hop_count` {#setting-routing-max-hop-count}

**Control:** `routing.max_hop_count` in the **Routing, VPN, and security** section.

**Type:** number. **Default:** `4`.

**Effect:** Maximum hop count (1-32).

**Options and constraints:** Range: 1 to 32.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `secrets.node_key_handle` {#setting-secrets-node-key-handle}

**Control:** `secrets.node_key_handle` in the **Advanced** section (collapsed Advanced section).

**Type:** secret handle/reference. **Default:** `null`.

**Effect:** Node key keystore handle.

**Options and constraints:** Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `secrets.user_identity_handle` {#setting-secrets-user-identity-handle}

**Control:** `secrets.user_identity_handle` in the **Advanced** section (collapsed Advanced section).

**Type:** secret handle/reference. **Default:** `null`.

**Effect:** User identity key keystore handle.

**Options and constraints:** Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `store_forward.location` {#setting-store-forward-location}

**Control:** `store_forward.location` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Optional store-and-forward storage directory. Relative paths resolve under `<state-dir>`; `null` uses `<state-dir>/workloads/dtn`.

**Options and constraints:** Length: 1 to 4096. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `store_forward.max_bytes` {#setting-store-forward-max-bytes}

**Control:** `store_forward.max_bytes` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `67108864`.

**Effect:** Maximum total bytes held in store-and-forward custody (1 B to 1 `TiB`).

**Options and constraints:** Range: 1 to 1099511627776.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `store_forward.max_entries` {#setting-store-forward-max-entries}

**Control:** `store_forward.max_entries` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `4096`.

**Effect:** Maximum queued store-and-forward messages (1-1,000,000).

**Options and constraints:** Range: 1 to 1000000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `store_forward.max_sneakernet_bundles` {#setting-store-forward-max-sneakernet-bundles}

**Control:** `store_forward.max_sneakernet_bundles` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `64`.

**Effect:** Maximum stored sneakernet bundles (1-65,535).

**Options and constraints:** Range: 1 to 65535.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `store_forward.max_sneakernet_bytes` {#setting-store-forward-max-sneakernet-bytes}

**Control:** `store_forward.max_sneakernet_bytes` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `4194304`.

**Effect:** Maximum total sneakernet bundle bytes (1 B to 1 `TiB`).

**Options and constraints:** Range: 1 to 1099511627776.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `store_forward.message_expiry_secs` {#setting-store-forward-message-expiry-secs}

**Control:** `store_forward.message_expiry_secs` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `2592000`.

**Effect:** Default message expiry in seconds (1 second to 365 days).

**Options and constraints:** Range: 1 to 31536000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.ingest_admin_token_file` {#setting-telemetry-ingest-admin-token-file}

**Control:** `telemetry.ingest_admin_token_file` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Optional file containing the 64-hex-character ingest admin token.

**Options and constraints:** Length: 1 to 4096. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.ingest_enabled` {#setting-telemetry-ingest-enabled}

**Control:** `telemetry.ingest_enabled` in the **Advanced** section (collapsed Advanced section).

**Type:** boolean. **Default:** `false`.

**Effect:** Start the daemon-owned authenticated public telemetry ingest service.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.ingest_listen` {#setting-telemetry-ingest-listen}

**Control:** `telemetry.ingest_listen` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `127.0.0.1:4319`.

**Effect:** Ingest bind address (`ip:port` socket address); defaults to loopback.

**Options and constraints:** Length: 3 to 255.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.ingest_threshold` {#setting-telemetry-ingest-threshold}

**Control:** `telemetry.ingest_threshold` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `2`.

**Effect:** Minimum distinct-node cell threshold (2-10,000).

**Options and constraints:** Range: 2 to 10000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.ingest_window_ms` {#setting-telemetry-ingest-window-ms}

**Control:** `telemetry.ingest_window_ms` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `3600000`.

**Effect:** Public aggregation window in milliseconds (1 ms to 24 hours).

**Options and constraints:** Range: 1 to 86400000.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `telemetry.public_submit_url` {#setting-telemetry-public-submit-url}

**Control:** `telemetry.public_submit_url` in the **Advanced** section (collapsed Advanced section).

**Type:** text. **Default:** `null`.

**Effect:** Optional HTTP collector endpoint in `host:port` URL form used by the node-side public telemetry submission client.

**Options and constraints:** Length: 8 to 2048. Nullable; leave empty to write `null` where supported.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed. **Requires a daemon restart.**

## Setting `version` {#setting-version}

**Control:** `version` in the **Advanced** section (collapsed Advanced section).

**Type:** number. **Default:** `1`.

**Effect:** Schema version (must be `1`).

**Options and constraints:** Range: 0 to —.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.dns_mode` {#setting-vpn-dns-mode}

**Control:** `vpn.dns_mode` in the **Routing, VPN, and security** section.

**Type:** enum/select. **Default:** `disabled`.

**Effect:** DNS mode.

**Options and constraints:** Allowed values: `disabled`, `local-split`, `remote`.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.enabled` {#setting-vpn-enabled}

**Control:** `vpn.enabled` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Enable VPN workload (not available on E0/field-relay).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.exit_node` {#setting-vpn-exit-node}

**Control:** `vpn.exit_node` in the **Routing, VPN, and security** section.

**Type:** text. **Default:** ``.

**Effect:** Preferred mesh endpoint identifier (32 lowercase hex characters) to use as the VPN exit node. Empty lets the daemon choose.

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.kill_switch` {#setting-vpn-kill-switch}

**Control:** `vpn.kill_switch` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Enable kill switch (bound to tunnel liveness).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.routes` {#setting-vpn-routes}

**Control:** `vpn.routes` in the **Routing, VPN, and security** section.

**Type:** list. **Default:** `[]`.

**Effect:** VPN route prefixes (each CIDR-like `address/prefix`, 1-64 bytes, no control characters).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Setting `vpn.split_tunnel` {#setting-vpn-split-tunnel}

**Control:** `vpn.split_tunnel` in the **Routing, VPN, and security** section.

**Type:** boolean. **Default:** `false`.

**Effect:** Enable split tunneling (platform capability-dependent).

**Apply:** Edit the value in Settings to stage it, then use **Plan staged changes** and **Apply staged changes**. Nothing applies until the plan is confirmed.

## Telemetry consent {#control-telemetry-consent}

Telemetry consent is off by default. **Enable private export** allows local
operator export; **Enable public publication** allows the fixed public-safe
projection with the comma-separated **Public fields** list (defaults to
protocol_version, platform_family, interface_class, uptime_bucket,
peer_count_bucket, path_types, delivered_count, and dropped_count). Choose
future **Consent expires (ms)** and **Authorization expires (ms)** timestamps and
check **Owner step-up confirmed.** before **Grant consent**. The daemon persists
the grant in `telemetry-consent.json`; refreshing the page, reconnecting, or
restarting the daemon keeps the enabled selections and expiry visible until
**Revoke consent** clears the persisted state and stops future export or
publication immediately.

## Workload lifecycle actions {#control-workload-actions}

Each supervised workload section on **Workloads** has a confirmation checkbox and per-row **Start**, **Stop**, and **Restart** controls. Confirming the section enables the controls; selecting one calls the daemon workload supervisor with an idempotency key, records the operation handle, and refreshes workload state. Use these controls for transfers, sites, media, plugins, tunnel workloads, and other supervised kinds instead of editing host services directly. The same lifecycle actions remain available through `netctl workload-action <ID> start|stop|restart --confirm`.

## Start a transfer {#control-start-transfer}

The **Start a transfer** panel on **Workloads → Transfers** initiates an outbound constrained resumable resource transfer. Enter the destination contact's 32-character lowercase hexadecimal mesh endpoint, then provide either a text payload or choose a file. The file is read locally in the renderer, converted to bytes, and sent through the local API; no attachment leaves the device except to the selected endpoint. On success the returned resource id and byte count are shown, and progress appears in **Active resource transfers** and **Diagnostics → Resource transfers**. For ordinary chat attachments, use **Messages** instead; both paths use the same verified resource transfer layer.

## Host and share a site {#control-host-site}

The **Host and share a site** panel on **Workloads → Sites** creates a local `p2p://share/<id>` descriptor for a site target path or alias and lists hosted site links with copy, preview, and delete actions. Site content must be published as signed manifests and assets for the site gateway; the panel starts/stops the supervised site workload through its lifecycle controls. Serve hosted sites through the local HTTP/3 gateway at `/p2p/<site>/`. Site hosting is unavailable on E0/field-relay roles.

## Media and call controls {#control-media-controls}

The **Media and call controls** panel on **Workloads → Media** stages `media.ptt_enabled`, `media.video_enabled`, `media.max_video_fps`, and `media.max_video_bitrate_bps` for the normal Network plan/apply flow, and the media workload table exposes start/stop/restart lifecycle actions. Push-to-talk voice and one-way live video are bounded desktop features; live media is rejected on E0/field-relay roles, while asynchronous voice/video notes use store-and-forward parcels. Observed media session rows show session id, kind, state, and bitrate from daemon push events.

## Manual transport exchange {#control-message-transport}

The **Manual transport exchange** section on **Messages** exposes the explicit frame hand-off path for environments where automatic UDP/radio exchange is unavailable. **Transmit queued frames** drains up to the requested number of due outbound/relay frames and reports the count and remaining queue. **Ingest frames** accepts a JSON array of message-frame objects (`message_id`, `source`, `destination`, `envelope`, and `bytes`) and reports accepted, received, relayed, and rejected counts. Automatic exchange remains the normal path when `[messaging]` transport and radio bridging are configured.

## GitHub repository {#control-github}

The left rail footer links to the quantlinks GitHub repository at
`https://github.com/quantlinks/quantlinks`. The link opens in a new browser
context with `noopener noreferrer`, giving direct access to source code,
issues, discussions, and releases without embedding remote content inside the
renderer.
