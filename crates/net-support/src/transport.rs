// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Signed support-inbox wire messages and bundle submissions.
//!
//! Invites and one-bundle grants are signed by their issuer identity so a
//! sender can verify the named recipient and expiry before encrypting a
//! bundle, and an inbox can reject altered grants or packages whose digest and
//! size no longer match the signed grant.

#![allow(
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::too_many_lines,
    clippy::too_many_arguments,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::as_conversions,
    clippy::cast_possible_truncation,
    clippy::needless_pass_by_value,
    clippy::shadow_unrelated,
    reason = "support transport codecs use explicit bounded wire offsets and canonical signing transcripts"
)]

use alloc::vec::Vec;
use core::fmt;

use net_crypto::provider::{Signature, SignatureKeyPair, VerifyingKey};
use net_crypto::{sign, verify};

use crate::package::{MAX_SUPPORT_PACKAGE_BYTES, SupportCryptoError, support_package_digest};
use crate::{SupportBundleGrant, SupportId, SupportInvite};

/// Current support transport message version.
pub const SUPPORT_TRANSPORT_VERSION: u8 = 1;
/// Maximum encoded support transport message bytes.
pub const MAX_SUPPORT_TRANSPORT_BYTES: usize = MAX_SUPPORT_PACKAGE_BYTES + 2_048;

const TRANSPORT_MAGIC: &[u8; 4] = b"QLSM";
const INVITE_SIGN_DOMAIN: &[u8] = b"quantlinks.support.invite.v1";
const GRANT_SIGN_DOMAIN: &[u8] = b"quantlinks.support.grant.v1";
const KIND_INVITE: u8 = 1;
const KIND_SUBMISSION: u8 = 2;

/// Support transport validation, signature, or codec error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportTransportError {
    /// Wire bytes were truncated, malformed, or had trailing data.
    InvalidEncoding(&'static str),
    /// Message bounds were exceeded.
    LimitExceeded(&'static str),
    /// Cryptographic operation failed.
    Crypto,
    /// Signature verification failed.
    AuthenticationFailed,
    /// Invite, grant, or package policy failed.
    Policy(&'static str),
}

impl fmt::Display for SupportTransportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => {
                write!(formatter, "invalid support transport encoding: {reason}")
            }
            Self::LimitExceeded(field) => {
                write!(formatter, "support transport {field} exceeds limit")
            }
            Self::Crypto => write!(
                formatter,
                "support transport cryptographic operation failed"
            ),
            Self::AuthenticationFailed => write!(formatter, "support transport signature failed"),
            Self::Policy(reason) => write!(formatter, "support transport rejected: {reason}"),
        }
    }
}

impl core::error::Error for SupportTransportError {}

impl From<SupportCryptoError> for SupportTransportError {
    fn from(error: SupportCryptoError) -> Self {
        match error {
            SupportCryptoError::InvalidEncoding(reason) => Self::InvalidEncoding(reason),
            SupportCryptoError::LimitExceeded(field) => Self::LimitExceeded(field),
            SupportCryptoError::Crypto => Self::Crypto,
            SupportCryptoError::AuthenticationFailed => Self::AuthenticationFailed,
            SupportCryptoError::Policy(reason) => Self::Policy(reason),
        }
    }
}

/// Invite signed by the inbox owner identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedSupportInvite {
    /// Unsigned invite fields.
    pub invite: SupportInvite,
    /// ML-DSA-87 issuer identity public key.
    pub signer_identity_key: Vec<u8>,
    /// ML-DSA-87 signature over canonical invite fields.
    pub signature: Vec<u8>,
}

