# Voice and video

quantlinks media separates real-time push-to-talk and one-way live video from
asynchronous voice/video notes that can cross constrained links. Media frames
carry a 9-byte header plus 16-byte AES-256-GCM tag, use per-session ratchet-
derived keys, payloads up to 1,200 bytes, and an adaptive playout buffer.

![Media surface with workloads and session events](../assets/screenshots/media.png "Media surface")

## Configure and inspect media

1. Media runs on the `media-engine` workload on desktop roles only; field-relay
   and E0 roles reject live media.
2. Enable features in configuration through the plan/apply flow:

```toml
[media]
ptt_enabled = true          # push-to-talk half-duplex voice
video_enabled = true        # one-way live video
max_video_fps = 2           # 1–5
max_video_bitrate_bps = 500000 # 100 kbps–2 Mbps
```

3. Open **Media** to see media workloads plus observed session rows (session
   id, kind, state, bitrate) from push events.
4. Use `netctl media --json` for the same workload view.

Voice/Video configurations are also visible in Settings with provenance and
validation. See [settings-reference.md](../settings-reference.md).

## Envelopes and asynchronous notes

- **Push-to-talk (PTT):** half-duplex audio with channel-busy and
  explicit-over signalling; Opus descriptor/provider available.
- **One-way live video:** AV1 and VP9 codec descriptors, frame metadata, and
  scheduler/policy hooks with configured FPS/bitrate bounds.
- **Async voice/video notes:** media bundles carry codec id (≤32 bytes),
  language (≤32), transcript text (≤4,096), thumbnail (≤16 KiB), up to 256
  symbols, and ≤256 KiB serialized bundle. E0 parcel plans budget symbols per
  parcel and enforce parcel count/byte limits.
- **Envelope guards:** PTT and one-way live video are rejected at E0; E0
  accepts parcel-budgeted asynchronous media notes. Deep-space mode selects
  async media rather than live sessions. At lunar RTT (~2.56 s), half-duplex
  PTT is usable while full-duplex conversation is not offered.

## Limits

- No full-duplex conversation at deep-space RTT; mobile UI and capture screens
  are not included in the current shared control plane.
- The Media surface reports sessions/bitrates and workload state; it is not a
  call/capture console. See [content-guide.md](../content-guide.md#voice-and-video-media)
  and [threat-model.md](../threat-model.md) for expectation caveats.
