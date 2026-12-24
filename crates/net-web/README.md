# quantlinks-net-web

Sans-io local p2p web gateway: p2p:// identifiers, signed CBOR site manifests, verified asset ranges, signed bundles, E0 site plans, and UCAN-gated CRDT tables.

## Responsibilities and boundaries

The gateway resolves did:key and SHA-384 content-hash site identifiers without DNS and verifies signed manifests and Merkle assets before serving them. Authorization for dynamic tables uses pq-UCAN write policies.

Key modules and entrypoints: `alias`, `bundle`, `error`, `gateway`, `http3`, `manifest`, `resolver`, `store`, `table`, `url`.

## Testing

```sh
cargo test -p quantlinks-net-web --all-targets --all-features
```

## Related documentation

- [content-guide.md](../../docs/content-guide.md)
- [networking-guide.md](../../docs/networking-guide.md)
