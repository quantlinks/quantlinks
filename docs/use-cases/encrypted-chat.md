# Encrypted chat

quantlinks carries one cross-envelope message model: a message can travel as
E0 store-and-forward parcels over constrained links or as direct E1–E3 stream
frames, with relays converting at envelope boundaries. Messages are encrypted
and authenticated by the identity and transport substrate, not by a separate
chat account service.

![Messages composer and inbox](../assets/screenshots/messages.png "Messages composer and inbox")

## Send and read messages

1. Start a node and open the control plane (desktop shell or loopback web
   admin) as described in [app-guide.md](../app-guide.md).
2. Open **Messages**. Conversations list contacts and unknown peers. The status
   strip shows the local endpoint identifier, store-and-forward location, quota
   use, and message expiry.
3. Select a conversation, or keep **All conversations** and enter a destination
   (the peer's local identity or display name learned from an inbound frame)
   and a message body. Optionally open **Advanced** and set an expiry override
   in seconds.
4. Select **Send message** or press Enter. The notice reports the queued
   message id and the chosen envelope, for example `Message msg-002 queued over e0.`
5. The thread shows direction, sender, envelope, delivery status, and body once
   a message is delivered or relayed. Opening the conversation marks inbound
   messages read.

The daemon selects E0 parcels automatically for constrained/5 kbps links or
Field/Deep-space presets, and E1–E3 direct streams for broadband links. It
learns E0 peer envelopes from inbound frames and queues unreachable messages in
durable custody.

## CLI equivalents

```sh
netctl --state-dir "$STATE" --role desktop send-message \
  --to <destination> --body "hello" --expires-in 3600
netctl --state-dir "$STATE" --role desktop messages --json
netctl --state-dir "$STATE" --role desktop mark-messages-read --id <message-id>
netctl --state-dir "$STATE" --role desktop transmit-messages --max-frames 64
netctl --state-dir "$STATE" --role desktop ingest-message-frames \
  --frames-json '[{"message_id":"msg-1","source":"alpha","destination":"beta","envelope":"e3","bytes":[]}]'
```

`transmit-messages` and `ingest-message-frames` are the explicit frame-handoff
path used by tests and transport bridges. In normal operation the daemon's
background worker exchanges frames automatically when transport is configured.

## Automatic exchange

Configure `[messaging]` on both nodes and restart `netd`:

```toml
[messaging]
udp_bind = "0.0.0.0:9443"
udp_peers = ["192.0.2.20:9443"]
udp_peer_ids = ["0123456789abcdef0123456789abcdef"]
bridge_radio = true
poll_interval_ms = 20
max_frames_per_poll = 256
```

`udp_peer_ids` must contain one 32-hex mesh endpoint id per peer; inbound
datagrams are authenticated through mesh link sessions before they reach the
inbox, relay, or peer-envelope learning. For radio links, `bridge_radio = true`
with an enabled RNode/KISS `[radio]` modem writes queued E0 frames to the modem
and ingests received frames automatically.

## CRDT rooms and chat primitives

`net-sync` provides the room/log/projection, signed event chains, delivery
receipts, snapshots/checkpoints, and attachment offload handles behind the
`sync-room` workload. The shared control plane reports workload status and
event counters; it does not yet include a dedicated room browser or chat-log
composer. See [content-guide.md](../content-guide.md#crdt-sync-rooms-and-chat-primitives).

## Limits and verification

- Message bodies are bounded to 64 KiB; retention is bounded to 1,024 records.
- E0 messages fragment to the 255-byte frame budget and reassemble within
  bounded partial-message and byte quotas.
- Live exchange requires a configured transport; until then use the explicit
  frame commands shown above.
- Current boundary: use the People card on Contacts (or `netctl workspace`) to add a trusted contact with a `p2p://contact` link or peer identifier. Contacts keep local friendly names, show your own safety number and a per-contact safety number for out-of-band comparison, and let you verify or block a peer locally. Local hints and verification are reminders only: they do not grant capabilities, and a local block is not a network-level block.
