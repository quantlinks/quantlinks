# Access protocol reference

Generated from the message types in `crates/net-access`. The machine-readable form is `docs/access-schema.json`. Behavior is specified in the [access protocol](access-protocol.md). Fields appear in canonical order, and `?` marks a field that may be absent.

Protocol version: `2`.

## Capabilities

| Capability | Methods it enables |
| --- | --- |
| `session-attenuation` | `attenuate` |
| `approvals` | `cancel-operation`, `get-operation`, `list-operations`, `propose-operation` |
| `delivery` | `delivery-status` |
| `revocation-epoch` | `watch-epoch` |
| `identities` | `resolve-identity` |
| `application-relay` | `relay` |
| `streaming-upload` | `request-write` |

## Messages

| Group | Types |
| --- | --- |
| admin | `AdminRequest`, `AdminResponse`, `SignedCommand`, `CommandBody`, `AdminExport`, `AdminBundle` |
| authority | `Grant`, `RevocationEpoch`, `EpochNotice`, `EpochBody` |
| content | `ObjectBody`, `ObjectMetadata`, `DeliveryBody` |
| control | `ClientHello`, `ServerChallenge`, `ClientProof`, `Welcome`, `Request`, `Response`, `ErrorCode` |
| data | `StreamChallenge`, `DataProof`, `DataReply` |
| identities | `DeviceDirectory`, `DeviceRequest`, `DirectoryMark` |
| mesh | `LinkCall`, `ExchangeMessage` |
| pairing | `PairingClientRequest`, `PairingClientResponse`, `RemotePairingHello`, `PairingApproval` |
| presence | `PendingOperation`, `OperationDecision`, `Review`, `DirectoryConsent` |
| resources | `ResourceSnapshot`, `ResourceSchema`, `ChangeRequest`, `ChangeOutcome`, `ResourceEvent`, `WatchResult` |
| streams | `StreamFrame`, `ServiceStreamMode`, `RelayRequest`, `RelayReply`, `Established`, `ApplicationEndpoint`, `IncomingCall`, `PathReport`, `EndReason`, `RelayHello`, `RelayAnswer` |

## Transport

| Name | Value |
| --- | --- |
| `alpn_control` | `quantlinks/access-control/2` |
| `alpn_data` | `quantlinks/access-data/2` |
| `alpn_pairing` | `quantlinks/access-pairing/2` |
| `exporter_context` | `quantlinks.integration.v1` |
| `exporter_label` | `EXPORTER-quantlinks-access-v1` |
| `tls_name` | `quantlinks-access` |

## Limits

| Name | Value |
| --- | --- |
| `chunk` | `262144` |
| `container` | `69206016` |
| `content` | `67108864` |
| `control_frame` | `1048576` |
| `grant_seconds` | `31622400` |
| `handshake_frame` | `131072` |
| `header` | `524288` |
| `narrowed_rules` | `64` |
| `poll_frame` | `1024` |
| `selectors_per_rule` | `64` |
| `session_seconds` | `300` |
| `stream_frame` | `65536` |
| `transfer_segment` | `262144` |

## Domain separators

Each is followed by one zero byte.

- `quantlinks.access.command.v1`
- `quantlinks.access.directory-consent.v1`
- `quantlinks.access.operation-decision.v2`
- `quantlinks.access.operation.v2`
- `quantlinks.access.pairing-proof.v2`
- `quantlinks.access.relay-hello.v1`
- `quantlinks.access.relay-record.v1`
- `quantlinks.access.relay-reply.v1`
- `quantlinks.integration.binding.v1`
- `quantlinks.integration.challenge.v1`
- `quantlinks.integration.data-proof.v2`
- `quantlinks.integration.device-request.v2`
- `quantlinks.integration.directory-binding.v1`
- `quantlinks.integration.directory.v2`
- `quantlinks.integration.epoch-notice.v2`
- `quantlinks.integration.grant.v1`
- `quantlinks.integration.invitation.v1`
- `quantlinks.integration.object.v2`
- `quantlinks.integration.pairing.v1`
- `quantlinks.integration.proof.v1`
- `quantlinks.integration.record.v2`
- `quantlinks.integration.revocation.v1`
- `quantlinks.integration.sas.v1`
- `quantlinks.integration.service-delivery.v2`
- `quantlinks.integration.service-enrollment.v1`
- `quantlinks.integration.stream-ticket.v1`
- `quantlinks.integration.ticket.v1`
- `quantlinks.integration.wrap.v2`

## Types

### `AccessSnapshot`

Complete public durable access state. It contains no private keys, client sessions, or transfer tickets.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` | Snapshot format version. |
| `owner` | `PublicKey` | Pinned owner access public key. |
| `grants` | list of `Grant` | Owner-signed durable grants. |
| `revoked` | list of `GrantId` | Revoked grant identifiers. |
| `revocation_epoch` | `uint64` | Highest owner-signed revocation epoch. |
| `resources` | list of `ResourceRecordState` | Public resource state and schemas. |
| `objects` | list of `ObjectDocument` | Immutable encrypted objects. |
| `outbox` | list of `OutboundObject` | Objects awaiting durable mesh delivery. |
| `services` | list of `RegisteredService` | Registered interactive service endpoints. |
| `device_directories` | list of `PublishedDirectory` | Published personal device directories keyed by mailbox. |
| `revocation_record` | `RevocationEpoch` or `null` | Latest owner-signed revocation epoch record. |
| `operations` | list of `OperationRecord` | Committed outcomes of idempotent operations, oldest first. |

### `AdminBundle`

Signed administration requests for one node.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` |  |
| `service` | `string` |  |
| `requests` | list of `AdminRequest` |  |

### `AdminExport`

Public node state for signing on another device. It is not trusted: the signer's commands are bound to fixed rules and checked by the node.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` |  |
| `answers` | list of (`AdminRequest`, `AdminResponse`) |  |

### `AdminRequest`

Requests accepted by the daemon's user-scoped owner administration endpoint.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `method=info` |  | Return pinned keys, epoch, and local endpoint information. |
| `method=list-pending` |  | Return pending pairing requests for owner display. |
| `method=snapshot` |  | Return public grants, revocations, and resource state. |
| `method=submit-approval` | id: [`uint8`; 24], approval: `PairingApproval` | Submit an owner-signed pairing approval. |
| `method=deny-pairing` | id: [`uint8`; 24] | Deny a pending request. |
| `method=submit-revocation` | record: `RevocationEpoch` | Register an owner-signed revocation epoch. |
| `method=register-grant` | grant: `Grant` | Register an owner-signed grant outside pairing. |
| `method=register-invitation` | invitation: `PairingInvitation` | Register an expiring single-use remote pairing invitation. |
| `method=list-invitations` |  | List active registered invitations without secrets. |
| `method=remote-status` |  | Return current listener state. |
| `method=enroll-service` | enrollment: `ServiceEnrollment`, private_key: list of `uint8` | Enroll a node-held service encryption key using an owner-signed record. |
| `method=list-services` |  | List enrolled service mailboxes and public encryption keys. |
| `method=list-pending-operations` |  | List pending owner-presence operations. |
| `method=submit-decision` | decision: `OperationDecision` | Deliver an owner-signed decision on a pending operation. |
| `method=publish-device-directory` | mailbox: `string`, directory: `DeviceDirectory`, binding: `DirectoryBinding` or `null`, consent?: `DirectoryConsent` or `null` | Publish a signed personal device directory. |
| `method=submit-command` | command: `SignedCommand` | Applies an owner-signed command. |
| `method=settings` |  | Reads owner-controlled settings. |
| `method=delivery-report` |  | Reads cross-node delivery state. |
| `method=list-directories` |  | Lists hosted and learned device directories. |

### `AdminResponse`