impl SignedSupportInvite {
    /// Signs an invite with the inbox owner identity.
    pub fn create(
        invite: SupportInvite,
        owner_identity: &SignatureKeyPair,
    ) -> Result<Self, SupportTransportError> {
        let signer_identity_key = owner_identity.public_key().as_bytes().to_vec();
        let unsigned = invite_unsigned_bytes(&invite);
        let mut message = Vec::from(INVITE_SIGN_DOMAIN);
        message.extend_from_slice(&unsigned);
        let signature = sign(owner_identity.secret_key(), &message)
            .map_err(|_| SupportTransportError::Crypto)?;
        Ok(Self {
            invite,
            signer_identity_key,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies the signature and checks inbox/recipient/expiry policy.
    pub fn verify(
        &self,
        expected_inbox: SupportId,
        expected_recipient: SupportId,
        now_ms: u64,
    ) -> Result<(), SupportTransportError> {
        let verifying = VerifyingKey::from_bytes(&self.signer_identity_key)
            .map_err(|_| SupportTransportError::InvalidEncoding("signer identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SupportTransportError::InvalidEncoding("invite signature"))?;
        let mut message = Vec::from(INVITE_SIGN_DOMAIN);
        message.extend_from_slice(&invite_unsigned_bytes(&self.invite));
        verify(&verifying, &message, &signature)
            .map_err(|_| SupportTransportError::AuthenticationFailed)?;
        if self.invite.revoked || self.invite.used {
            return Err(SupportTransportError::Policy("invite is no longer active"));
        }
        if now_ms >= self.invite.expires_at_ms {
            return Err(SupportTransportError::Policy("invite expired"));
        }
        if self.invite.inbox != expected_inbox {
            return Err(SupportTransportError::Policy("invite inbox mismatch"));
        }
        if self.invite.recipient != expected_recipient {
            return Err(SupportTransportError::Policy("invite recipient mismatch"));
        }
        Ok(())
    }
}

/// One-bundle grant signed by the sender identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedSupportGrant {
    /// Unsigned grant fields.
    pub grant: SupportBundleGrant,
    /// ML-DSA-87 sender identity public key.
    pub signer_identity_key: Vec<u8>,
    /// ML-DSA-87 signature over canonical grant fields.
    pub signature: Vec<u8>,
}

impl SignedSupportGrant {
    /// Signs a grant with the sender identity.
    pub fn create(
        grant: SupportBundleGrant,
        sender_identity: &SignatureKeyPair,
    ) -> Result<Self, SupportTransportError> {
        let signer_identity_key = sender_identity.public_key().as_bytes().to_vec();
        let unsigned = grant_unsigned_bytes(&grant);
        let mut message = Vec::from(GRANT_SIGN_DOMAIN);
        message.extend_from_slice(&unsigned);
        let signature = sign(sender_identity.secret_key(), &message)
            .map_err(|_| SupportTransportError::Crypto)?;
        Ok(Self {
            grant,
            signer_identity_key,
            signature: signature.as_bytes().to_vec(),
        })
    }

    /// Verifies the signature, expiry, and revocation latch.
    pub fn verify(&self, now_ms: u64) -> Result<SupportBundleGrant, SupportTransportError> {
        let verifying = VerifyingKey::from_bytes(&self.signer_identity_key)
            .map_err(|_| SupportTransportError::InvalidEncoding("signer identity key"))?;
        let signature = Signature::from_bytes(&self.signature)
            .map_err(|_| SupportTransportError::InvalidEncoding("grant signature"))?;
        let mut message = Vec::from(GRANT_SIGN_DOMAIN);
        message.extend_from_slice(&grant_unsigned_bytes(&self.grant));
        verify(&verifying, &message, &signature)
            .map_err(|_| SupportTransportError::AuthenticationFailed)?;
        if self.grant.revoked {
            return Err(SupportTransportError::Policy("grant revoked"));
        }
        if now_ms >= self.grant.expires_at_ms {
            return Err(SupportTransportError::Policy("grant expired"));
        }
        if SupportId::from_identity_public_key(&self.signer_identity_key) != self.grant.sender {
            return Err(SupportTransportError::Policy("grant sender mismatch"));
        }
        Ok(self.grant.clone())
    }
}

/// Signed bundle submission: invite id, signed grant, and opaque package bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupportSubmission {
    /// Invite consumed by this submission.
    pub invite_id: SupportId,
    /// Signed one-bundle grant.
    pub grant: SignedSupportGrant,
    /// Encoded encrypted support package bytes.
    pub package: Vec<u8>,
}

impl SupportSubmission {
    /// Binds a package to a grant digest/size and signs the grant.
    pub fn create(
        invite_id: SupportId,
        grant: SupportBundleGrant,
        package: Vec<u8>,
        sender_identity: &SignatureKeyPair,
    ) -> Result<Self, SupportTransportError> {
        if package.len() > MAX_SUPPORT_PACKAGE_BYTES {
            return Err(SupportTransportError::LimitExceeded("package"));
        }
        let digest = support_package_digest(&package)?;
        if grant.package_digest != digest {
            return Err(SupportTransportError::Policy(
                "grant package digest mismatch",
            ));
        }
        if grant.package_size != package.len() as u64 {
            return Err(SupportTransportError::Policy("grant package size mismatch"));
        }
        let signed = SignedSupportGrant::create(grant, sender_identity)?;
        Ok(Self {
            invite_id,
            grant: signed,
            package,
        })
    }

    /// Verifies the signed grant, package digest/size binding, sender
    /// signature, and manifest identity fields.
    pub fn verify(&self, now_ms: u64) -> Result<SupportBundleGrant, SupportTransportError> {
        let grant = self.grant.verify(now_ms)?;
        let digest = support_package_digest(&self.package)?;
        if digest != grant.package_digest {
            return Err(SupportTransportError::Policy("package digest mismatch"));
        }
        if self.package.len() as u64 != grant.package_size {
            return Err(SupportTransportError::Policy("package size mismatch"));
        }
        let package = crate::package::SupportPackage::decode(&self.package)?;
        package.verify_signature()?;
        if package.manifest.inbox != grant.inbox
            || package.manifest.recipient != grant.recipient
            || package.manifest.sender != grant.sender
            || package.manifest.bundle_id != grant.bundle_id
        {
            return Err(SupportTransportError::Policy(
                "package manifest does not match grant",
            ));
        }
        if package.manifest.sender_identity_key != self.grant.signer_identity_key {
            return Err(SupportTransportError::Policy(
                "package sender identity does not match grant signer",
            ));
        }
        if now_ms >= package.manifest.expires_at_ms {
            return Err(SupportTransportError::Policy("package expired"));
        }
        Ok(grant)
    }
}

/// Top-level support inbox wire message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SupportTransportMessage {
    /// Signed invite advertisement.
    Invite(SignedSupportInvite),
    /// Signed bundle submission.
    Submission(SupportSubmission),
}

impl SupportTransportMessage {
    /// Encodes the transport message canonically.
    pub fn encode(&self) -> Result<Vec<u8>, SupportTransportError> {
        let mut out = Vec::new();
        out.extend_from_slice(TRANSPORT_MAGIC);
        out.push(SUPPORT_TRANSPORT_VERSION);
        match self {
            Self::Invite(invite) => {
                out.push(KIND_INVITE);
                encode_invite(&mut out, invite)?;
            }
            Self::Submission(submission) => {
                out.push(KIND_SUBMISSION);
                encode_submission(&mut out, submission)?;
            }
        }
        if out.len() > MAX_SUPPORT_TRANSPORT_BYTES {
            return Err(SupportTransportError::LimitExceeded("message"));
        }
        Ok(out)
    }

    /// Decodes a transport message strictly.
    pub fn decode(bytes: &[u8]) -> Result<Self, SupportTransportError> {
        if bytes.len() > MAX_SUPPORT_TRANSPORT_BYTES {
            return Err(SupportTransportError::LimitExceeded("message"));
        }
        let mut cursor = Cursor::new(bytes);
        if cursor.read_exact(4)? != TRANSPORT_MAGIC {
            return Err(SupportTransportError::InvalidEncoding(
                "bad transport magic",
            ));
        }
        if cursor.read_u8()? != SUPPORT_TRANSPORT_VERSION {
            return Err(SupportTransportError::InvalidEncoding(
                "unsupported transport version",
            ));
        }
        let kind = cursor.read_u8()?;
        let message = match kind {
            KIND_INVITE => Self::Invite(decode_invite(&mut cursor)?),
            KIND_SUBMISSION => Self::Submission(decode_submission(&mut cursor)?),
            _ => {
                return Err(SupportTransportError::InvalidEncoding(
                    "unknown transport kind",
                ));
            }
        };
        if !cursor.is_empty() {
            return Err(SupportTransportError::InvalidEncoding(
                "trailing transport bytes",
            ));
        }
        Ok(message)
    }
}

fn invite_unsigned_bytes(invite: &SupportInvite) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(SUPPORT_TRANSPORT_VERSION);
    out.extend_from_slice(invite.id.as_bytes());
    out.extend_from_slice(invite.inbox.as_bytes());
    out.extend_from_slice(invite.recipient.as_bytes());
    out.extend_from_slice(&invite.verification_code.to_be_bytes());
    out.extend_from_slice(&invite.expires_at_ms.to_be_bytes());
    out.push(u8::from(invite.revoked));
    out.push(u8::from(invite.used));
    out
}

fn grant_unsigned_bytes(grant: &SupportBundleGrant) -> Vec<u8> {
    let mut out = Vec::new();
    out.push(SUPPORT_TRANSPORT_VERSION);
    out.extend_from_slice(grant.id.as_bytes());
    out.extend_from_slice(grant.bundle_id.as_bytes());
    out.extend_from_slice(grant.inbox.as_bytes());
    out.extend_from_slice(grant.recipient.as_bytes());
    out.extend_from_slice(grant.sender.as_bytes());
    out.extend_from_slice(&grant.package_digest);
    out.extend_from_slice(&grant.package_size.to_be_bytes());
    out.extend_from_slice(&grant.expires_at_ms.to_be_bytes());
    out.push(u8::from(grant.one_time));
    out.push(u8::from(grant.revoked));
    out
}

fn encode_invite(
    out: &mut Vec<u8>,
    invite: &SignedSupportInvite,
) -> Result<(), SupportTransportError> {
    out.extend_from_slice(
        invite_unsigned_bytes(&invite.invite)
            .get(1..)
            .unwrap_or(&[]),
    );
    write_bytes_u16(out, &invite.signer_identity_key)?;
    write_bytes_u16(out, &invite.signature)?;
    Ok(())
}

fn decode_invite(cursor: &mut Cursor<'_>) -> Result<SignedSupportInvite, SupportTransportError> {
    let id = SupportId::from_bytes(cursor.read_array::<16>()?);
    let inbox = SupportId::from_bytes(cursor.read_array::<16>()?);
    let recipient = SupportId::from_bytes(cursor.read_array::<16>()?);
    let verification_code = u32::from_be_bytes(cursor.read_array::<4>()?);
    let expires_at_ms = u64::from_be_bytes(cursor.read_array::<8>()?);
    let revoked = read_bool(cursor)?;
    let used = read_bool(cursor)?;
    let signer_identity_key = cursor.read_bytes_u16()?.to_vec();
    let signature = cursor.read_bytes_u16()?.to_vec();
    Ok(SignedSupportInvite {
        invite: SupportInvite {
            id,
            inbox,
            recipient,
            verification_code,
            expires_at_ms,
            revoked,
            used,
        },
        signer_identity_key,
        signature,
    })
}

fn encode_submission(
    out: &mut Vec<u8>,
    submission: &SupportSubmission,
) -> Result<(), SupportTransportError> {
    out.extend_from_slice(submission.invite_id.as_bytes());
    out.extend_from_slice(
        grant_unsigned_bytes(&submission.grant.grant)
            .get(1..)
            .unwrap_or(&[]),
    );
    write_bytes_u16(out, &submission.grant.signer_identity_key)?;
    write_bytes_u16(out, &submission.grant.signature)?;
    write_bytes_u32(out, &submission.package)?;
    Ok(())
}

fn decode_submission(cursor: &mut Cursor<'_>) -> Result<SupportSubmission, SupportTransportError> {
    let invite_id = SupportId::from_bytes(cursor.read_array::<16>()?);
    let id = SupportId::from_bytes(cursor.read_array::<16>()?);
    let bundle_id = SupportId::from_bytes(cursor.read_array::<16>()?);
    let inbox = SupportId::from_bytes(cursor.read_array::<16>()?);
    let recipient = SupportId::from_bytes(cursor.read_array::<16>()?);
    let sender = SupportId::from_bytes(cursor.read_array::<16>()?);
    let package_digest = cursor.read_array::<48>()?;
    let package_size = u64::from_be_bytes(cursor.read_array::<8>()?);
    let expires_at_ms = u64::from_be_bytes(cursor.read_array::<8>()?);
    let one_time = read_bool(cursor)?;
    let revoked = read_bool(cursor)?;
    let signer_identity_key = cursor.read_bytes_u16()?.to_vec();
    let signature = cursor.read_bytes_u16()?.to_vec();
    let package = cursor.read_bytes_u32()?.to_vec();
    if package.len() > MAX_SUPPORT_PACKAGE_BYTES {
        return Err(SupportTransportError::LimitExceeded("package"));
    }
    Ok(SupportSubmission {
        invite_id,
        grant: SignedSupportGrant {
            grant: SupportBundleGrant {
                id,
                bundle_id,
                inbox,
                recipient,
                sender,
                package_digest,
                package_size,
                expires_at_ms,
                one_time,
                revoked,
            },
            signer_identity_key,
            signature,
        },
        package,
    })
}

fn read_bool(cursor: &mut Cursor<'_>) -> Result<bool, SupportTransportError> {
    match cursor.read_u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(SupportTransportError::InvalidEncoding("invalid boolean")),
    }
}

