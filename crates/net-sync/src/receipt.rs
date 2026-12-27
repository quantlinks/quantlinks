// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Delivery receipt state without a presence requirement.

use alloc::collections::BTreeMap;
use alloc::string::String;

use net_auth::DidKey;
use net_crypto::{Signature, SignatureKeyPair, sign, verify};

use crate::error::SyncError;
use crate::wire::{SyncReader, put_bytes, put_str, put_u64};

/// Domain separator for signed delivery receipts.
const RECEIPT_DOMAIN: &[u8] = b"quantlinks.sync.receipt.v1";

/// Signed delivery receipt acknowledging a sequence in a room document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryReceipt {
    /// Room identifier.
    pub room_id: String,
    /// Document identifier.
    pub document_id: String,
    /// Recipient principal.
    pub recipient: DidKey,
    /// Highest delivered log sequence acknowledged.
    pub delivered_seq: u64,
    /// ML-DSA-87 signature over the receipt payload.
    pub signature: Vec<u8>,
}

impl DeliveryReceipt {
    /// Signs a delivery receipt as the recipient.
    ///
    /// # Errors
    ///
    /// Returns signing or encoding errors.
    pub fn sign(
        room_id: &str,
        document_id: &str,
        recipient_key: &SignatureKeyPair,
        delivered_seq: u64,
    ) -> Result<Self, SyncError> {
        if room_id.is_empty() || document_id.is_empty() {
            return Err(SyncError::InvalidConfig(
                "receipt room and document must be non-empty",
            ));
        }
        let recipient = DidKey::from_verifying_key(recipient_key.public_key().clone());
        let payload = receipt_payload(room_id, document_id, &recipient, delivered_seq)?;
        let signature = sign(recipient_key.secret_key(), &payload)
            .map_err(|_| SyncError::CrdtBackend("receipt signing failed"))?;
        Ok(Self {
            room_id: String::from(room_id),
            document_id: String::from(document_id),
            recipient,
            delivered_seq,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies the recipient signature.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::SignatureInvalid`] or encoding errors.
    pub fn verify_signature(&self) -> Result<(), SyncError> {
        let payload = receipt_payload(
            &self.room_id,
            &self.document_id,
            &self.recipient,
            self.delivered_seq,
        )?;
        let signature =
            Signature::from_bytes(&self.signature).map_err(|_| SyncError::SignatureInvalid)?;
        verify(self.recipient.verifying_key(), &payload, &signature)
            .map_err(|_| SyncError::SignatureInvalid)
    }

    /// Encodes a receipt canonically.
    ///
    /// # Errors
    ///
    /// Returns encoding errors when fields exceed limits.
    pub fn encode(&self) -> Result<Vec<u8>, SyncError> {
        let mut out = Vec::new();
        put_str(&mut out, &self.room_id)?;
        put_str(&mut out, &self.document_id)?;
        put_str(&mut out, &self.recipient.to_did_string())?;
        put_u64(&mut out, self.delivered_seq);
        put_bytes(&mut out, &self.signature)?;
        Ok(out)
    }

    /// Decodes a receipt strictly.
    ///
    /// # Errors
    ///
    /// Returns [`SyncError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, SyncError> {
        let mut reader = SyncReader::new(bytes);
        let room_id = reader.string()?;
        let document_id = reader.string()?;
        let recipient_text = reader.string()?;
        let recipient = DidKey::parse(&recipient_text)
            .map_err(|_| SyncError::InvalidEncoding("invalid receipt recipient did"))?;
        let delivered_seq = reader.u64()?;
        let signature = reader.bytes()?;
        reader.finish()?;
        Ok(Self {
            room_id,
            document_id,
            recipient,
            delivered_seq,
            signature,
        })
    }
}

/// Builds the domain-separated receipt payload.
fn receipt_payload(
    room_id: &str,
    document_id: &str,
    recipient: &DidKey,
    delivered_seq: u64,
) -> Result<Vec<u8>, SyncError> {
    let mut payload = Vec::new();
    payload.extend_from_slice(RECEIPT_DOMAIN);
    put_str(&mut payload, room_id)?;
    put_str(&mut payload, document_id)?;
    put_str(&mut payload, &recipient.to_did_string())?;
    put_u64(&mut payload, delivered_seq);
    Ok(payload)
}

/// Tracks monotonic per-recipient delivery acknowledgement without presence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ReceiptState {
    /// Highest acknowledged sequence keyed by `(room_id, document_id, recipient_did)`.
    delivered: BTreeMap<(String, String, String), u64>,
}

impl ReceiptState {
    /// Creates empty receipt state.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Verifies and records a receipt, rejecting non-monotonic replays.
    ///
    /// # Errors
    ///
    /// Returns signature or monotonicity errors.
    pub fn record(&mut self, receipt: &DeliveryReceipt) -> Result<bool, SyncError> {
        receipt.verify_signature()?;
        self.record_verified(receipt)
    }

    /// Records a receipt whose signature was already verified or authenticated
    /// by a persistence checkpoint, rejecting non-monotonic replays.
    ///
    /// # Errors
    ///
    /// Returns monotonicity errors.
    pub(crate) fn record_verified(&mut self, receipt: &DeliveryReceipt) -> Result<bool, SyncError> {
        let key = (
            receipt.room_id.clone(),
            receipt.document_id.clone(),
            receipt.recipient.to_did_string(),
        );
        if let Some(previous) = self.delivered.get(&key)
            && receipt.delivered_seq <= *previous
        {
            return Err(SyncError::ReceiptInvalid("non-monotonic delivery receipt"));
        }
        let _previous = self.delivered.insert(key, receipt.delivered_seq);
        Ok(true)
    }

    /// Returns the highest delivered sequence for a recipient/document.
    #[must_use]
    pub fn delivered_seq(
        &self,
        room_id: &str,
        document_id: &str,
        recipient: &DidKey,
    ) -> Option<u64> {
        self.delivered
            .get(&(
                String::from(room_id),
                String::from(document_id),
                recipient.to_did_string(),
            ))
            .copied()
    }
}