Responses from the owner administration endpoint.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=info` | owner: `PublicKey`, service: `PublicKey`, revocation_epoch: `uint64`, local_control: `string`, remote_certificate: list of `uint8`, remote_tls_fingerprint: [`uint8`; 32] | Runtime identity information. |
| `kind=pending` | pending: list of `PendingPairing` | Pending pairing requests. |
| `kind=snapshot` | snapshot: `AccessSnapshot` | Public durable snapshot. |
| `kind=accepted` | detail: `string` | Request accepted. |
| `kind=invitations` | invitations: list of `InvitationSummary` | Invitations without admission secrets. |
| `kind=remote-status` | enabled: `boolean`, listen: `string` or `null` | Remote listener state. |
| `kind=pending-operations` | pending: list of `PendingOperation` | Operations awaiting an owner decision. |
| `kind=decided` | operation: `OperationStatus` | Outcome of an accepted decision. |
| `kind=services` | services: list of `ServicePublic` | Enrolled node service mailboxes. |
| `kind=settings` | settings: `NodeSettings` | Owner-controlled settings. |
| `kind=delivery-report` | report: `DeliveryReport` | Cross-node delivery state. |
| `kind=directories` | directories: list of `DirectoryEntry` | Known device directories. |
| `kind=error` | code: `ErrorCode`, message: `string` | Request rejected with a stable public category. |

### `ApplicationEndpoint`

One owner-approved application endpoint.

| Field | Type | Meaning |
| --- | --- | --- |
| `service_id` | `string` | Endpoint name, unique on the node. |
| `host` | `string` | Identifier of the only application key that may host it. |
| `kind` | `ServiceType` | Declared traffic class. |
| `limits?` | `RelayLimits` or `null` | Bounds; the defaults of `kind` apply when absent. |
| `shared` | `boolean` | Whether approved mesh peers may call it. |

### `Artifact`

Owner-signed record produced alongside an approval.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `type=none` |  | The operation needs nothing more. |
| `type=grant` | grant: `Grant` | The issued grant. |
| `type=invitation` | invitation: `PairingInvitation` | The issued invitation. |

### `CapabilityRule`

One granted capability together with its resource selectors.

| Field | Type | Meaning |
| --- | --- | --- |
| `capability` | `IntegrationCapability` | Capability action. |
| `resources` | list of `ResourceSelector` | Non-empty set of resources it may act on. |

### `ChangeOutcome`

Committed result of a change request.

| Field | Type | Meaning |
| --- | --- | --- |
| `revision` | `ResourceRevision` | New committed revision. |
| `snapshot` | `ResourceSnapshot` | Resulting public snapshot. |
| `replayed` | `boolean` | Whether the request matched an already-committed idempotency key. |

### `ChangeRequest`

Request to change fields on exactly one resource.

| Field | Type | Meaning |
| --- | --- | --- |
| `resource` | `ResourceId` | Resource being changed. |
| `expected_revision` | `ResourceRevision` | Caller's last observed revision. |
| `set` | `object` | Managed fields to replace. |

### `ClientHello`

First message from an application on a new control connection.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` | Protocol major version. |
| `grant_id` | `GrantId` | Durable grant being presented. |
| `subject` | `PublicKey` | Application public key. It must match the grant subject. |
| `client_nonce` | [`uint8`; 24] | Fresh client nonce for this connection. |
| `capabilities` | list of `string` | Optional protocol capabilities the client offers. |

### `ClientProof`

Client proof of possession of the application key.

| Field | Type | Meaning |
| --- | --- | --- |
| `signature` | `SignatureBytes` | Signature over the complete handshake transcript. |

### `CommandBody`

Signed contents of an `SignedCommand`.

| Field | Type | Meaning |
| --- | --- | --- |
| `service` | `string` | Identifier of the service key of the only node that may apply it. |
| `sequence` | `uint64` | Must exceed the sequence of the last command the node applied. |
| `expires_at` | `uint64` | Expiry in Unix seconds. |
| `action` | `OwnerCommand` | Action. |

### `ContentEncoding`

Content encoding applied before sealing. Only `identity` exists; any compression scheme fails to decode.

| Value | Meaning |
| --- | --- |
| `identity` | Plaintext is stored unchanged. |

### `ContentMode`

Where content protection terminates.

| Value | Meaning |
| --- | --- |
| `service-terminated` | The service or node is the recipient and can decrypt the content. |
| `personal-endpoint` | Enrolled user devices are the recipients; a relay cannot decrypt. |

### `DataProof`

Proof that the holder of a data channel owns the ticket subject key.

| Field | Type | Meaning |
| --- | --- | --- |
| `ticket` | `DataTicket` | Presented ticket. |
| `epochs?` | `boolean` | Asks for signed epoch notices on this channel. |
| `signature` | `SignatureBytes` | Signature over the challenge, the ticket, and the carrier exporter. |

### `DataReply`

Server reply on a data channel.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=ready` | offset: `uint64`, length: `uint64` | The channel is open. `offset` is where bytes start and `length` is how many will move. |
| `kind=stored` | summary: `ObjectSummary` | An upload was verified and durably stored. |
| `kind=epoch` | notice: `EpochNotice` | Closes a guarded channel whose grant was revoked. |
| `kind=error` | code: `ErrorCode` | The channel was refused. |

### `DataTicket`

Ticket presented on a data channel.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=transfer` | ticket: `TransferTicket` | Object transfer. |
| `kind=stream` | ticket: `ServiceTicket` | Interactive service stream. |

### `DecisionBody`

Signed part of a decision.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `string` | Operation identifier. |
| `service` | `string` | Node identifier. |
| `grant_id` | `GrantId` | Requesting grant. |
| `resource` | `ResourceId` | Affected resource. |
| `revision` | `uint64` | Affected revision. |
| `digest` | `string` | Digest of the whole operation. |
| `approved` | `boolean` | Approve or deny. |
| `artifact` | `string` | Digest of the accompanying artifact. |
| `expires_at` | `uint64` | Last moment the node accepts this decision. |

### `DeliveryBody`

