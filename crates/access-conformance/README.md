# quantlinks-access-conformance

An independent client for the quantlinks access protocol. It is written from
`docs/access-protocol.md`, `docs/access-schema.json`, and
`docs/vectors/access-v2.json`, and shares only the `net-crypto` primitives
with `net-access`.

```sh
cargo run -p quantlinks-access-conformance -- vectors docs/vectors/access-v2.json
cargo run -p quantlinks-access-conformance -- scenario path/to/netd
```

`scenario` starts the given `netd` in a private temporary directory and walks
through pairing, negotiation, object transfer, streams, attenuation, restart,
and revocation. It needs Unix sockets. This crate is not published.
