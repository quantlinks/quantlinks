# quantlinks-net-resource

Sans-io constrained resource offers, chunk framing, retransmission tracking, and resumable reassembly.

## Responsibilities and boundaries

Resources are split into small content-addressed chunks sized for mesh link payloads. The receiver retains chunks across interruptions and verifies the full SHA-384 digest before releasing data.

Key modules and entrypoints: crate-root offer, chunk, retransmission, and reassembly types.

## Testing

```sh
cargo test -p quantlinks-net-resource --all-targets --all-features
```

## Related documentation

- [content-guide.md](../../docs/content-guide.md)
- [constrained-guide.md](../../docs/constrained-guide.md)