Signed header body of a service delivery.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` |  |
| `encoding` | `ContentEncoding` |  |
| `object_id` | `ObjectId` |  |
| `sender` | `base64url` | ML-DSA-87 public key. Unpadded base64url. |
| `recipient` | `Recipient` |  |
| `metadata` | `ObjectMetadata` |  |
| `chunk_digests` | `base64url` | Bytes. Unpadded base64url. |

### `DeliveryRecord`

A queued or completed delivery in an owner report.

| Field | Type | Meaning |
| --- | --- | --- |
| `destination` | `string` | Destination endpoint. |
| `object_id` | `ObjectId` | Object. |
| `expires_at` | `uint64` | Expiry of the object in Unix seconds. |
| `status` | `DeliveryStatus` | Progress. |

### `DeliveryReport`

Owner view of cross-node delivery.

| Field | Type | Meaning |
| --- | --- | --- |
| `endpoint` | `string` or `null` | This node's mesh endpoint. |
| `links` | list of `PeerLink` | Linked peers. |
| `queued` | list of `DeliveryRecord` | Queued deliveries. |
| `delivered` | list of `DeliveryRecord` | Recently completed deliveries. |
| `max_radio_object_bytes` | `uint64` | Largest encoded object accepted for a radio path. |

### `DeliveryState`

State of one queued object.

| Value | Meaning |
| --- | --- |
| `queued` | Waiting for a path or for the next retry. |
| `sending` | Segments are in flight. |
| `delivered` | The destination confirmed durable storage. |
| `unknown` | Neither state is known. |

### `DeliveryStatus`

Delivery progress reported to senders and owners.

| Field | Type | Meaning |
| --- | --- | --- |
| `state` | `DeliveryState` | Current state. |
| `sent` | `uint64` | Encoded bytes acknowledged by the destination. |
| `attempts` | `uint32` | Failed attempts since this process started. |
| `refusal` | `Refusal` or `null` | Most recent refusal. |

### `DeviceDirectory`

A personal identity's signed device directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `DeviceDirectoryBody` | Signed entries. |
| `signature` | `base64url` | Signature by the personal identity key. |

### `DeviceDirectoryBody`

Signed body of a device directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `identity` | `base64url` | Personal identity signing key. |
| `version` | `uint64` | Monotonic directory version. Senders must not use a lower version. |
| `expires_at` | `uint64` | Unix time after which senders must treat the directory as stale. |
| `host` | `DirectoryHost` or `null` | Where content is delivered. Without it the directory stays local. |
| `devices` | list of `DeviceEntry` | Devices eligible for newly wrapped content. |
| `node_devices` | list of `string` | Enrolled devices that the owner explicitly marked as nodes. |

### `DeviceEntry`

One enrolled device in a personal identity's directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `device_id` | `string` | Device identifier chosen by the identity owner. |
| `encryption_key` | `base64url` | Encryption public key used to wrap content keys. |

### `DeviceRequest`

Public request from a device that wants to join an identity. Its encryption key cannot sign, so the owner authenticates the request by comparing fingerprints out of band.

| Field | Type | Meaning |
| --- | --- | --- |
| `device` | `DeviceEntry` | The device. |
| `node` | `boolean` | Whether the requester is a node rather than a personal device. |

### `DirectoryBinding`

Owner-signed authorization binding a mailbox to one personal identity.

| Field | Type | Meaning |
| --- | --- | --- |
| `mailbox` | `string` | Bound mailbox. |
| `identity` | `PublicKey` | Personal identity root key allowed to sign directories for it. |
| `issued_at` | `uint64` | Creation time in Unix seconds. |
| `signature` | `SignatureBytes` | Owner authority signature. |

### `DirectoryConsent`

Owner consent for one exact directory published over the admin path.

| Field | Type | Meaning |
| --- | --- | --- |
| `expires_at` | `uint64` | Deadline. |
| `signature` | `base64url` | Owner signature. |

### `DirectoryEntry`

Owner summary of one known directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `identity` | `string` | Identifier of the identity. |
| `version` | `uint64` | Version. |
| `mailbox` | `string` | Mailbox on the hosting node. |
| `host` | `string` or `null` | Hosting node, when remote or declared. |
| `local` | `boolean` | Whether this node hosts it. |
| `devices` | `uint` | Number of enrolled devices. |
| `expires_at` | `uint64` | Expiry in Unix seconds. |

### `DirectoryHost`

Node and mailbox that accept content for an identity.

| Field | Type | Meaning |
| --- | --- | --- |
| `endpoint` | `string` | Mesh endpoint of the hosting node. |
| `mailbox` | `string` | Mailbox on that node. |

### `DirectoryMark`

What a holder remembers about the newest accepted directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `identity` | `string` | Identifier of the identity key. |
| `version` | `uint64` | Accepted version. |
| `digest` | `string` | Digest of the accepted body. |

### `EncryptionKey`

ML-KEM-1024 public key as bytes.

[`integer`; 1568]

### `EndReason`

Why a stream ended or could not start.

| Value | Meaning |
| --- | --- |
| `closed` | One side closed it in an orderly way. |
| `unavailable` | The endpoint is not being hosted. |
| `busy` | A concurrency bound is reached. |
| `declined` | The host declined the call. |
| `timed-out` | Establishment took too long. |
| `idle` | No traffic within the idle limit. |
| `expired` | The stream or a grant reached the end of its lifetime. |
| `disconnected` | A side went away without closing. |
| `revoked` | The other side lost its authorization. |
| `withdrawn` | The owner withdrew approval for the endpoint or peer. |
| `violation` | A side broke the framing or flow-control rules. |
| `no-path` | No interactive path leads to the target node. |
| `unsuitable` | The path cannot meet the declared requirements. |
| `path-lost` | The carrying path was lost. |

### `EndpointInfo`

One endpoint visible to a caller.

| Field | Type | Meaning |
| --- | --- | --- |
| `endpoint` | `ApplicationEndpoint` | Approved configuration. |
| `hosted` | `boolean` | Whether the host is listening now. |
| `active` | `uint16` | Streams in progress. |

### `EpochBody`

Signed content of an `EpochNotice`.

| Field | Type | Meaning |
| --- | --- | --- |
| `owner` | `string` | Identifier of the owner authority key. |
| `grant_id` | `GrantId` | Grant this statement is about. |
| `epoch` | `uint64` | Current revocation epoch of the service. |
| `record` | `string` | Digest of the accompanying owner record, or empty before the first. |
| `revoked` | `boolean` | Whether `grant_id` is revoked. |
| `binding` | `base64url` | Channel this statement was issued on. |

### `EpochNotice`

Service-signed revocation state for one grant on one channel.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `base64url` | Exact signed bytes of an `EpochBody`. |
| `signature` | `base64url` | Service signature over the domain and `body`. |
| `record` | `RecordEvidence` or `null` | Latest owner-signed record. |

### `ErrorCode`

Stable public error category. It never contains internal details or secrets.

| Value | Meaning |
| --- | --- |
| `authentication` | Authentication failed. |
| `expired` | Authorization expired. |
| `revoked` | Authorization was revoked. |
| `denied` | Operation is not granted. |
| `binding-mismatch` | Connection binding mismatch. |
| `invalid` | Request was invalid. |
| `conflict` | Revision conflict. |
| `approval-required` | Owner-presence approval is required. |
| `internal` | Internal cryptographic or storage failure. |
| `unsupported` | The request needs a protocol capability that was not negotiated. |

### `Established`

What both applications learn when a stream is established.

| Field | Type | Meaning |
| --- | --- | --- |
| `call` | `string` | Random identifier shared by both ends. |
| `service_id` | `string` | Endpoint name. |
| `kind` | `ServiceType` | Traffic class. |
| `limits` | `RelayLimits` | Bounds. |
| `caller` | `string` | Caller key identifier claimed by the nodes. |
| `host` | `string` | Host key identifier claimed by the nodes. |
| `path` | `PathReport` | Path from caller to host. |

### `ExchangeMessage`

One message carried by `TransferClass::Directory`.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `type=catalog` | catalog: `base64url` | The sender's signed catalog of the directories it hosts. |
| `type=fetch` | identity: `string` | Asks for one advertised directory. |
| `type=body` | directory: `DeviceDirectory` | Answers a fetch. |

### `Executed`

Result of an executed operation.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `type=change` | outcome: `ChangeOutcome` | The change was applied. |
| `type=enrollment` | version: `uint64` | The directory was published. |
| `type=grant` | grant: `Grant` | The grant was registered. |
| `type=invitation` | invitation: `PairingInvitation` | The invitation was registered. |

### `FastPath`

Whether a direct fast path to the other node was observed. Streams always travel over mesh-link sessions.

| Value | Meaning |
| --- | --- |
| `not-applicable` | The stream stays on one node. |
| `absent` | The daemon observed none. |
| `direct` | A direct fast-path session to that node exists. |
| `relayed` | Only a relayed fast-path session to that node exists. |

### `Grant`

A signed grant. The signature covers a domain-separated canonical encoding of `GrantBody`.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `GrantBody` | Signed fields. |
| `signature` | `SignatureBytes` | Owner signature over the body. |

### `GrantBody`

Signed fields of a grant. The grant is not delegable.

| Field | Type | Meaning |
| --- | --- | --- |
| `nonce` | [`uint8`; 24] | Unique cryptographic nonce so renewing a grant does not reuse an id. |
| `subject` | `PublicKey` | Public key of the paired application. |
| `issuer` | `PublicKey` | Public key of the owner authority that issued the grant. |
| `rules` | list of `CapabilityRule` | Capabilities and their exact resource selectors. |
| `issued_at` | `uint64` | Issue time in Unix seconds supplied by the caller. |
| `expires_at` | `uint64` | Exclusive expiry time in Unix seconds. |
| `server?` | `PublicKey` or `null` | Pinned integration service key that presents challenges and signs tickets for this grant. `None` is the legacy combined owner/service key. |
| `pairing_id?` | [`uint8`; 24] or `null` | Pairing request completed by this grant, when it was issued through the owner pairing workflow. |

### `GrantId`

Stable identifier of a signed grant.

`string`

### `GrantProposal`

Asks the owner to issue a grant to another application key.

| Field | Type | Meaning |
| --- | --- | --- |
| `subject` | `base64url` | Application key that would receive the grant. |
| `label` | `string` | Description chosen by the requester. |
| `rules` | list of `CapabilityRule` | Requested authority. |
| `lifetime_secs` | `uint64` | Requested lifetime. |

### `IdentityRecord`

What a node knows about one identity.

| Field | Type | Meaning |
| --- | --- | --- |
| `directory` | `DeviceDirectory` or `null` | Newest verified directory. |
| `advertised` | `DirectoryMark` or `null` | Newest pointer advertised by a linked node. A pointer ahead of `directory` means the held copy is stale. |
| `local` | `boolean` | Whether this node hosts the returned directory. |

### `IncomingCall`

A call waiting for its host.

| Field | Type | Meaning |
| --- | --- | --- |
| `call` | `string` | Identifier to accept or decline. |
| `caller` | `string` | Caller key identifier claimed by the nodes. |
| `via?` | `string` or `null` | Mesh node the call came through. |

### `IngressPolicy`

Which objects arriving from other nodes this node stores.

| Field | Type | Meaning |
| --- | --- | --- |
| `mailboxes` | list of `string` | Mailboxes hosted here besides enrolled services and bound directories. |
| `peers` | list of `string` or `null` | Mesh endpoints allowed to deliver. `None` allows any linked peer. |
| `senders` | list of `string` or `null` | Object sender identifiers allowed to deliver. `None` allows any. |
| `peer_quota_bytes` | `uint64` | Bytes one peer may occupy in storage. |
| `max_object_bytes` | `uint64` | Largest accepted encoded object. |

### `IntegrationCapability`

A capability available to a paired third-party application.

| Value | Meaning |
| --- | --- |
| `network-observe` | Read the node summary and permitted capabilities. |
| `interface-read` | Read interface desired and observed state. |
| `interface-configure` | Change interfaces within the granted resource selectors. |
| `radio-read` | Read discovered and configured radios. |
| `radio-configure` | Change radio settings allowed by node policy. |
| `peer-read` | Read peers and their verified identities. |
| `contact-manage` | Manage contact records and trust decisions. |
| `path-read` | Read paths, links, and delivery characteristics. |
| `service-read` | Read registered service endpoints. |
| `service-register` | Register a quantlinks-delivered service endpoint. |
| `object-list` | List objects in permitted mailboxes and services. |
| `object-transfer` | Retrieve or upload object bytes for permitted objects. |
| `object-send` | Send objects to permitted recipients. |
| `directory-resolve` | Resolve a signed personal device directory for a mailbox. |
| `directory-publish` | Publish a newer signed personal device directory for a mailbox. |
| `access-request` | Propose grants and invitations for the owner to approve. |

### `InvitationProposal`

Asks the owner to create a remote pairing invitation.

| Field | Type | Meaning |
| --- | --- | --- |
| `endpoint` | `string` | Address remote clients dial. |
| `lifetime_secs` | `uint64` | Requested lifetime. |

### `InvitationSummary`

Non-secret invitation metadata shown by the owner CLI.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | [`uint8`; 24] | Invitation identifier. |
| `endpoint` | `string` | Endpoint text. |
| `expires_at` | `uint64` | Exclusive expiry. |

### `KeyWrap`

A content key wrapped to one recipient device or service key.

| Field | Type | Meaning |
| --- | --- | --- |
| `recipient_key_id` | `string` | Identifier of the key in the recipient directory. |
| `kem_ciphertext` | `base64url` | ML-KEM ciphertext establishing the wrapping secret. |
| `ciphertext` | `base64url` | Suite-tagged sealed record containing the wrapped content key. |

### `LegKind`

Role of one leg.

| Value | Meaning |
| --- | --- |
| `application-data` | Local IPC between an application and the node on its machine. |
| `headless-relay` | Network hop between an application and a headless node relaying it. |
| `mesh` | Hop between two mesh nodes. |

### `LegTransport`

Transport observed on a leg.

| Value | Meaning |
| --- | --- |
| `ipc` | Unix socket or named pipe. |
| `quic` | QUIC. |
| `mesh-link` | Sealed mesh-link session over UDP. |
| `mesh-route` | A route known from mesh announcements, unusable for streams. |
| `unknown` | The daemon observed no route. |

### `LinkCall`

First frame of a stream crossing a mesh link.

| Field | Type | Meaning |
| --- | --- | --- |
| `service_id` | `string` | Endpoint on the receiving node. |
| `caller` | `string` | Caller key identifier. |
| `leg` | `PathLeg` | Leg between the caller and the sending node. |

### `NodeSettings`

Owner-controlled node settings.

| Field | Type | Meaning |
| --- | --- | --- |
| `sequence` | `uint64` | Sequence of the last applied command. |
| `ingress` | `IngressPolicy` | Ingress policy. |
| `presence` | `PresencePolicy` | Owner presence policy. |
| `relay` | `RelayPolicy` | Approved application endpoints. |

### `ObjectBody`

Signed object header body. It commits to every chunk by digest.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint16` | Format version. |
| `encoding` | `ContentEncoding` | Content encoding. Compression is unsupported. |
| `recipient` | `Recipient` | Protection boundary and recipient mailbox. |
| `sender` | `base64url` | Authenticated sender. Delivery relays do not need to decrypt this. |
| `created_at` | `uint64` | Creation time in Unix seconds. |
| `expires_at` | `uint64` | Expiry time in Unix seconds; receivers reject content at or after it. |
| `length` | `uint64` | Plaintext length, which fixes every chunk position. |
| `manifest` | `SealedRecord` | Encrypted object metadata. |
| `chunk_digests` | `base64url` | Concatenated SHA-384 digests of the sealed chunks, in order. |
| `key_wraps` | list of `KeyWrap` | Content-key wraps, one per recipient key. |

