# quantlinks-net-fastpath

Authenticated QUIC fast paths, relay rendezvous, and direct/relay path selection.

## Responsibilities and boundaries

Mutual ML-DSA-87 authentication runs over a QUIC bidirection stream before a fast path is exposed to applications. Direct candidates are preferred when available, with an encrypted relay fallback.

Key modules and entrypoints: `auth`, `live`, `rendezvous`, `tun`.

## Testing

```sh
cargo test -p quantlinks-net-fastpath --all-targets --all-features
```

## Related documentation

- [networking-guide.md](../../docs/networking-guide.md)
- [mesh-links-design.md](../../docs/mesh-links-design.md)
