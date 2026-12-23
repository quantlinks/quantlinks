# Decentralized web hosting and browsing

Sites are signed manifests plus SHA-384 Merkle-verified assets. They are
resolved locally from a `did:key` or content site identifier without DNS and
served through a local HTTP/3 gateway at `/p2p/<site>/...`.

![Sites workload surface with alias provenance](../assets/screenshots/sites.png "Sites workload surface")

## Host and open a site

1. Use a role with the site backend (`desktop` or the `quantlinks-gateway`
   role); headless/field relays do not serve sites.
2. Publish the signed site manifest and assets through the site backend / site
   workload. Manifests are version 1 and bind owner/author, asset list, codec
   metadata, and dynamic table specs.
3. Map friendly names in `sites.aliases` (for example
   `notes -> p2p://notes.local`) through the Network/Settings plan-apply flow.
4. Open **Sites** to see the site workload and alias provenance.
5. Browse through the gateway:

```text
http://127.0.0.1:9443/p2p/<site>/index.html
```

The gateway also accepts the `x-quantlinks-p2p-url` header and supports `GET`,
`HEAD`, and byte-range requests for full or partial verified assets.

CLI checks:

```sh
netctl --state-dir "$STATE" --role desktop sites --json
netctl --state-dir "$STATE" --role desktop workloads --json
```

## Limits and boundaries

- Limits: 1 MiB manifest, 4,096 assets, 256 codecs, 256 dynamic tables, and
  16 MiB site bundles (also 16 MiB compressed).
- Dynamic tables are CRDT tables gated by pq-UCAN write policies; owner write
  delegations are issued explicitly.
- E0 plans enforce parcel budgets before bulk fetch begins; sites are not served
  on E0/field-relay roles.
- The control plane does not include a built-in browser tab. Use a normal
  browser against the local HTTP/3 gateway, `netctl sites`, or the `p2p://`
  scheme handler on the desktop shell. See
  [content-guide.md](../content-guide.md#decentralized-web-and-p2p-sites).