### `ObjectDocument`

A complete QLO2 object container. Unpadded base64url.

`base64url`

### `ObjectId`

SHA-384 object identifier. Unpadded base64url.

`base64url`

### `ObjectMetadata`

Private metadata visible only to a content key holder.

| Field | Type | Meaning |
| --- | --- | --- |
| `filename` | `string` | Suggested file name. Receivers treat it as untrusted display text. |
| `media_type` | `string` | Suggested media type. Receivers treat it as a hint. |
| `length` | `uint64` | Plaintext byte length. |

### `ObjectSummary`

Metadata a relay can expose without the object decryption key.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `ObjectId` | Content identifier. |
| `recipient` | `Recipient` | Protection boundary and recipient mailbox. |
| `sealed_size` | `uint64` | Encrypted object size in bytes. |
| `created_at` | `uint64` | Creation time in Unix seconds. |
| `expires_at` | `uint64` | Expiry time in Unix seconds. |

### `ObservedRoute`

Route the daemon's mesh router holds for a destination.

| Field | Type | Meaning |
| --- | --- | --- |
| `next_hop` | `string` | Next hop. |
| `interface` | `uint32` | Local interface. |
| `hops` | `uint8` | Announced hop count. |

### `Operation`

The exact operation under review.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `type=change` | kind: `ResourceKind`, change: `ChangeRequest`, before: `object` | A resource change at a known revision. |
| `type=enrollment` | mailbox: `string`, replaces: `string`, before: list of `DeviceRequest`, directory: `DeviceDirectory` | Publication of a successor directory. |
| `type=grant` | grant: `GrantProposal` | Issuance of a grant. |
| `type=invitation` | invitation: `InvitationProposal` | Creation of an invitation. |