fn write_bytes_u16(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), SupportTransportError> {
    let len =
        u16::try_from(bytes.len()).map_err(|_| SupportTransportError::LimitExceeded("field"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

fn write_bytes_u32(out: &mut Vec<u8>, bytes: &[u8]) -> Result<(), SupportTransportError> {
    let len =
        u32::try_from(bytes.len()).map_err(|_| SupportTransportError::LimitExceeded("field"))?;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(bytes);
    Ok(())
}

struct Cursor<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    const fn is_empty(&self) -> bool {
        self.offset == self.bytes.len()
    }

    fn read_u8(&mut self) -> Result<u8, SupportTransportError> {
        let value = *self
            .bytes
            .get(self.offset)
            .ok_or(SupportTransportError::InvalidEncoding("truncated field"))?;
        self.offset = self.offset.saturating_add(1);
        Ok(value)
    }

    fn read_array<const N: usize>(&mut self) -> Result<[u8; N], SupportTransportError> {
        let bytes = self.read_exact(N)?;
        bytes
            .try_into()
            .map_err(|_| SupportTransportError::InvalidEncoding("truncated array"))
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], SupportTransportError> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or(SupportTransportError::InvalidEncoding("length overflow"))?;
        let slice = self
            .bytes
            .get(self.offset..end)
            .ok_or(SupportTransportError::InvalidEncoding("truncated field"))?;
        self.offset = end;
        Ok(slice)
    }

    fn read_bytes_u16(&mut self) -> Result<&'a [u8], SupportTransportError> {
        let len = usize::from(u16::from_be_bytes(self.read_array::<2>()?));
        self.read_exact(len)
    }

    fn read_bytes_u32(&mut self) -> Result<&'a [u8], SupportTransportError> {
        let len = u32::from_be_bytes(self.read_array::<4>()?) as usize;
        self.read_exact(len)
    }
}

