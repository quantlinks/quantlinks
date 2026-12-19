# quantlinks control plane guide

This guide is pinned to the running UI build. Every control links to the section
that describes its effect and authority.

## Overview {#overview}

The Overview shows the advertised node role, active preset, configuration
generation, envelope, queue depth, airtime utilization, suite state, and the
active contact window. Per-path throughput and RTT are derived from the push
event stream. The daemon role controls which surfaces are valid: `HeadlessRelay`
and `Appliance` nodes expose relay administration without a user identity, and
`FieldRelay` nodes are restricted to the E0 parcel plane.

## Connect {#connect}

Presets are intent-level profiles. Each preset explains what it protects and
what it exposes before a configuration plan is generated. Fast transfer favors
throughput, Private browse isolates overlay traffic, Anonymous routes through
overlay guards, LAN mesh keeps traffic local, Field selects the E0 parcel
plane, and Deep space selects asynchronous contact-window delivery. The UI never
applies a plan silently; the Network surface produces a typed diff first.

## Capability delegation {#delegation}

Every capability delegation is presented as an effect preview, not as a token.
The preview states what the grantee may do, which resource is in scope, and
when the authority expires. The provenance chain names each delegation step from
the root session to the requesting plugin or device. Revoking a delegation is
scoped to that request and takes effect immediately for future use.

Raw encodings, CIDs, byte ranges, and capability encodings stay behind the
Developer disclosure. Raw bearer tokens and key material are never displayed in
any surface, log view, or support bundle preview.

## Workloads {#workloads}

Transfers, sites, media sessions, and plugins are supervised workloads. The
tables report lifecycle state, terminal cause, restart count, token scope, and
plugin fuel, memory, and disk accounting. A failed workload keeps its cause so
that an operator can distinguish a crash loop from a policy refusal.

## Network and plan/apply {#network}

The Network surface shows effective network, routing, resolver, and VPN keys
with their complete provenance chain. The kill switch is bound to tunnel
liveness rather than to a daemon-local refusal to forward. Editing the desired
TOML and selecting Plan produces a typed diff, the predicted airtime cost per
day, affected envelopes, torn-down sessions and tunnels, and suite or contact
plan implications. Apply requires an explicit confirmation checkbox and sends
the expected generation and an idempotency key so that a stale plan fails
instead of overwriting newer state.

## Policy and suite status {#policy}

Policy provenance reports the effective signed policy bundle and the layer
chain that produced each value. Suite status distinguishes active, deprecated,
and disabled suites. A policy layer may restrict a lower layer but never loosen
it; the Plan view surfaces any suite or policy implication before apply.

## Resilience {#resilience}

Resilience shows the selected mode, contact plan, contact-window state, airtime
utilization, and delivery estimates derived from transfer events. Deep-space
mode offers asynchronous media and parcels instead of full-duplex sessions.
Delivery estimates are shown before a bulk fetch begins so a slow link does not
begin work that exceeds the airtime budget.

## Diagnostics {#diagnostics}

Diagnostics contains the bounded qlog viewer, link-budget view, resolver leak
test, support-bundle review/write, doctor inspection or repair, the signed
release update workflow, the unified service diagnostics dashboard, and
aggregated application/source probes. A support bundle must first be prepared
as a redacted preview, showing its digest, artifacts, and redaction counts;
writing an approved bundle requires a reviewer identifier, matching expected
digest, and explicit confirmation. The redaction pipeline excludes key
material, tokens, plaintext payloads, and peer addresses by default. Doctor
repair is a destructive mutation and requires explicit confirmation. The
update workflow accepts signed manifest JSON or an allowlisted manifest URL and
a daemon-local artifact path or artifact URL, shows the verified
release/channel/action, counters, current release, and diff, and only enables
apply after the operator confirms slot activation or rollback. The renderer
never holds release keys or counter-signing state; the daemon verifies
signatures, channel, anti-rollback counter, and artifact digests before
touching A/B slots. The dashboard reports service metadata, subsystem status,
qlog counters, update state, collected runtime/update/OS metrics, desktop shell
metadata, and optional configured service probes; the desktop tray tooltip
summarizes connection and host CPU/memory diagnostics.

## Settings and provenance {#settings}

Settings forms are generated from the schema and populated from the effective
configuration explanation. Each field shows the value and the ordered layer
chain that produced it. Changing a field only prepares a proposal; applying it
still goes through plan-then-apply on the Network surface.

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

The renderer is an unprivileged client. It holds no identity keys and speaks only
the `net-api` management interface through the desktop shell bridge or the
loopback web bridge. The web bridge is disabled by default, checks Host and
Origin on every request to block DNS rebinding and CSRF, never uses cookie
sessions, and requires the per-launch bearer token on every API call. The strict
Content Security Policy forbids remote code, inline script, and external
network connections. System webviews differ in rendering and accessibility and
are not treated as a memory-safety boundary.

## In-app documentation {#docs}

Documentation ships inside the application from versioned markdown pinned to
this build. Every control carries a contextual help link with a deep link to its
anchor, so a released interface cannot point at documentation for a different
version.
