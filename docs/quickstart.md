# Quick start

This guide gets you from a clean machine to a working quantlinks app and a
first message. Once the app is installed you do not need a terminal.

## 1. Install the app

Download the release for your platform from the
[releases page](https://github.com/quantlinks/quantlinks/releases), then install
it like any other application:

- **Linux x86_64:** install the `.deb` (`sudo dpkg -i quantlinks_*.deb`) or
  `.rpm`, or unpack the tarball into `/opt/quantlinks`.
- **macOS 13+:** open the `.dmg`, copy `Quantlinks.app` to `/Applications`, and
  launch it from Applications.
- **Windows x86_64/arm64:** run the NSIS installer
  (`quantlinks-*-installer.exe`) and follow the prompts.

Detailed package contents, service integration, and source builds are in the
[install guide](install.md).

> [!NOTE]
> On first launch the app starts its own personal desktop node under your user
> account and opens the guided setup wizard. No manual daemon start or config
> file editing is required.

## 2. Finish guided setup

The Setup wizard appears automatically on a fresh state directory.

1. Enter a display name.
2. Keep the fast-transfer defaults or adjust them for your network.
3. Choose whether to enable the VPN.
4. Review the configuration plan and select **Apply configuration**.

![Guided setup wizard](assets/screenshots/setup.png "Guided setup")

## 3. Add a peer

Open **Peers & Requests** and share your pairing link or QR code with the person
you want to connect to. When you receive their link, paste it into
**Add a contact** and select **Add contact**. Opening a `p2p://contact` link
fills in the form for you.

## 4. Send a message and share a file

Open **Connect**, enter your contact and a message, then select **Send message**.
Drop a file onto the drop zone, or use **Attach files**, to share it. The file
is sent to the contact's mesh endpoint and appears as a download link in the
message.

## If something does not connect

- Confirm the app window is open and wait a few seconds for the personal node
  to finish starting.
- Select **Check connection** on **Overview** or open **Diagnostics** to run the
  read-only connection check.
- If you launched the app with custom `--state-dir`, `--role`, or
  `--session-file` flags, start the matching `netd` node first. See
  [Start a node the app can reach](app-guide.md#start-a-node-the-app-can-reach).
- For deeper checks see [Troubleshooting](troubleshooting.md).

## Try the two-node walkthrough

To watch two local nodes exchange a message with release binaries:

```sh
./scripts/demo/two-node-message.sh
```

Read the [two-node walkthrough](two-node-tutorial.md) for what happened.

## Next steps

- [Using the app](app-guide.md) — every control-plane workflow with screenshots
- [Features](features.md) — what quantlinks can do and where to find it
- [Settings reference](settings-reference.md) — every setting and restriction
- [CLI reference](cli-reference.md) — `netctl`, `netd`, and role binaries
- [Operator guide](operator-guide.md) — services, updates, and recovery
- [Headless and constrained nodes](operator-guide.md#services-and-roles) — relays,
  radio hardware, and field deployments
- [Configuration guide](configuration-guide.md) — plan, review, and apply config
- [Verification](verification.md) — conformance vectors and source builds
- [Limits and restrictions](limits.md), [threat model](threat-model.md), and the
  [security policy](../SECURITY.md) — boundaries and reporting
