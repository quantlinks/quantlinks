# quantlinks-net-mesh

Identity-addressed mesh packets, bounded path tables, and sans-io forwarding decisions.

## Responsibilities and boundaries

The mesh layer is independent of the radio or IP interface carrying it. Interface policy, airtime enforcement, retransmission, and payload encryption remain in surrounding crates.

Key modules and entrypoints: `address`, `error`, `link`, `packet`, `path`, `router`.

## Testing

```sh
cargo test -p quantlinks-net-mesh --all-targets --all-features
```

## Related documentation

- [networking-guide.md](../../docs/networking-guide.md)
- [mesh-links-design.md](../../docs/mesh-links-design.md)
