// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Ephemeral blob tickets authorized by attenuated pq-ucan capabilities.

use alloc::vec::Vec;
use net_auth::capability::BLOB_ROOT_HASH_LEN;
use net_auth::{
    AuthError, Capability, Delegation, InvocationBinding, Lease, TimeConfidence, TokenId,
};
use net_crypto::SignatureKeyPair;
use net_crypto::hash::sha384;

use crate::error::BlobError;
use crate::merkle::Hash;

/// Ephemeral authorized blob-range ticket bound to a root hash and byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlobTicket {
    /// Invocation binding signed by the workload invoker.
    binding: InvocationBinding,
    /// Ticket identifier derived from the binding encoding.
    ticket_id: [u8; 16],
}

impl BlobTicket {
    /// Mints an ephemeral ticket for a `BlobRead` capability delegated by
    /// `leaf` to the invoker key.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::TicketUnauthorized`] when the capability is not a
    /// valid attenuated `BlobRead`, the invoker does not match, or signing fails.
    pub fn mint(
        leaf: &Delegation,
        invoker_key: &SignatureKeyPair,
        capability: Capability,
        session_binding: [u8; 48],
        lease: Lease,
    ) -> Result<Self, BlobError> {
        match &capability {
            Capability::BlobRead {
                root_hash,
                offset,
                length,
            } => validate_range(*root_hash, *offset, *length)?,
            _ => {
                return Err(BlobError::TicketUnauthorized(
                    "ticket capability must be blob/read",
                ));
            }
        }
        let binding =
            InvocationBinding::sign(leaf, invoker_key, capability, session_binding, lease)
                .map_err(|error| map_auth_error(&error))?;
        Ok(Self {
            ticket_id: ticket_id_for(&binding)?,
            binding,
        })
    }

    /// Returns the root hash bound to this ticket.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::TicketUnauthorized`] if the binding is malformed.
    pub fn root_hash(&self) -> Result<Hash, BlobError> {
        blob_capability(&self.binding).map(|(root, _, _)| root)
    }

    /// Returns the `(offset, length)` range bound to this ticket.
    ///
    /// # Errors
    ///
    /// Returns [`BlobError::TicketUnauthorized`] if the binding is malformed.
    pub fn range(&self) -> Result<(u64, Option<u64>), BlobError> {
        blob_capability(&self.binding).map(|(_, offset, length)| (offset, length))
    }

    /// Returns the ticket identifier.
    #[must_use]
    pub const fn ticket_id(&self) -> &[u8; 16] {
        &self.ticket_id
    }

    /// Returns the referenced leaf token ID.
    #[must_use]
    pub const fn token_id(&self) -> TokenId {
        self.binding.token_id()
    }

    /// Verifies the ticket against the leaf delegation, session binding, and
    /// checks that a requested root hash and byte range are covered by the
    /// ticket capability.
    ///
    /// # Errors
    ///
    /// Returns authorization, range, or time-confidence errors.
    pub fn verify(
        &self,
        leaf: &Delegation,
        expected_root: &Hash,
        requested_offset: u64,
        requested_length: u64,
        session_binding: &[u8; 48],
        time: &TimeConfidence,
    ) -> Result<(), BlobError> {
        self.binding
            .verify(leaf, session_binding, time)
            .map_err(|error| map_auth_error(&error))?;
        let (root, offset, length) = blob_capability(&self.binding)?;
        if &root != expected_root {
            return Err(BlobError::TicketUnauthorized("root hash mismatch"));
        }
        let requested_end = requested_offset
            .checked_add(requested_length)
            .ok_or(BlobError::TicketRangeDenied)?;
        let ticket_end = match length {
            Some(len) => offset
                .checked_add(len)
                .ok_or(BlobError::TicketRangeDenied)?,
            None => u64::MAX,
        };
        if requested_offset < offset || requested_end > ticket_end {
            return Err(BlobError::TicketRangeDenied);
        }
        Ok(())
    }

    /// Encodes the ticket binding canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors if the binding cannot be encoded.
    pub fn encode(&self) -> Result<Vec<u8>, BlobError> {
        self.binding
            .encode()
            .map_err(|error| map_auth_error(&error))
    }

    /// Decodes a ticket from a binding encoding.
    ///
    /// # Errors
    ///
    /// Returns encoding or capability errors.
    pub fn decode(bytes: &[u8]) -> Result<Self, BlobError> {
        let binding = InvocationBinding::decode(bytes).map_err(|error| map_auth_error(&error))?;
        let (root, offset, length) = blob_capability(&binding)?;
        validate_range(root, offset, length)?;
        Ok(Self {
            ticket_id: ticket_id_for(&binding)?,
            binding,
        })
    }
}

/// Extracts and validates a `BlobRead` capability from a binding.
const fn blob_capability(
    binding: &InvocationBinding,
) -> Result<(Hash, u64, Option<u64>), BlobError> {
    match binding.capability() {
        Capability::BlobRead {
            root_hash,
            offset,
            length,
        } => Ok((*root_hash, *offset, *length)),
        _ => Err(BlobError::TicketUnauthorized(
            "binding capability is not blob/read",
        )),
    }
}

/// Validates root length and byte range fields.
const fn validate_range(
    root_hash: Hash,
    offset: u64,
    length: Option<u64>,
) -> Result<(), BlobError> {
    if root_hash.len() != BLOB_ROOT_HASH_LEN {
        return Err(BlobError::TicketUnauthorized("invalid root hash length"));
    }
    if let Some(len) = length
        && (len == 0 || offset.checked_add(len).is_none())
    {
        return Err(BlobError::TicketUnauthorized("invalid ticket byte range"));
    }
    Ok(())
}

/// Derives the 16-byte ticket identifier from the binding encoding.
fn ticket_id_for(binding: &InvocationBinding) -> Result<[u8; 16], BlobError> {
    let encoded = binding.encode().map_err(|error| map_auth_error(&error))?;
    let digest = sha384(&encoded).map_err(|_| BlobError::Backend("ticket hash failed"))?;
    digest
        .get(..16)
        .ok_or(BlobError::Backend("ticket digest too short"))?
        .try_into()
        .map_err(|_| BlobError::Backend("ticket digest too short"))
}

/// Maps auth failures into ticket authorization errors without leaking secrets.
const fn map_auth_error(error: &AuthError) -> BlobError {
    match error {
        AuthError::InvalidSignature => BlobError::TicketUnauthorized("invalid ticket signature"),
        AuthError::TokenExpired
        | AuthError::TokenNotYetValid
        | AuthError::InsufficientTimeConfidence => {
            BlobError::TicketUnauthorized("ticket lease invalid at supplied time")
        }
        AuthError::CapabilityExpansion(_) => {
            BlobError::TicketUnauthorized("capability expands parent grant")
        }
        AuthError::LeaseExpansion => BlobError::TicketUnauthorized("ticket lease expansion"),
        _ => BlobError::TicketUnauthorized("ticket verification failed"),
    }
}