/// Seals a reviewed support bundle into a signed transport message.
///
/// This is the sender-side share flow building block: it verifies the invite,
/// encrypts the package to the recipient, binds the one-bundle grant to the
/// package digest/size, signs the submission, and encodes the wire message.
///
/// # Errors
///
/// Returns invite, crypto, policy, or encoding errors.
pub fn prepare_share_submission(
    signed_invite: &SignedSupportInvite,
    sender_identity: &SignatureKeyPair,
    sender: SupportId,
    bundle_id: SupportId,
    grant_id: SupportId,
    recipient_kem_public_key: &[u8],
    created_at_ms: u64,
    package_expires_at_ms: u64,
    grant_expires_at_ms: u64,
    now_ms: u64,
    plaintext: &[u8],
) -> Result<(SupportSubmission, Vec<u8>), SupportTransportError> {
    signed_invite.verify(
        signed_invite.invite.inbox,
        signed_invite.invite.recipient,
        now_ms,
    )?;
    if sender != SupportId::from_identity_public_key(sender_identity.public_key().as_bytes()) {
        return Err(SupportTransportError::Policy("sender identity mismatch"));
    }
    if recipient_kem_public_key.is_empty() {
        return Err(SupportTransportError::Policy(
            "recipient kem key is required",
        ));
    }
    if grant_expires_at_ms <= now_ms || grant_expires_at_ms > signed_invite.invite.expires_at_ms {
        return Err(SupportTransportError::Policy("grant expiry exceeds invite"));
    }
    let package = crate::package::SupportPackage::seal(
        sender_identity,
        bundle_id,
        signed_invite.invite.inbox,
        sender,
        signed_invite.invite.recipient,
        recipient_kem_public_key,
        created_at_ms,
        package_expires_at_ms,
        plaintext,
    )?;
    let package_bytes = package.encode()?;
    let digest = support_package_digest(&package_bytes)?;
    let grant = SupportBundleGrant {
        id: grant_id,
        bundle_id,
        inbox: signed_invite.invite.inbox,
        recipient: signed_invite.invite.recipient,
        sender,
        package_digest: digest,
        package_size: package_bytes.len() as u64,
        expires_at_ms: grant_expires_at_ms,
        one_time: true,
        revoked: false,
    };
    let submission = SupportSubmission::create(
        signed_invite.invite.id,
        grant,
        package_bytes,
        sender_identity,
    )?;
    let message = SupportTransportMessage::Submission(submission.clone()).encode()?;
    Ok((submission, message))
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::panic,
        clippy::arithmetic_side_effects,
        clippy::indexing_slicing,
        reason = "transport tests use fixed identities, identifiers, and bounded bundle fixtures"
    )]

    use net_crypto::identity_from_seed;
    use net_crypto::{AwsLcProvider, Provider};

    use super::*;
    use crate::SupportInbox;
    use crate::package::SupportPackage;

    fn id(byte: u8) -> SupportId {
        SupportId::from_bytes([byte; 16])
    }

    fn invite() -> SupportInvite {
        SupportInvite {
            id: id(10),
            inbox: id(11),
            recipient: id(12),
            verification_code: 654_321,
            expires_at_ms: 50_000,
            revoked: false,
            used: false,
        }
    }

    #[test]
    fn signed_invite_round_trips_and_checks_policy() {
        let owner = identity_from_seed(&[31_u8; 32]).unwrap();
        let signed = SignedSupportInvite::create(invite(), &owner).unwrap();
        let message = SupportTransportMessage::Invite(signed.clone());
        let encoded = message.encode().unwrap();
        let decoded = SupportTransportMessage::decode(&encoded).unwrap();
        assert_eq!(decoded, message);
        assert_eq!(signed.verify(id(11), id(12), 1_000), Ok(()));
        assert!(matches!(
            signed.verify(id(99), id(12), 1_000),
            Err(SupportTransportError::Policy("invite inbox mismatch"))
        ));
        assert!(matches!(
            signed.verify(id(11), id(99), 1_000),
            Err(SupportTransportError::Policy("invite recipient mismatch"))
        ));
        assert!(matches!(
            signed.verify(id(11), id(12), 50_000),
            Err(SupportTransportError::Policy("invite expired"))
        ));

        let mut tampered = signed;
        tampered.invite.verification_code ^= 1;
        assert_eq!(
            tampered.verify(id(11), id(12), 1_000),
            Err(SupportTransportError::AuthenticationFailed)
        );
        let used = SignedSupportInvite::create(
            SupportInvite {
                used: true,
                ..invite()
            },
            &owner,
        )
        .unwrap();
        assert!(matches!(
            used.verify(id(11), id(12), 1_000),
            Err(SupportTransportError::Policy("invite is no longer active"))
        ));
        assert!(SupportTransportMessage::decode(&encoded[..encoded.len() - 1]).is_err());
        let mut trailing = encoded;
        trailing.push(0);
        assert!(SupportTransportMessage::decode(&trailing).is_err());
    }

    #[test]
    fn signed_submission_verifies_and_admits_package() {
        let owner = identity_from_seed(&[32_u8; 32]).unwrap();
        let sender = identity_from_seed(&[33_u8; 32]).unwrap();
        let recipient_kem = AwsLcProvider::new()
            .kem_generate(&net_crypto::Suite::V1)
            .unwrap();
        let random_id = || SupportId::from_bytes(net_crypto::random_array::<16>().unwrap());
        let invite = SupportInvite {
            id: random_id(),
            inbox: random_id(),
            recipient: random_id(),
            verification_code: 654_321,
            expires_at_ms: 50_000,
            revoked: false,
            used: false,
        };
        let bundle_id = random_id();
        let sender_id = SupportId::from_identity_public_key(sender.public_key().as_bytes());
        let sender_signed_invite = SignedSupportInvite::create(invite.clone(), &owner).unwrap();
        sender_signed_invite
            .verify(invite.inbox, invite.recipient, 1_000)
            .unwrap();
        let package = SupportPackage::seal(
            &sender,
            bundle_id,
            invite.inbox,
            sender_id,
            invite.recipient,
            recipient_kem.public_key().as_bytes(),
            1_000,
            30_000,
            b"bundle bytes",
        )
        .unwrap();
        let package_bytes = package.encode().unwrap();
        let digest = support_package_digest(&package_bytes).unwrap();
        let signed_grant = SupportBundleGrant {
            id: random_id(),
            bundle_id,
            inbox: invite.inbox,
            recipient: invite.recipient,
            sender: sender_id,
            package_digest: digest,
            package_size: package_bytes.len() as u64,
            expires_at_ms: 40_000,
            one_time: true,
            revoked: false,
        };
        let submission = SupportSubmission::create(
            invite.id,
            signed_grant.clone(),
            package_bytes.clone(),
            &sender,
        )
        .unwrap();
        let message = SupportTransportMessage::Submission(submission.clone());
        let encoded = message.encode().unwrap();
        let decoded = SupportTransportMessage::decode(&encoded).unwrap();
        assert_eq!(decoded, message);
        let verified_grant = submission.verify(2_000).unwrap();
        assert_eq!(verified_grant.inbox, invite.inbox);

        let mut inbox = SupportInbox::new(invite.inbox, 1_000_000).unwrap();
        inbox
            .create_invite(
                invite.id,
                invite.recipient,
                invite.verification_code,
                invite.expires_at_ms,
                1_000,
            )
            .unwrap();
        let submitted_bundle_id = inbox
            .submit_bundle(invite.id, verified_grant, 2_000)
            .unwrap();
        assert_eq!(submitted_bundle_id, bundle_id);

        let mut tampered = submission;
        let last = tampered.package.len() - 1;
        tampered.package[last] ^= 0xff;
        assert!(matches!(
            tampered.verify(2_000),
            Err(SupportTransportError::Policy("package digest mismatch"))
        ));
        let mut bad_grant = signed_grant.clone();
        bad_grant.revoked = true;
        let bad_submission =
            SupportSubmission::create(invite.id, bad_grant, package_bytes.clone(), &sender)
                .unwrap();
        assert!(matches!(
            bad_submission.verify(2_000),
            Err(SupportTransportError::Policy("grant revoked"))
        ));
        let mut mismatch_grant = signed_grant;
        mismatch_grant.package_digest = [0; 48];
        assert!(matches!(
            SupportSubmission::create(invite.id, mismatch_grant, package_bytes, &sender),
            Err(SupportTransportError::Policy(
                "grant package digest mismatch"
            ))
        ));
    }

    #[test]
    fn rejects_unknown_kinds_and_bad_booleans() {
        let mut bytes = Vec::from(TRANSPORT_MAGIC);
        bytes.push(SUPPORT_TRANSPORT_VERSION);
        bytes.push(99);
        assert!(SupportTransportMessage::decode(&bytes).is_err());
        let invite = invite();
        let owner = identity_from_seed(&[34_u8; 32]).unwrap();
        let signed = SignedSupportInvite::create(invite, &owner).unwrap();
        let mut encoded = SupportTransportMessage::Invite(signed).encode().unwrap();
        // Magic(4)+version(1)+kind(1)+id(16)+inbox(16)+recipient(16)+code(4)+expires(8) = 66
        encoded[66] = 9;
        assert!(SupportTransportMessage::decode(&encoded).is_err());
    }
    #[test]
    fn sender_share_flow_seals_signs_and_encodes_submission() {
        let owner = identity_from_seed(&[34_u8; 32]).unwrap();
        let sender_identity = identity_from_seed(&[35_u8; 32]).unwrap();
        let recipient_kem = AwsLcProvider::new()
            .kem_generate(&net_crypto::Suite::V1)
            .unwrap();
        let random_id = || SupportId::from_bytes(net_crypto::random_array::<16>().unwrap());
        let signed_invite = SignedSupportInvite::create(
            SupportInvite {
                id: random_id(),
                inbox: random_id(),
                recipient: random_id(),
                verification_code: 111_222,
                expires_at_ms: 60_000,
                revoked: false,
                used: false,
            },
            &owner,
        )
        .unwrap();
        let sender = SupportId::from_identity_public_key(sender_identity.public_key().as_bytes());
        let bundle_id = random_id();
        let grant_id = random_id();
        let (submission, wire) = prepare_share_submission(
            &signed_invite,
            &sender_identity,
            sender,
            bundle_id,
            grant_id,
            recipient_kem.public_key().as_bytes(),
            1_000,
            40_000,
            30_000,
            2_000,
            b"reviewed redacted bundle bytes",
        )
        .unwrap();
        assert_eq!(submission.verify(2_000).unwrap().bundle_id, bundle_id);
        let decoded = SupportTransportMessage::decode(&wire).unwrap();
        assert_eq!(
            decoded,
            SupportTransportMessage::Submission(submission.clone())
        );
        assert!(submission.verify(2_000).is_ok());
        assert!(
            prepare_share_submission(
                &signed_invite,
                &sender_identity,
                sender,
                bundle_id,
                grant_id,
                &[],
                1_000,
                40_000,
                30_000,
                2_000,
                b"reviewed redacted bundle bytes",
            )
            .is_err()
        );
    }

    #[test]
    fn submission_verify_rejects_unsigned_or_mismatched_packages() {
        let sender = identity_from_seed(&[37_u8; 32]).unwrap();
        let recipient_kem = AwsLcProvider::new()
            .kem_generate(&net_crypto::Suite::V1)
            .unwrap();
        let sender_id = SupportId::from_identity_public_key(sender.public_key().as_bytes());
        let random_id = || SupportId::from_bytes(net_crypto::random_array::<16>().unwrap());
        let invite_id = random_id();
        let bundle_id = random_id();
        let inbox = random_id();
        let recipient = random_id();
        let package = SupportPackage::seal(
            &sender,
            bundle_id,
            inbox,
            sender_id,
            recipient,
            recipient_kem.public_key().as_bytes(),
            1_000,
            30_000,
            b"bundle bytes",
        )
        .unwrap();
        let package_bytes = package.encode().unwrap();
        let grant = SupportBundleGrant {
            id: random_id(),
            bundle_id,
            inbox,
            recipient,
            sender: sender_id,
            package_digest: support_package_digest(&package_bytes).unwrap(),
            package_size: package_bytes.len() as u64,
            expires_at_ms: 40_000,
            one_time: true,
            revoked: false,
        };
        let submission =
            SupportSubmission::create(invite_id, grant.clone(), package_bytes.clone(), &sender)
                .unwrap();
        submission.verify(2_000).unwrap();

        let mut mismatched = grant;
        mismatched.bundle_id = random_id();
        mismatched.package_digest = support_package_digest(&package_bytes).unwrap();
        let bad = SupportSubmission::create(invite_id, mismatched, package_bytes, &sender).unwrap();
        assert!(matches!(
            bad.verify(2_000),
            Err(SupportTransportError::Policy(
                "package manifest does not match grant"
            ))
        ));
        let mismatched_sender = SupportBundleGrant {
            sender: random_id(),
            ..submission.grant.grant
        };
        assert!(
            SupportSubmission::create(invite_id, mismatched_sender, submission.package, &sender)
                .unwrap()
                .verify(2_000)
                .is_err()
        );
    }
}
