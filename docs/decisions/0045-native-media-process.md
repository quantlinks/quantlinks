# 0045 — Native media process, codecs, and live media transport

- **Status:** accepted
- **Date:** 2026-12-30
- **Deciders:** maintainers / owner

## Context

Renderers requested camera and microphone access directly with
`getUserMedia`, which left capture invisible when the window was closed and
tied codecs and device permissions to the web view. `net-media` established
sans-io policy, frame encryption, and playout buffers, and ADR 0013 required a
native codec/capture path.

## Decision

`crates/net-media` remains sans-io and adds a video capture boundary,
deterministic virtual camera, payload fragmentation, and a per-session channel
with per-direction keys, replay protection, and playout admission.

Device and codec dependencies live in the separate locked workspace
`crates/quantlinks-media`, which builds the per-user `quantlinks-media`
process. It connects to the daemon over a user-scoped authenticated local
socket, polls only sessions the daemon has authorized, opens devices only for
those sessions, exchanges encoded frames, and shows a native capture indicator
with a stop control. Audio uses libopus through `opus2` (MIT/Apache-2.0,
bundled build); AV1 encoding uses `rav1e` (BSD-2-Clause) and decoding uses
`rav1d-safe` (AGPL-3.0-only or commercial, used here under AGPL-3.0-only);
audio devices use `cpal` (Apache-2.0); cameras use `nokhwa` (Apache-2.0).
All are in the existing allowed license set; `cargo deny` runs on the release
workspace and the native dependency build needs cmake/C toolchain plus
libasound/libv4l headers on Linux, which the release and CI workflows install.
Virtual devices keep tests headless.

Media sessions negotiate mode, direction, codec, limits, and expiry over the
workflow channel. Capture begins only after recipient acceptance; sessions end
on heartbeat timeout, link loss, block, pause, or loss of the media process.
PTT press/release carries a short lease and `PttController` floor control.
The renderer only sends session commands and draws low-rate preview frames
provided by the daemon; it no longer calls `getUserMedia`. Voice and video
notes are recorded/played by the media process and travel as accepted file
transfers. `media.ptt_enabled` and `media.video_enabled` default off, and the
UI offers to enable them.

## Consequences

### Positive

- Capture stays visible and stoppable without the renderer, and permissions
  stay with the user's login session.
- Codec and device dependencies stay out of the daemon and release gates fail
  closed until packaged evidence exists.

### Negative / costs

- Native builds need codec/device toolchains on all three platforms.
- The media process is an additional per-user component to install and sign.

### Follow-ups

- Add packaged capture smoke evidence per OS before opening the media gate.
