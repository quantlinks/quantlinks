// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Owner-signed approval of telemetry consent. The node issues a one-use
//! challenge and fixes its lifetime; the owner signs that challenge together
//! with the exact scope and duration being approved.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::AccessError;
use crate::key::{KeyPair, PublicKey, SignatureBytes, verify_signature};

const CONSENT_DOMAIN: &[u8] = b"quantlinks.telemetry.approval.v1\0";
const MAX_APPROVAL_BYTES: usize = 8 * 1024;
const MAX_FIELDS: usize = 32;
const MAX_TEXT: usize = 128;

/// The action an approval authorizes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApprovalPurpose {
    /// Grant telemetry consent.
    #[default]
    Grant,
    /// Set or replace the passphrase that can approve consent.
    Enroll,
}

/// What the owner approves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelemetryApproval {
    /// One-use challenge issued by the node that will apply the approval.
    pub challenge: String,
    /// Action being approved.
    #[serde(default)]
    pub purpose: ApprovalPurpose,
    /// Allow private operator export.
    pub private_export: bool,
    /// Allow public dataset publication.
    pub public_publish: bool,
    /// Public-safe field names.
    pub public_fields: BTreeSet<String>,
    /// How long consent lasts, counted by the node from the grant.
    pub duration_secs: u64,
}

impl TelemetryApproval {
    /// Checks bounds and that the approval enables something.
    pub fn validate(&self) -> Result<(), AccessError> {
        let bounded = |text: &str| {
            !text.is_empty()
                && text.len() <= MAX_TEXT
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-')
        };
        if !bounded(&self.challenge) {
            return Err(AccessError::Invalid("approval challenge is invalid".into()));
        }
        if self.public_fields.len() > MAX_FIELDS
            || !self.public_fields.iter().all(|field| bounded(field))
        {
            return Err(AccessError::Invalid("approval fields are invalid".into()));
        }
        if self.purpose == ApprovalPurpose::Enroll {
            if self.private_export
                || self.public_publish
                || !self.public_fields.is_empty()
                || self.duration_secs != 0
            {
                return Err(AccessError::Invalid(
                    "an enrollment approval carries no consent".into(),
                ));
            }
            return Ok(());
        }
        if !self.private_export && !self.public_publish {
            return Err(AccessError::Invalid(
                "approval must enable private export or public publication".into(),
            ));
        }
        if self.public_publish && self.public_fields.is_empty() {
            return Err(AccessError::Invalid(
                "public publication needs at least one field".into(),
            ));
        }
        if self.duration_secs == 0 {
            return Err(AccessError::Invalid("approval duration is zero".into()));
        }
        Ok(())
    }
}

/// A [`TelemetryApproval`] with the owner's signature over its exact bytes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedTelemetryApproval {
    /// Compact JSON [`TelemetryApproval`].
    #[serde(with = "crate::wire::bytes")]
    pub body: Vec<u8>,
    /// Owner signature.
    #[serde(with = "crate::wire::bytes")]
    pub signature: Vec<u8>,
}

fn signed_bytes(body: &[u8]) -> Vec<u8> {
    [CONSENT_DOMAIN, body].concat()
}

impl SignedTelemetryApproval {
    /// Signs an approval.
    pub fn create(owner: &KeyPair, approval: &TelemetryApproval) -> Result<Self, AccessError> {
        approval.validate()?;
        let body = serde_json::to_vec(approval)?;
        Ok(Self {
            signature: owner.sign(&signed_bytes(&body))?.as_bytes().to_vec(),
            body,
        })
    }

    /// Verifies the owner's signature and returns the approval.
    pub fn verify(&self, owner: &PublicKey) -> Result<TelemetryApproval, AccessError> {
        if self.body.len() > MAX_APPROVAL_BYTES {
            return Err(AccessError::Invalid("approval is too large".into()));
        }
        verify_signature(
            owner,
            &signed_bytes(&self.body),
            &SignatureBytes::from_bytes(self.signature.clone()),
        )?;
        let approval: TelemetryApproval = crate::wire::decode_canonical(&self.body)?;
        approval.validate()?;
        Ok(approval)
    }
}
