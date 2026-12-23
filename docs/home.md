# quantlinks documentation

quantlinks is a cross-platform, post-quantum peer-to-peer network and service
stack in Rust. It unifies encrypted chat, direct file transfer, decentralized
web hosting, private and group VPNs, sandboxed services, and real-time or
asynchronous voice and video over one post-quantum identity, capability, and
transport substrate.

The same system is designed to run from broadband and fiber links down to
constrained 5 bps radio, optical, and store-and-forward links. Every path,
workload, capability, and policy decision is explicit about its envelope,
routing profile, wire cost, and authority.

![quantlinks desktop and web control plane overview](assets/screenshots/overview.png "quantlinks control plane overview")

## Use cases

- **[Use-case guides](use-cases.md):** goal-oriented walkthroughs for encrypted
  chat, direct file transfer, decentralized web hosting and browsing, private
  and group VPNs, sandboxed services, voice/video, and constrained/DTN links.
- **[Mesh network setup with RNode and KISS modems](mesh-network-guide.md):**
  sign a spectrum policy, configure two or three nodes on a shared LoRa channel,
  verify discovery, and relay messages.

## Start here

- **[Quick start](quickstart.md):** install, run a local node from a source
  checkout, and verify setup on Linux, macOS, or Windows.
- **[Two-node walkthrough](two-node-tutorial.md):** run two local nodes and
  exchange a first message in a few commands.
- **[Using the app](app-guide.md):** step-by-step desktop and web workflows for
  connect presets, messages, delegations, workloads, network, diagnostics,
  telemetry consent, support sharing, and updates.
- **[Install and upgrade](install.md):** packages, platform integration, source
  builds, and reproducibility prerequisites.
- **[Troubleshooting](troubleshooting.md):** diagnostics, common startup and
  auth failures, and how to get help.

## Explore the stack

- **[Feature catalog](features.md):** every implemented feature area, where it
  is exposed, and its restrictions.
- **[Programs and tooling](programs.md):** `netd`, `netctl`, role binaries,
  release/verification tools, and development scripts.
- **[User guide](user-guide.md):** start a node, use the shared UI and CLI, and
  review capabilities and plan/apply safety.
- **[Operator guide](operator-guide.md):** roles, services, state layout,
  updates, telemetry, recovery, and emergency stop.
- **[Settings reference](settings-reference.md):** every configuration field
  with defaults, allowed values, validation, and UI behavior.
- **[Networking, routing, and VPNs](networking-guide.md):** envelopes,
  transport, overlay profiles, resolver, VPN, and leak protection.
- **[Content, sync, and media](content-guide.md):** verified blobs, `p2p://`
  sites, CRDT rooms, and voice/video media.
- **[Plugins](plugins-guide.md):** signed manifests, tokens, sandboxing,
  resource limits, and IPC.
- **[LoRa radio hardware](radio-hardware.md):** flash RNode or compatible KISS
  firmware on Heltec/RAK boards and connect them over USB serial.
- **[Mesh network setup](mesh-network-guide.md):** build a multi-node RNode/KISS
  mesh, sign a spectrum policy, and verify paths and relaying.
- **[Constrained operation](constrained-guide.md):** E0 radio drivers, airtime,
  custody, DTN contact plans, and resilience.
- **[Identity and capabilities](identity-guide.md):** keys, custody, recovery,
  pq-UCAN delegation, and admin sessions.
- **[Observability and diagnostics](observability-guide.md):** qlog, metrics,
  OTLP telemetry, support bundles, doctor, and emergency stop.
- **[Limits and restrictions](limits.md):** hard limits, cutoffs, and explicit
  non-goals in one place.

## Quick paths

- [Quick start](quickstart.md) — install, run a local node, and verify setup.
- [Two-node walkthrough](two-node-tutorial.md) — start two local nodes and deliver a message.
- [Using the app](app-guide.md) — step-by-step walkthrough of every control-plane workflow and control label.
- [Install and upgrade](install.md) — packages, platform integration, source
  builds, and reproducibility prerequisites.
- [User guide](user-guide.md) — UI summary, CLI workflows, and privacy defaults.
- [CLI reference](cli-reference.md) — commands, flags, defaults, and exit codes.
- [Configuration guide](configuration-guide.md) — layered TOML, policy, and
  plan/apply semantics.
- [Policy and envelopes](policy.md) — cutoffs, wire budgets, presets, and
  `PolicyBundle` schema.
- [In-app control-plane guide](../crates/net-ui/web/docs/ui-guide.md) — every UI surface and control.
- [Troubleshooting](troubleshooting.md) — diagnostics and common failures.

## Security and limitations

- **[Security policy](../SECURITY.md)** — private vulnerability reporting,
  disclosure timelines, and scope boundaries.
- **[Threat model](threat-model.md)** — residual risks, non-claims, Profile C
  privacy caveats, operational hardening, and retention coverage.
- **[Limits and restrictions](limits.md)** — numeric caps and fail-closed
  restrictions.
- **[Verification](verification.md)** — continuous verification gates,
  conformance vectors, and hardware measurement caveats.

> **Prototype notice:** quantlinks is early-alpha software. It has not
> undergone an independent external security review and must not be treated as
> production-hardened or security-audited.
