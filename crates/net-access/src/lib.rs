// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Scoped third-party access grants, pairing, sessions, stable resources, and
//! encrypted object delivery.
//!
//! [`protocol`] holds the time-injected authority checks. [`channel`] runs
//! them over any byte carrier, and [`local`] and [`remote`] supply carriers.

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
    clippy::large_enum_variant,
    clippy::missing_errors_doc,
    clippy::doc_markdown,
    clippy::too_many_arguments,
    clippy::redundant_closure_for_method_calls,
    clippy::type_complexity,
    clippy::significant_drop_tightening,
    clippy::manual_let_else,
    clippy::needless_continue,
    clippy::too_long_first_doc_paragraph,
    clippy::items_after_statements,
    clippy::struct_excessive_bools,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::unused_self,
    clippy::single_match_else,
    clippy::map_unwrap_or,
    clippy::missing_panics_doc,
    clippy::match_same_arms,
    clippy::implicit_clone,
    clippy::redundant_closure,
    clippy::uninlined_format_args,
    clippy::cloned_instead_of_copied,
    clippy::match_wildcard_for_single_variants,
    clippy::needless_collect,
    clippy::if_not_else,
    clippy::manual_assert,
    clippy::str_to_string,
    reason = "items are grouped by API role; explicit state transitions and protocol wording favor clarity over pedantic micro-lints; safety lints remain enabled"
)]

extern crate alloc;

pub mod admission;
pub mod capability;
pub mod channel;
pub mod command;
pub mod conformance;
pub mod consent;
pub mod content;
pub mod delivery;
pub mod epoch;
pub mod error;
pub mod exchange;
pub mod grant;
pub mod identity;
pub mod key;
#[cfg(unix)]
pub mod local;
#[cfg(windows)]
#[path = "local_windows.rs"]
pub mod local;
pub mod offline;
pub mod overview;
pub mod owner;
pub mod pairing;
pub mod presence;
pub mod protocol;
pub mod relay;
pub mod remote;
pub mod resource;
#[cfg(feature = "schema")]
pub mod schema;
pub mod session;
pub mod state;
pub mod store;
pub mod stream;
pub mod transfer;
pub mod wire;

pub use capability::{
    CapabilityRule, IntegrationCapability, ResourceId, ResourceKind, ResourceSelector,
};
pub use channel::{Channel, ControlSession, ServiceChannel};
pub use content::{
    ChunkLayout, ContentEncoding, ContentMode, DeliveryHeader, DeviceDirectory, DeviceEntry,
    EncryptionKey, EncryptionKeyPair, KeyWrap, ObjectBody, ObjectDocument, ObjectHeader, ObjectId,
    ObjectMetadata, ObjectOpener, OpenedObject, Recipient, RecipientKey, SealedRecord,
    ServiceObjectDelivery,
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
    OperationRecord, PublishedDirectory, RegisteredService, Request, Response, ServerChallenge,
    ServerConnection, Welcome, read_frame, write_frame,
};
pub use resource::{
    ChangeOutcome, ChangeRequest, ResourceEvent, ResourceProvider, ResourceRecordState,
    ResourceRevision, ResourceSchema, ResourceSnapshot, ResourceStore, WatchResult,
};
pub use session::{RevocationEpoch, Session, SessionAuthority, SessionId};
pub use state::StateFile;
pub use stream::{
    MAX_STREAM_FRAME_BYTES, MAX_STREAM_TICKET_LIFETIME_SECS, ServiceDeliveryClass,
    ServiceStreamMode, ServiceTicket, StreamChallenge, StreamFrame, VerifiedServiceTicket,
    service_resource_id,
};
pub use transfer::{
    MAX_TRANSFER_TICKET_LIFETIME_SECS, ObjectStore, ObjectSummary, OutboundObject,
    TicketReplayCache, TransferPurpose, TransferTicket, VerifiedTicket,
};