### `OperationBody`

Everything a decision commits to.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `string` | Random identifier. |
| `service` | `string` | Identifier of the node that will execute the operation. |
| `grant_id` | `GrantId` | Grant under which it was requested. |
| `requested_by` | `string` | Identifier of the requesting application key. |
| `resource` | `ResourceId` | Affected resource. |
| `revision` | `uint64` | Revision the operation applies to. |
| `operation` | `Operation` | The operation. |
| `requested_at` | `uint64` | Creation time. |
| `expires_at` | `uint64` | Time after which no decision is accepted. |

### `OperationDecision`

Owner decision on one pending operation.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `DecisionBody` | Signed content. |
| `artifact` | `Artifact` | Artifact matched by `body.artifact`. |
| `signature` | `base64url` | Owner signature. |

### `OperationRecord`

Durable outcome of one idempotent operation, scoped to the calling grant.

| Field | Type | Meaning |
| --- | --- | --- |
| `grant_id` | `GrantId` | Grant that issued the operation. |
| `key` | `string` | Caller-chosen idempotency key. |
| `digest` | list of `uint8` | SHA-384 digest of the exact change request. |
| `outcome` | `ChangeOutcome` | Committed outcome returned on replay. |

### `OperationState`

Lifecycle of a pending operation.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `state=pending` |  | Waiting for the owner. |
| `state=applied` | result: `Executed` | Approved and executed. |
| `state=denied` |  | Denied by the owner. |
| `state=cancelled` |  | Withdrawn by the requester. |
| `state=expired` |  | No decision arrived in time. |
| `state=failed` | code: `ErrorCode` | Approved, but execution failed, for example on a stale revision. |

### `OperationStatus`

An operation and its state.

| Field | Type | Meaning |
| --- | --- | --- |
| `pending` | `PendingOperation` | The operation. |
| `status` | `OperationState` | Current state. |

### `OperationSummary`

Compact listing entry.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `string` | Operation identifier. |
| `operation` | `string` | Operation type. |
| `resource` | `ResourceId` | Affected resource. |
| `revision` | `uint64` | Affected revision. |
| `expires_at` | `uint64` | Deadline. |
| `stage` | `Stage` | Lifecycle stage. |

### `OutboundObject`

One object waiting for durable mesh delivery to a destination endpoint.

| Field | Type | Meaning |
| --- | --- | --- |
| `destination` | `string` | Destination mesh endpoint text. |
| `object` | `ObjectDocument` | Signed encrypted object. |

### `OwnerCommand`

An administrative action only the owner may take.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `command=set-ingress` | policy: `IngressPolicy` | Replaces the ingress policy. |
| `command=set-presence` | policy: `PresencePolicy` | Chooses which further operations go through owner review. |
| `command=set-relay` | policy: `RelayPolicy` | Replaces the approved application endpoints and relay peers. |
| `command=set-remote` | listen: `string` or `null` | Starts or stops the remote listener. |

### `PairingApproval`

Result shown by the node after the owner selects the grant.

| Field | Type | Meaning |
| --- | --- | --- |
| `transcript` | `PairingTranscript` | Confirmed transcript. |
| `grant` | `Grant` | Owner-issued grant. Issuance alone does not activate it on a session. |
| `confirmation` | `SignatureBytes` | Owner signature over the confirmed transcript and grant id. |

### `PairingCeremony`

Server-side pairing ceremony. The SAS is never secret; it detects an altered transcript when compared through the owner's trusted surface.

| Field | Type | Meaning |
| --- | --- | --- |
| `transcript` | `PairingTranscript` | Transcript to display and confirm. |
| `authenticating_string` | `string` | Six decimal digits derived from both keys and nonces. |

### `PairingClientRequest`

Unauthenticated pairing requests accepted at the dedicated pairing endpoint. They grant no capability.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `method=begin` | request: `PairingRequest` | Submit a pairing request and obtain the authenticating string. |
| `method=poll` | id: [`uint8`; 24] | Poll a pending request for the owner-signed grant. |
| `method=cancel` | id: [`uint8`; 24] | Cancel a pending request (owner denial remains authoritative). |

### `PairingClientResponse`

