// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-auth`: pq-ucan capability chains, leases, revocation epochs, and
//! `did:key` principals for quantlinks.
//!
//! Capabilities are signed ML-DSA-87 delegation tokens linked by token IDs.
//! Verification is deterministic and monotonic: every hop must attenuate the
//! parent capability set and lease, chains are depth-limited, leases are
//! evaluated against an injected [`TimeConfidence`] estimate, and revoked token
//! IDs are rejected using signed monotonic revocation-epoch bundles.
//!
//! # Examples
//!
//! ```
//! use net_auth::{Capability, Delegation, DidKey, Lease, TimeConfidence};
//! use net_crypto::identity::generate_identity;
//!
//! # fn main() -> Result<(), Box<dyn std::error::Error>> {
//! let owner = generate_identity()?;
//! let delegate = generate_identity()?;
//! let owner_did = DidKey::from_verifying_key(owner.public_key().clone());
//! let delegate_did = DidKey::from_verifying_key(delegate.public_key().clone());
//! let lease = Lease::new(Some(100), 200)?;
//! let token = Delegation::issue(
//!     &owner,
//!     delegate_did,
//!     owner_did,
//!     vec![Capability::MsgSend { room: "lobby".into() }],
//!     lease,
//!     None,
//! )?;
//! token.verify_signature()?;
//! # Ok(())
//! # }
//! ```

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::multiple_crate_versions,
    reason = "items are grouped by API role for readability; safety lints remain enabled"
)]

extern crate alloc;

pub mod capability;
pub mod codec;
pub mod did;
pub mod error;
pub mod grant;
pub mod revocation;
pub mod time;
pub mod token;
pub mod verify;

pub use capability::{BLOB_ROOT_HASH_LEN, Capability, verify_attenuation};
pub use did::DidKey;
pub use error::AuthError;
pub use grant::{
    CarriageMode, E0_GRANT_HANDLE_LEN, E0_GRANT_MAC_LEN, E0Grant, EnvelopeClass,
    decode_e1_session_chain, encode_e1_session_chain, per_message_chain_allowed, validate_carriage,
};
pub use revocation::{MAX_REVOCATION_BUNDLE_AGE_SECS, RevocationBundle, RevocationState};
pub use time::{Lease, TimeConfidence};
pub use token::{
    Delegation, INVOCATION_NONCE_LEN, InvocationBinding, MAX_CHAIN_LEN, TOKEN_ID_LEN, TokenId,
    session_chain_digest,
};
pub use verify::{VerifiedChain, mint_session_admin_token, verify_chain, verify_chain_owned};

#[cfg(kani)]
mod kani_proofs {
    include!("../kani/attenuation.rs");
}
