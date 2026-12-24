# quantlinks-net-media

Sans-io media policy and framing for push-to-talk, one-way live video, asynchronous media notes, and quality hooks.

## Responsibilities and boundaries

Media is gated by operating envelope: live media is rejected on E0 while parcel-budgeted asynchronous media notes are accepted. Codec and capture implementations stay outside this crate.

Key modules and entrypoints: `bundle`, `capture`, `codec`, `engine`, `envelope`, `error`, `frame`, `playout`, `ptt`, `quality`, `video`.

## Testing

```sh
cargo test -p quantlinks-net-media --all-targets --all-features
```

## Related documentation

- [content-guide.md](../../docs/content-guide.md)
- [limits.md](../../docs/limits.md)