Pairing endpoint responses.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=pending` | pending: `PendingPairing` | Request is waiting for owner approval. |
| `kind=approved` | grant: `Grant` | Owner approved the request; the client verifies the owner signature. |
| `kind=notice` | code: `ErrorCode` | Request was denied, expired, or unknown. |

### `PairingInvitation`

Signed admission to submit a remote pairing request. It never grants capabilities; owner approval still produces the grant on the node.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | [`uint8`; 24] | Random single-use identifier. |
| `server` | `PublicKey` | Pinned owner access public key. |
| `endpoint` | `string` | Endpoint text interpreted by the remote transport. |
| `secret` | [`uint8`; 32] | High-entropy admission secret presented with the request. |
| `service?` | `PublicKey` or `null` | Dedicated service key pinned for the remote node, when remote. |
| `tls_fingerprint?` | [`uint8`; 32] or `null` | Pinned SHA-384/256-bit TLS certificate fingerprint for remote QUIC. |
| `certificate_der?` | list of `uint8` or `null` | DER certificate corresponding to the pinned fingerprint, so a remote client can verify it without trust on first use. |
| `issued_at` | `uint64` | Creation time in Unix seconds. |
| `expires_at` | `uint64` | Exclusive expiry in Unix seconds. |
| `signature` | `SignatureBytes` | Owner signature over the invitation. |

### `PairingRequest`

Client's unauthenticated request to begin pairing. It grants nothing.

| Field | Type | Meaning |
| --- | --- | --- |
| `label` | `string` | Requested application label, shown to the owner as untrusted text. |
| `client` | `PublicKey` | Application access public key. |
| `nonce` | [`uint8`; 24] | Client nonce preventing replay of an old transcript. |

### `PairingTranscript`

Pairing transcript authenticated by a short string the owner compares on the trusted quantlinks surface and in the requesting application.

| Field | Type | Meaning |
| --- | --- | --- |
| `server` | `PublicKey` | Node/owner public key that will issue the grant. |
| `client` | `PublicKey` | Application public key. |
| `client_nonce` | [`uint8`; 24] | Client nonce. |
| `server_nonce` | [`uint8`; 24] | Server nonce. |

### `PathLeg`

One observed leg.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | `LegKind` | Role. |
| `transport` | `LegTransport` | Transport. |
| `from` | `string` | Application key identifier or node. |
| `to` | `string` | Application key identifier or node. |
| `rtt_ms?` | `uint64` or `null` | Measured round-trip time. |
| `route?` | `ObservedRoute` or `null` | What the mesh router separately knows about this destination. |

### `PathReport`

The path as observed by the nodes carrying it.

| Field | Type | Meaning |
| --- | --- | --- |
| `scope` | `PathScope` | Local, remote, or relayed. |
| `delivery` | `ServiceDeliveryClass` | Delivery class. |
| `protection` | `Protection` | Protection boundary. |
| `legs` | list of `PathLeg` | Legs from caller to host. |
| `relays` | list of `string` | Known intermediaries in order. |
| `unknown_hops` | `boolean` | Intermediaries exist that were not observed. |
| `complete` | `boolean` | False while part of the path has not been learned. |
| `usable` | `boolean` | Whether the known legs can carry an interactive stream. |
| `rtt_ms?` | `uint64` or `null` | Sum of leg round-trip times, when every network leg was measured. |
| `bottleneck?` | `uint8` or `null` | Index of the slowest measured leg. |
| `fast_path` | `FastPath` | Fast path availability. |

### `PathRequirements`

Conditions a caller sets for the path.

| Field | Type | Meaning |
| --- | --- | --- |
| `max_rtt_ms?` | `uint64` or `null` | Longest acceptable round-trip time. Unmeasured legs fail this. |
| `widest` | `PathScope` | Widest acceptable scope. |
| `max_relays?` | `uint8` or `null` | Most intermediaries. |
| `known_hops` | `boolean` | Refuse paths with unobserved intermediaries. |
| `direct_fast_path` | `boolean` | Refuse unless a direct fast path to the other node was observed. |
| `end_on_degrade` | `boolean` | End an established stream when its path stops qualifying. Otherwise the change is only reported. |

### `PathScope`

How far a stream travels.

| Value | Meaning |
| --- | --- |
| `local` | Both applications share one machine with the node. |
| `remote` | One node relays between its applications over the network. |
| `relayed` | The stream crosses from one node to another. |

### `PeerLink`

Observed state of one linked peer.

| Field | Type | Meaning |
| --- | --- | --- |
| `peer` | `string` | Mesh endpoint identifier. |
| `rtt_ms` | `uint64` or `null` | Smoothed round-trip time, once measured. |
| `reachable` | `boolean` | Whether the peer has answered on this protocol. |

### `PendingOperation`

One operation awaiting the owner, as shown for review.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `OperationBody` | Reviewed content. |
| `digest` | `string` | Digest of `body`. |

### `PendingPairing`

A bounded, expiring request waiting for the owner's decision. Holding one grants no capability and never authorizes a control connection.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | [`uint8`; 24] | Random pending identifier used only by the owner surface. |
| `label` | `string` | Display label supplied by the unauthenticated client. |
| `ceremony` | `PairingCeremony` | Transcript and authenticating string the owner compares. |
| `expires_at` | `uint64` | Exclusive expiry in Unix seconds. |

### `PresencePolicy`

Owner-chosen policy for operations beyond the fixed resource rules.

| Field | Type | Meaning |
| --- | --- | --- |
| `enrollment` | `boolean` | Adding a device to a hosted directory needs owner approval. |
| `grant_requests` | `boolean` | Integrations may propose new grants for the owner to approve. |
| `invitation_requests` | `boolean` | Integrations may propose remote invitations for the owner to approve. |

### `Proposal`

What an integration asks for.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `type=change` | change: `ChangeRequest` | A resource change. |
| `type=enrollment` | mailbox: `string`, directory: `DeviceDirectory` | A signed successor directory that enrolls devices. |
| `type=grant` | grant: `GrantProposal` | A new grant. |
| `type=invitation` | invitation: `InvitationProposal` | A remote invitation. |

### `Protection`

Who can read stream contents.

| Value | Meaning |
| --- | --- |
| `end-to-end` | Only the two applications hold the keys. |

### `PublicKey`

ML-DSA-87 public key as bytes.

[`integer`; 2592]

### `PublishedDirectory`

Public published personal device directory.

| Field | Type | Meaning |
| --- | --- | --- |
| `mailbox` | `string` | Personal identity mailbox. |
| `directory` | `DeviceDirectory` | Signed directory. |

### `Recipient`

Address of the object's recipient collection.

| Field | Type | Meaning |
| --- | --- | --- |
| `mode` | `ContentMode` | Security boundary for this object. |
| `mailbox` | `string` | Service identifier or personal identity identifier. |

### `RecordEvidence`

Compact carriage of an owner-signed `RevocationEpoch`.

| Field | Type | Meaning |
| --- | --- | --- |
| `epoch` | `uint64` | Epoch number. |
| `revoked` | list of `GrantId` | Every revoked grant. |
| `issued_at` | `uint64` | Creation time in Unix seconds. |
| `signature` | `base64url` | Owner signature. |

### `Refusal`

Why a peer refused a transfer.

| Value | Meaning |
| --- | --- |
| `denied` | The receiver does not host the mailbox or policy excludes the sender. |
| `quota` | The peer or node quota is exhausted. |
| `busy` | Too many transfers are active. |
| `invalid` | The content failed verification. |
| `unavailable` | Storage failed; retry later. |

### `RegisteredService`

Durable public registration of one interactive service endpoint.

| Field | Type | Meaning |
| --- | --- | --- |
| `service_id` | `string` | Service identifier. |
| `owner` | `PublicKey` | Owning application public key. |
| `mode` | `ServiceStreamMode` | Built-in service behavior. |

### `RelayAnswer`

| Field | Type | Meaning |
| --- | --- | --- |
| `host` | `base64url` | ML-DSA-87 public key. Unpadded base64url. |
| `encapsulated` | `base64url` | Bytes. Unpadded base64url. |

### `RelayHello`

| Field | Type | Meaning |
| --- | --- | --- |
| `terms` | `Terms` |  |
| `caller` | `base64url` | ML-DSA-87 public key. Unpadded base64url. |
| `ephemeral` | `base64url` | Bytes. Unpadded base64url. |
| `fresh` | [`uint8`; 32] |  |

### `RelayLimits`

Per-endpoint and per-stream bounds.

| Field | Type | Meaning |
| --- | --- | --- |
| `max_clients` | `uint16` | Simultaneous streams on this endpoint. |
| `max_frame_bytes` | `uint32` | Largest data frame. |
| `window_bytes` | `uint32` | Bytes in flight per direction before the receiver returns credit. |
| `idle_secs` | `uint32` | A stream carrying nothing for this long ends. |
| `lifetime_secs` | `uint32` | A stream ends after this long regardless of traffic. |

### `RelayPolicy`

Owner-approved relay configuration. The default approves nothing.

| Field | Type | Meaning |
| --- | --- | --- |
| `endpoints` | list of `ApplicationEndpoint` | Endpoints hosted on this node. |
| `peers` | list of `string` | Mesh nodes this node exchanges streams with in either direction. |

### `RelayReply`

Replies other than a stream ticket.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `result=endpoints` | endpoints: list of `EndpointInfo` | Visible endpoints. |
| `result=path` | path: `PathReport` | Current path. |
| `result=declined` |  | The call was refused by its host. |
| `result=refused` | reason: `EndReason` | The request cannot be served. Nothing was stored for later. |

### `RelayRequest`

Requests under the `application-relay` capability.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `op=list` |  | Lists approved endpoints this grant may use. |
| `op=host` | service_id: `string` | Asks for the listener channel of an endpoint. |
| `op=accept` | service_id: `string`, call: `string` | Asks for the channel of one announced call. |
| `op=decline` | service_id: `string`, call: `string` | Refuses one announced call. |
| `op=open` | service_id: `string`, node?: `string` or `null`, requires: `PathRequirements` | Asks for a channel to an endpoint. |
| `op=probe` | service_id: `string`, node?: `string` or `null` | Reports the path an open would take now. |

### `RemotePairingHello`

| Field | Type | Meaning |
| --- | --- | --- |
| `invitation` | `PairingInvitation` |  |
| `secret` | [`uint8`; 32] |  |
| `request` | `PairingRequest` |  |
| `proof` | `SignatureBytes` |  |

### `Request`

Authenticated control requests. Every operation is authorized again against the live session and current revocation state.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `method=list-resources` | kind: `ResourceKind` | List resources of one kind visible to the grant. |
| `method=get-resource` | id: `ResourceId` | Read one authorized resource. |
| `method=apply-change` | change: `ChangeRequest`, idempotency_key: `string` or `null` | Apply a typed change through the transport adapter. |
| `method=set-secret` | resource: `ResourceId`, field: `string`, value: `base64url` | Write a declared secret. The value is never echoed or projected. |
| `method=watch` | kind: `ResourceKind`, after: `uint64` | Resume a bounded resource watch. |
| `method=list-objects` | mailbox: `string` | List encrypted object summaries in an authorized mailbox. |
| `method=register-service` | service_id: `string`, mode: `ServiceStreamMode` | Register an interactive service endpoint. |
| `method=open-service` | service_id: `string` | Open an interactive stream to a registered service. |
| `method=propose-operation` | proposal: `Proposal` | Ask the owner to approve one operation. |
| `method=get-operation` | id: `string` | Read an operation requested under this grant. |
| `method=cancel-operation` | id: `string` | Withdraw an operation that is still pending. |
| `method=relay` | request: `RelayRequest` | Application relay control. |
| `method=list-operations` |  | List recent operations requested under this grant. |
| `method=publish-directory` | mailbox: `string`, directory: `DeviceDirectory` | Publish a newer signed personal device directory. Requires a `DirectoryPublish` grant and rejects non-increasing versions. |
| `method=resolve-directory` | mailbox: `string` | Resolve the latest signed device directory for a mailbox. |
| `method=get-revocation-epoch` |  | Read the latest owner-signed revocation epoch record. |
| `method=send-object` | destination: `string`, object: `ObjectDocument` | Store an encrypted object locally and schedule idempotent delivery to a destination mesh endpoint. The node needs no content key. |
| `method=request-write` | object_id: `ObjectId`, mailbox: `string`, length: `uint64`, destination: `string` or `null` | Request a one-use ticket to stream an encoded object over a data channel. Repeating the request for the same object resumes it. Requires the `streaming-upload` capability. |
| `method=request-read` | object_id: `ObjectId`, mailbox: `string`, offset: `uint64`, length: `uint64` | Request a one-use ticket for a bounded object read. A zero `length` asks for the rest of the object. |
| `method=delivery-status` | destination: `string`, object_id: `ObjectId` | Reports progress of an object queued for another node. |
| `method=watch-epoch` | after: `uint64`, wait_millis: `uint64` | Wait until revocation state moves past `after`. |
| `method=resolve-identity` | identity: `string` | Resolves a personal identity by key identifier across linked nodes. |
| `method=attenuate` | rules: list of `CapabilityRule` | Keeps only `rules` for the rest of this session. |
| `method=close` |  | End this session. |

### `ResourceEvent`

A projected change. Only resources visible to the receiving grant are returned by `ResourceStore::changes_since`.

| Field | Type | Meaning |
| --- | --- | --- |
| `sequence` | `uint64` | Monotonic event sequence. |
| `snapshot` | `ResourceSnapshot` | Resource after the change. |
| `changed_fields` | list of `string` | Names of fields that changed. Secret field names are omitted. |

### `ResourceId`

An opaque resource identifier assigned by quantlinks.

`string`

### `ResourceKind`

The kind of a resource visible through the integration contract.

| Value | Meaning |
| --- | --- |
| `node` | Node summary. |
| `radio` | Attached or configured radio. |
| `interface` | A network interface. |
| `link` | A physical or logical link between interfaces and peers. |
| `peer` | A verified peer identity. |
| `path` | An observed path to a peer. |
| `service` | A registered service endpoint. |
| `mailbox` | A mailbox or hosted object collection. |
| `object` | An individual downloadable object. |

### `ResourceRecordState`

Durable form of one resource. Secrets are intentionally absent.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | `ResourceKind` | Resource kind. |
| `schema` | `ResourceSchema` | Typed field policy. |
| `snapshot` | `ResourceSnapshot` | Desired revision, desired fields, and last observation. |

### `ResourceRevision`

Monotonic revision of one resource's desired state.

`uint64`

### `ResourceSchema`

A service-defined set of fields that an integration client may change.

| Field | Type | Meaning |
| --- | --- | --- |
| `managed_fields` | list of `string` | Fields managed through typed public operations. |
| `secret_fields` | list of `string` | Fields that are write-only and never included in a snapshot. |
| `sensitivity?` | map of `Sensitivity` | Sensitivity of each managed field. A managed field without a declaration counts as sensitive. |

### `ResourceSelector`

Restricts a capability to one resource or to every present and future resource of a kind selected by the owner.

| Field | Type | Meaning |
| --- | --- | --- |
| `kind` | `ResourceKind` | Resource kind. |
| `id` | `ResourceId` or `null` | A particular resource, or `None` for the whole granted kind. |

### `ResourceSnapshot`

Public desired and observed state of a resource.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `ResourceId` | Opaque resource identifier. |
| `kind` | `ResourceKind` | Resource kind. |
| `revision` | `ResourceRevision` | Committed desired revision. |
| `desired` | `object` | Desired settings visible to this client. |
| `observed` | `object` | Last observed state. Observation never advances the desired revision. |

### `Response`

Responses to authenticated requests.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=resources` | resources: list of `ResourceSnapshot`, sequence: `uint64` | Resources visible to the caller. |
| `kind=resource` | snapshot: `ResourceSnapshot` or `null` | One resource, or none when it is not visible. |
| `kind=change` | outcome: `ChangeOutcome` | Committed change outcome. |
| `kind=secret-set` | length: `uint` | Secret write metadata. |
| `kind=watch` | result: `WatchResult` | Projected watch result. |
| `kind=objects` | objects: list of `ObjectSummary` | Encrypted object summaries. |
| `kind=operation` | operation: `OperationStatus` | An operation subject to owner approval. |
| `kind=operations` | operations: list of `OperationSummary` | Recent operations of the caller's grant. |
| `kind=directory-published` | version: `uint64` | Directory publication accepted. |
| `kind=directory` | directory: `DeviceDirectory` or `null` | Latest signed device directory, if any. |
| `kind=revocation-epoch` | record: `RevocationEpoch` or `null` | Latest owner-signed revocation epoch record. |
| `kind=service-registered` | service_id: `string` | Service endpoint registered. |
| `kind=service-ticket` | ticket: `ServiceTicket`, delivery: `ServiceDeliveryClass` | Interactive service stream ticket. |
| `kind=object-stored` | summary: `ObjectSummary` | Stored object acknowledgement. |
| `kind=ticket` | ticket: `TransferTicket` | One-use transfer ticket. |
| `kind=delivery-status` | status: `DeliveryStatus` | Cross-node delivery progress. |
| `kind=identity` | record: `IdentityRecord` | Answer to `Request::ResolveIdentity`. |
| `kind=relay` | reply: `RelayReply` | Outcome of an application relay operation. |
| `kind=attenuated` | rules: list of `CapabilityRule` | The session was narrowed. |
| `kind=closed` |  | Session closed. |
| `kind=epoch-notice` | notice: `EpochNotice` | Signed revocation state. A revoked grant receives only this response. |
| `kind=error` | code: `ErrorCode` | Request was refused. Messages carry a closed category only. |

