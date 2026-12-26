# quantlinks documentation

quantlinks is a cross-platform, post-quantum peer-to-peer network and service
stack in Rust. You use one identity to chat, share files, host sites, run a
private VPN, offer sandboxed services, and make voice or video calls over
whatever links are available — from fiber and Wi-Fi down to slow radio and
store-and-forward links.

> [!TIP]
> See [How quantlinks compares](comparison.md) for a competitor chart and
> features matrix against mesh VPNs, privacy overlays, P2P app stacks, and
> post-quantum tunnels.

![quantlinks desktop and web control plane overview](assets/screenshots/overview.png "quantlinks control plane overview")

## Get running in four steps

1. **Install and open Quantlinks.** Download the package for your platform from
   the [releases page](https://github.com/quantlinks/quantlinks/releases) and
   install it like any other app. See [Install](install.md) for details.
2. **Finish guided setup.** On first launch the app starts its personal node
   and opens the Setup wizard. Pick a display name, review the plan, and select
   **Apply configuration**.
3. **Add a peer.** Open **Peers & Requests** and share your pairing link or QR
   code; add the link you receive as a contact.
4. **Send a message or file.** Open **Connect**, write a message, and drop a
   file onto the drop zone.

Continue with the [Quick start](quickstart.md) or
[Using the app](app-guide.md#your-first-10-minutes).

## Start here

| I want to… | Go to |
| --- | --- |
| See how quantlinks compares | [How quantlinks compares](comparison.md) |
| Install the app and get online | [Quick start](quickstart.md) → [Using the app](app-guide.md#your-first-10-minutes) |
| Add a peer and send a message | [Encrypted chat](use-cases/encrypted-chat.md) |
| Share a file | [Direct file transfer](use-cases/file-transfer.md) |
| Turn on the VPN and DNS protection | [Private and group VPNs](use-cases/private-group-vpn.md) |
| Host a site or browse `p2p://` content | [Decentralized web](use-cases/decentralized-web.md) |
| Run a headless relay or radio node | [Operator guide](operator-guide.md) → [Node roles](roles.md) |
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
