# Media sessions (`media.*`)

The daemon negotiates media sessions and drives the per-user
`quantlinks-media` process over an authenticated local socket. Capture stays
behind the media platform gate and the `media.ptt_enabled` /
`media.video_enabled` settings, which default off.

- `media.request {peer, modes, direction?, codec?, bitrate_bps?, fps?,
  expires_ms?}` offers a session; the recipient accepts or declines through
  `requests.accept` / `requests.decline`.
- `media.accept`, `media.decline`, `media.stop`, `media.list`, `media.get`,
  `media.status`, `media.limits`, and `media.start` manage sessions and the
  native process.
- `media.ptt_press` / `media.ptt_release` enforce half-duplex floor control
  with a short lease that expires if the client disappears.
- `media.note.upload`, `media.note.record.start`, and
  `media.note.record.stop` create voice/video notes as accepted file
  transfers.
- Frames are fragmented into `net-media` encrypted frames with per-session,
  per-direction keys, replay protection, and playout buffering. Sessions end
  on heartbeat timeout, link loss, block, pause, or loss of the media process.
  The renderer renders low-rate preview frames supplied by the daemon.
