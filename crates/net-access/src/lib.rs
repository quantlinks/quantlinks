// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Scoped third-party access grants, pairing, sessions, stable resources, and
//! encrypted object delivery.
//!
//! The crate deliberately contains no socket or daemon code. A transport
//! authenticates a connection and supplies a channel binding; this crate
//! decides which durable grant and resource capabilities apply to it.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_docs_in_private_items,
    clippy::missing_const_for_fn,
    clippy::needless_pass_by_value,
    clippy::option_if_let_else,
    clippy::needless_pass_by_ref_mut,
    clippy::must_use_candidate,
    clippy::used_underscore_binding,
    clippy::shadow_reuse,
    clippy::shadow_unrelated,
    clippy::too_many_lines,
    clippy::unnested_or_patterns,
    clippy::std_instead_of_core,
    clippy::std_instead_of_alloc,
    reason = "items are grouped by API role; explicit state transitions and protocol wording favor clarity over pedantic micro-lints; safety lints remain enabled"
)]

extern crate alloc;

pub mod capability;
pub mod content;
pub mod error;
pub mod grant;
pub mod key;
#[cfg(unix)]
pub mod local;
#[cfg(windows)]
#[path = "local_windows.rs"]
pub mod local;
pub mod owner;
pub mod pairing;
pub mod protocol;
pub mod remote;
pub mod resource;
pub mod session;
pub mod state;
pub mod stream;
pub mod transfer;

pub use capability::{
    CapabilityRule, IntegrationCapability, ResourceId, ResourceKind, ResourceSelector,
};
pub use content::{
    ContentMode, DeviceDirectory, DeviceEntry, EncryptionKey, EncryptionKeyPair, KeyWrap,
    ObjectBody, ObjectDocument, ObjectId, ObjectMetadata, OpenedObject, Recipient, RecipientKey,
    SealedRecord, ServiceObjectDelivery,
};
pub use error::AccessError;
pub use grant::{Grant, GrantBody, GrantId};
pub use key::{KeyPair, PublicKey, SignatureBytes};
pub use owner::{
    AdminRequest, AdminResponse, DirectoryBinding, InvitationSummary, PairingClientRequest,
    PairingClientResponse, ServiceEnrollment, ServicePublic,
};
pub use pairing::{
    InvitationAdmissions, PairingApproval, PairingCeremony, PairingInvitation, PairingRegistry,
    PairingRequest, PairingTranscript, PendingPairing, authenticating_string,
};
pub use protocol::{
    AccessService, AccessSnapshot, ClientHello, ClientProof, Connection, ErrorCode, Handshake,
    OperationApproval, OperationRecord, PendingApproval, PublishedDirectory, RegisteredService,
    Request, Response, ServerChallenge, ServerConnection, Welcome, read_frame, write_frame,
};
pub use resource::{
    ChangeOutcome, ChangeRequest, ResourceEvent, ResourceProvider, ResourceRecordState,
    ResourceRevision, ResourceSchema, ResourceSnapshot, ResourceStore, WatchResult,
};
pub use session::{RevocationEpoch, Session, SessionAuthority, SessionId};
pub use state::StateFile;
pub use stream::{
    MAX_STREAM_FRAME_BYTES, MAX_STREAM_TICKET_LIFETIME_SECS, ServiceDeliveryClass,
    ServiceStreamMode, ServiceTicket, StreamChallenge, StreamFrame, StreamHandshakeResult,
    StreamProof, VerifiedServiceTicket, service_resource_id,
};
pub use transfer::{
    MAX_TRANSFER_TICKET_LIFETIME_SECS, ObjectStore, ObjectSummary, OutboundObject,
    TicketReplayCache, TransferPurpose, TransferTicket, VerifiedTicket,
};
