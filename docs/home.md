# quantlinks documentation

quantlinks is a cross-platform, post-quantum peer-to-peer network and service
stack in Rust. You use one identity to chat, share files, host sites, run a
private VPN, offer sandboxed services, and make voice or video calls over
whatever links are available — from fiber and Wi-Fi down to slow radio and
store-and-forward links.

![quantlinks desktop and web control plane overview](assets/screenshots/overview.png "quantlinks control plane overview")

## Start here

| I want to… | Go to |
| --- | --- |
| Install the app and get online | [Quick start](quickstart.md) → [Using the app](app-guide.md#your-first-10-minutes) |
| Add a peer and send a message | [Encrypted chat](use-cases/encrypted-chat.md) |
| Share a file | [Direct file transfer](use-cases/file-transfer.md) |
| Turn on the VPN and DNS protection | [Private and group VPNs](use-cases/private-group-vpn.md) |
| Host a site or browse `p2p://` content | [Decentralized web](use-cases/decentralized-web.md) |
| Run a headless relay or radio node | [Quick start](quickstart.md#4-try-a-headless-or-constrained-node) → [Operator guide](operator-guide.md) |
| Connect LoRa radios into a mesh | [Mesh network with RNodes and KISS modems](mesh-network-guide.md) |
| Fix a problem or read diagnostics | [Troubleshooting](troubleshooting.md) → [Diagnostics guide](observability-guide.md) |

## Explore the stack

- **Everyday use:** [Using the app](app-guide.md) walks through guided setup,
  the dashboard, messages and file sharing, pairing, VPN controls, workloads,
  settings, and diagnostics. [User guide](user-guide.md) covers roles, CLI
  workflows, and privacy defaults.
- **What it can do:** [Capabilities](features.md) lists features, where to
  find them in the app, requirements, and limits.
- **Use cases:** [Use cases](use-cases.md) has step-by-step guides for chat,
  file transfer, sites, VPNs, sandboxed services, and voice/video.
- **Network and security:** [Networking, routing, and VPNs](networking-guide.md),
  [Identity and capabilities](identity-guide.md), [Policy and envelopes](policy.md),
  and [Limits and restrictions](limits.md).
- **Configuration:** [Settings reference](settings-reference.md),
  [Configuration guide](configuration-guide.md), and
  [CLI reference](cli-reference.md).
- **Operations:** [Node roles](roles.md), [Operator guide](operator-guide.md),
  [Observability and diagnostics](observability-guide.md), and
  [Troubleshooting](troubleshooting.md).
- **Radio and constrained links:** [LoRa radio hardware](radio-hardware.md),
  [Constrained and delay-tolerant operation](constrained-guide.md), and
  [Mesh network setup](mesh-network-guide.md).

## For maintainers

- [Programs and tooling](programs.md), [API reference](api-reference.md),
  [Verification](verification.md), [Release engineering](release-engineering.md),
  [Release process](release-process.md), [Update signing](update-signing.md),
  and [Design notes](mesh-links-design.md).
- [Security policy](../SECURITY.md) and [threat model](threat-model.md).

> **Prototype notice:** quantlinks is early-alpha software. It has not
> undergone an independent external security review and must not be treated as
> production-hardened or security-audited.
