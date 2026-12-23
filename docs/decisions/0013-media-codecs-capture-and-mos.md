# 0013 — Media codec engine boundary, deterministic reference codecs, capture adapters, and MOS estimates

- **Status:** accepted
- **Date:** 2026-12-18
- **Deciders:** maintainers

## Context

The media foundation established `CodecProvider` metadata, PTT half-duplex policy, frame
AEAD, playout scheduling, async media bundles, and quality harness hooks, but
the Opus/AV1/VP9 providers were descriptors only. Live media workloads require
encode/decode paths, capture/playback adapters, E0 live-media refusal,
half-duplex/PTT behavior end-to-end, and computed quality estimates without introducing an
unreviewed codec dependency or breaking `cargo deny` supply-chain policy.

## Decision

- Add the `CodecEngine` trait behind the existing logical `opus`, `av1`, and
  `vp9` codec identifiers with bounded `encode`, `decode`, and packet-loss
  concealment hooks.
- The default build ships deterministic portable reference codecs implemented
  in `net-media` using bounded XOR framing plus a truncated SHA-384 integrity
  suffix. They are honest CI/constrained-build alternatives: they are **not**
  libopus, AV1, or VP9 bitstream-interoperable encoders. Descriptor IDs remain
  logical wire identifiers for manifest/policy selection, and conformance
  documentation must not claim external codec interoperability unless a
  feature-gated external backend is reviewed and linked in a future ADR.
- Add `AudioCapture`/`AudioPlayback` device boundaries with deterministic
  `VirtualMicrophone`/`VirtualSpeaker` adapters for headless tests. Platform
  capture/UI integrations inject adapters; no ambient device access occurs in
  the sans-io core.
- Compute integer MOS-style and video quality estimates from bitrate, loss,
  jitter, RTT, frame rate/layers, and concealment state in `net-media`.
- Preserve the E0 live-media refusal and async-note parcel budget path; media
  frames continue to use fixed symmetric AEAD tags with no per-frame signature.

## Consequences

- Codec encode/decode/tamper/bounds, capture/playback, MOS monotonicity, and E0
  refusal are covered by deterministic tests with no external codec runtime.
- Anyone needing standards-interoperable Opus/AV1/VP9 audio/video pipelines
  must add a separately reviewed feature-gated backend and update conformance
  claims; the portable reference codecs must not be advertised as such.
- Quality estimates are deterministic control-plane indicators, not calibrated
  perceptual scores.

### Operational notes

- External Opus/AV1/VP9 backends are intentionally not bundled; a deployment
  requiring standards bitstream passthrough must add a separately reviewed
  feature-gated backend with licence, sanitizer, fuzzing, and supply-chain
  review.

## Alternatives considered

- **Link C codec libraries now:** rejected because it adds platform
  build/toolchain and licence review scope outside the portable reference
  codec profile.
- **Keep metadata-only providers:** rejected because encode/decode boundaries
  and quality/capture tests are required to exercise live media policy.