### `Review`

Owner-facing rendering of one pending operation.

| Field | Type | Meaning |
| --- | --- | --- |
| `id` | `string` | Operation identifier. |
| `operation` | `string` | Operation type. |
| `resource` | `string` | Affected resource. |
| `revision` | `uint64` | Affected revision. |
| `requested_by` | `string` | Requesting application key identifier. |
| `grant_id` | `string` | Grant of the requester. |
| `expires_at` | `uint64` | Deadline. |
| `digest` | `string` | Digest the reviewer confirms. |
| `approved` | `boolean` | Whether the owner is about to approve. |
| `lines` | list of `ReviewLine` | Exact values. |

### `ReviewLine`

One exact field value under review.

| Field | Type | Meaning |
| --- | --- | --- |
| `field` | `string` | Field name. |
| `before` | any JSON value | Current value. |
| `after` | any JSON value | Proposed value. |

### `RevocationEpoch`

Owner-signed statement that every grant in `revoked` is no longer usable at or after this epoch. Clients persist the greatest accepted epoch.

| Field | Type | Meaning |
| --- | --- | --- |
| `epoch` | `uint64` | Strictly monotonic epoch number. |
| `revoked` | list of `GrantId` | Revoked grant identifiers at this epoch. |
| `issued_at` | `uint64` | Creation time in Unix seconds. |
| `signature` | `SignatureBytes` | Owner authority signature. |

