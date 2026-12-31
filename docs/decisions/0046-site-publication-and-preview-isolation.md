# 0046 — Site publication and preview isolation

- **Status:** accepted
- **Date:** 2026-12-30
- **Deciders:** maintainers / owner

## Context

The [incoming workflows plan](../plans/incoming-workflows.md) requires sites
with stable signed addresses, publisher-controlled visibility, and a preview
that renders untrusted content away from application APIs.

Before this decision, "publishing" a site created a local share record with a
sequential `share-N` id. The renderer kept the audience in an opaque document,
while the daemon advertised every share to all peers in the shared service
catalog. The preview showed a single document, and a share link opened on
another node failed or resolved to that node's unrelated record.

`net-web` already had signed manifests, but a manifest is addressed either by
its signing key, which allows one site per key, or by its content hash, which
changes with every edit. The HTTP/3 gateway runs only in the gateway role and
serves all sites from one origin.

## Decision

The daemon owns site publication. It copies a chosen directory into its own
blob storage under fixed limits, rejects symlinks and daemon state, and signs
a `SignedSiteManifest` with the node identity. A separate signed publication
record (`crates/net-web/src/publication.rs`) binds that manifest to a stable
id and a sequence number. The id is the publisher's 128-bit endpoint followed
by 128 bits of a SHA-384 over the publisher key and a random nonce, so a bare
`p2p://site/<id>/` link names the node to ask. Viewers persist the newest
sequence they accepted and reject older or conflicting revisions. Unpublishing
signs a withdrawal record.

The publisher enforces `public`, `contacts`, or `selected` on every listing,
manifest, and asset request, using the authenticated endpoint of the workflow
channel. Visibility is kept out of the signed record. A hidden site and an
absent one get the same answer. The service directory admits only the public
sites the sites feature hands it. Viewers fetch on demand, verify the record,
manifest, and each asset, and ask the publisher again on every open.

Each preview gets its own loopback listener on a random port under an
unguessable `<random>.preview.localhost` host. The listener checks the `Host`
header, expires after ten minutes, and sends a `sandbox` content security
policy that allows only its own origin and no scripts. The application policy
allows frames only from `http://*.preview.localhost:*`.

Share links are `p2p://share/<endpoint>/<token>` with a 256-bit token. The
publisher serves a stored copy and enforces expiry, revocation, and optional
recipients. Legacy `share-N` links resolve only on the local node. One
`links.open` operation resolves every link kind and returns content or a
stable error code. The desktop shell queues deep links until the renderer can
take them. The API is described in [docs/workflows/sites.md](../workflows/sites.md).

## Amendment: interactive viewer sessions (2026-12-31)

The viewer was extended from static previews to an addressable browser for
`p2p://site` links and local `file://` pages. Preview and local-file sessions
now use an ephemeral `http://127.0.0.1:<port>/<token>/` origin rather than a
`*.localhost` hostname, and allow the page's own scripts inside the sandbox so
ordinary sites and local files render. Scripts still run in an opaque origin
with no app APIs: connections, forms, popups, downloads, top-level navigation,
workers, and objects remain blocked by the sandbox and content security policy.
Local file sessions are read-only and are never advertised to peers. The
application policy allows frames only from the loopback preview source.

## Consequences

### Positive

- A site keeps its address across edits, and one node can host many sites.
- Restricted sites reach only the people the publisher chose.
- Relative and root-relative assets load in an origin separate from the app.
- Share links work across nodes and fail with a specific reason.

### Negative / costs

- Sites and shares are reachable only while the publisher has a direct link
  to the viewer. There is no offline copy.
- Viewer pages may execute their own scripts, so a hostile page can consume
  CPU until the user closes the viewer. Scripts cannot reach the app, its APIs,
  or the network.
- Rollback protection starts with the first revision a viewer sees.
- Revoking access cannot recall content a viewer already saved.
- A site id reveals its publisher's endpoint.
- Previews depend on the web engine resolving `*.localhost` and on the client
  running on the same host as the daemon.

### Follow-ups

- Build the renderer on the `sites`, `shares`, and `links` operations and
  update the mock server policy in `crates/net-ui/web/tests`.
- Retire the legacy share descriptors still carried in the service catalog.
- Consider replication of public sites.

## Alternatives considered

- **One signing key per site:** keeps the existing `did:key` addressing but
  adds key custody for every site and gives no rollback counter.
- **A fully opaque id:** hides the publisher but forces viewers to ask every
  connected peer, which discloses the id to all of them.
- **Filtering the shared catalog per viewer:** the catalog is one signed
  record meant for distribution, so per-viewer copies would conflict.
- **A `srcdoc` frame:** cannot resolve root-relative assets without rewriting
  content.
- **A custom Tauri URI scheme:** does not cover the browser-served interface.