### `SealedRecord`

A random nonce and authenticated ciphertext.

| Field | Type | Meaning |
| --- | --- | --- |
| `ciphertext` | `base64url` | Suite-tagged sealed record containing its random nonce and tag. |

### `Sensitivity`

Who may change a managed field.

| Value | Meaning |
| --- | --- |
| `routine` | Any client holding the write capability. |
| `owner-approval` | The owner must approve each change. |

### `ServerChallenge`

Server challenge proving control of the owner authority and supplying freshness for the channel binding.

| Field | Type | Meaning |
| --- | --- | --- |
| `server` | `PublicKey` | Dedicated integration service public key presenting this challenge. |
| `owner` | `PublicKey` | Owner authority public key pinned by the client. Legacy services use the same key for both roles. |
| `server_nonce` | [`uint8`; 24] | Fresh server nonce. |
| `capabilities` | list of `string` | Offered capabilities the server accepted, in offered order. |
| `signature` | `SignatureBytes` | Service signature over the hello, owner, server key, and nonce. |

### `ServiceDeliveryClass`

Interaction class reported to clients. There is no silent fallback to store-and-forward for an interactive service.

| Value | Meaning |
| --- | --- |
| `interactive` | Interactive reliable ordered stream. |

### `ServiceEnrollment`

Owner-signed enrollment of a node-held service encryption key.

| Field | Type | Meaning |
| --- | --- | --- |
| `mailbox` | `string` | Bound mailbox and public encryption key. |
| `public_key` | `EncryptionKey` | Public ML-KEM-1024 key used by senders for service-terminated objects. |
| `issued_at` | `uint64` | Creation time in Unix seconds. |
| `signature` | `SignatureBytes` | Owner authority signature. |

### `ServicePublic`

Public service mailbox metadata shown by the owner CLI/UI.

| Field | Type | Meaning |
| --- | --- | --- |
| `mailbox` | `string` | Service mailbox identifier. |
| `public_key` | `EncryptionKey` | Public encryption key for for senders. |
| `key_id` | `string` | Stable key identifier used in object recipient key wraps. |

### `ServiceStreamMode`

Built-in service behavior. Payloads remain opaque to the node.

| Value | Meaning |
| --- | --- |
| `echo` | Echo opaque frames with backpressure; useful for connectivity and end-to-end encrypted live streams. |
| `relay` | Pair two authorized streams and relay opaque frames between them. |
| `application` | Owner-approved endpoint hosted by one application and reached through `crate::relay`. |

### `ServiceTicket`

Signed authorization for one interactive service data channel.

| Field | Type | Meaning |
| --- | --- | --- |
| `ticket_id` | [`uint8`; 24] | Single-use random identifier. |
| `server_epoch` | [`uint8`; 24] | Daemon boot generation. |
| `grant_id` | `GrantId` | Grant authorizing the stream. |
| `subject` | `PublicKey` | Device/application key authenticating the stream. |
| `service_id` | `string` | Service identifier. |
| `delivery` | `ServiceDeliveryClass` | Interaction delivery class. |
| `expires_at` | `uint64` | Exclusive expiry in Unix seconds. |
| `signature` | `SignatureBytes` | Integration service signature. |

### `ServiceType`

Bounded class of interactive traffic an endpoint carries.

| Value | Meaning |
| --- | --- |
| `generic` | Unspecified interactive traffic. |
| `messages` | Chat and other short messages. |
| `control` | Commands and their replies. |
| `live-media` | Live audio or video. |

### `SessionId`

Opaque session identifier.

`string`

### `SignatureBytes`

ML-DSA-87 signature as bytes.

[`integer`; 4627]

### `SignedCommand`

An owner command with its signature over the exact encoded body.

| Field | Type | Meaning |
| --- | --- | --- |
| `body` | `base64url` | Compact JSON `CommandBody`. |
| `signature` | `base64url` | Owner signature. |

### `Stage`

Coarse lifecycle state.

| Value | Meaning |
| --- | --- |
| `pending` | Waiting for the owner. |
| `applied` | Executed. |
| `denied` | Denied by the owner. |
| `cancelled` | Withdrawn. |
| `expired` | Timed out. |
| `failed` | Execution failed. |

### `StreamChallenge`

Fresh challenge for a data channel.

| Field | Type | Meaning |
| --- | --- | --- |
| `nonce` | [`uint8`; 24] | Random connection nonce. |

### `StreamFrame`

One bounded frame on an interactive service stream.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `kind=data` | data: `base64url` | Opaque application payload; the node never interprets it. |
| `kind=close` |  | Orderly end of stream. |
| `kind=epoch` | notice: `EpochNotice` | Sent only by the server on a guarded stream that was revoked. |

### `Terms`

Terms both applications agree on inside the handshake.

| Field | Type | Meaning |
| --- | --- | --- |
| `version` | `uint8` |  |
| `call` | `string` |  |
| `service_id` | `string` |  |
| `kind` | `ServiceType` |  |
| `limits` | `RelayLimits` |  |
| `host` | `string` |  |

### `TransferPurpose`

Kind of authorized byte access.

| Value | Meaning |
| --- | --- |
| `read` | Download bytes in the named range. |
| `write` | Upload bytes in the named range. |

### `TransferTicket`

Signed authorization for a data connection. It is not sufficient by itself: the data connection must also prove possession of `subject` and present a live grant to the server.

| Field | Type | Meaning |
| --- | --- | --- |
| `ticket_id` | [`uint8`; 24] | Single-use random ticket identifier. |
| `server_epoch` | [`uint8`; 24] | Daemon boot generation that issued this ticket. Tickets from an earlier process are rejected even if their signature and lifetime are still valid. |
| `grant_id` | `GrantId` | Grant authorizing the transfer. |
| `subject` | `PublicKey` | Device or application public key that must authenticate the data channel. |
| `object_id` | `ObjectId` | Object being transferred. |
| `mailbox` | `string` | Mailbox whose grant permits the object. |
| `offset` | `uint64` | Inclusive start offset in the sealed object representation. |
| `length` | `uint64` | Number of bytes permitted. |
| `purpose` | `TransferPurpose` | Direction of transfer. |
| `expires_at` | `uint64` | Exclusive expiry in Unix seconds. |
| `signature` | `SignatureBytes` | Server signature over all ticket fields. |

### `WatchResult`

Result of resuming a watch.

| Variant | Fields | Meaning |
| --- | --- | --- |
| `Events` | Events: list of `ResourceEvent` | Retained events after the supplied sequence. |
| `Reset` | Reset: list of `ResourceSnapshot` | The requested history is no longer retained; start from this snapshot. |

### `Welcome`

Established session notice.

| Field | Type | Meaning |
| --- | --- | --- |
| `session_id` | `SessionId` | Session identifier. The channel binding remains local to both ends. |
| `epoch?` | `EpochNotice` or `null` | Signed revocation state when `revocation-epoch` was negotiated. A notice marked revoked refuses the handshake and carries no session. |
