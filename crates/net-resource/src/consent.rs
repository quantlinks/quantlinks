#![allow(
    clippy::redundant_pub_crate,
    clippy::shadow_reuse,
    reason = "consent helpers are module-private and reuse parameter names in short encoders"
)]
// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Offer descriptors and consent frames for user-approved transfers.

use alloc::string::String;
use alloc::vec::Vec;

use net_crypto::hash::sha384;

use super::{
    RESOURCE_ID_BYTES, RESOURCE_MAGIC, ResourceError, ResourceFrame, ResourceId, ResourceOffer,
    decode_id,
};

/// Maximum file name bytes in an offer descriptor.
pub const MAX_DESCRIPTOR_NAME_BYTES: usize = 255;
/// Maximum MIME type bytes in an offer descriptor.
pub const MAX_DESCRIPTOR_MIME_BYTES: usize = 128;
/// Maximum message identifier bytes in an offer descriptor.
pub const MAX_DESCRIPTOR_MESSAGE_BYTES: usize = 128;
/// Descriptor layout version.
const DESCRIPTOR_VERSION: u8 = 1;
/// Encoded offer length.
const OFFER_BYTES: usize = 78;
/// Encoded transfer reference length.
const REF_BYTES: usize = RESOURCE_ID_BYTES * 2;

/// Wire tag of a described offer.
pub(super) const TAG_DESCRIBED_OFFER: u8 = 6;
/// Wire tag of an acceptance.
pub(super) const TAG_ACCEPT: u8 = 7;
/// Wire tag of a refusal.
pub(super) const TAG_DECLINE: u8 = 8;
/// Wire tag of a cancellation.
pub(super) const TAG_CANCEL: u8 = 9;
/// Wire tag of a cancellation acknowledgement.
pub(super) const TAG_CANCEL_ACK: u8 = 10;
/// Wire tag of an offer receipt.
pub(super) const TAG_OFFER_RECEIVED: u8 = 11;

/// Identifies one transfer of one resource between two peers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TransferRef {
    /// Content-derived resource identifier.
    pub id: ResourceId,
    /// Per-transfer identifier chosen by the sender.
    pub transfer: ResourceId,
}

/// Why a resource is offered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TransferPurpose {
    /// Standalone file.
    #[default]
    File,
    /// Chat attachment.
    Attachment,
    /// Asynchronous voice note.
    VoiceNote,
    /// Asynchronous video note.
    VideoNote,
}

impl TransferPurpose {
    /// Returns the stable lowercase name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::Attachment => "attachment",
            Self::VoiceNote => "voice_note",
            Self::VideoNote => "video_note",
        }
    }

    /// Parses a stable lowercase name.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "file" => Some(Self::File),
            "attachment" => Some(Self::Attachment),
            "voice_note" => Some(Self::VoiceNote),
            "video_note" => Some(Self::VideoNote),
            _ => None,
        }
    }

    /// Returns the wire tag.
    const fn tag(self) -> u8 {
        match self {
            Self::File => 0,
            Self::Attachment => 1,
            Self::VoiceNote => 2,
            Self::VideoNote => 3,
        }
    }

    /// Decodes a wire tag.
    const fn from_tag(tag: u8) -> Result<Self, ResourceError> {
        match tag {
            0 => Ok(Self::File),
            1 => Ok(Self::Attachment),
            2 => Ok(Self::VoiceNote),
            3 => Ok(Self::VideoNote),
            _ => Err(ResourceError::InvalidEncoding("unknown transfer purpose")),
        }
    }
}

/// Why a transfer was declined or cancelled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EndReason {
    /// The user decided.
    #[default]
    User,
    /// The offer expired unanswered.
    Expired,
    /// The content failed verification.
    Verification,
    /// The receiver cannot store the content.
    Storage,
    /// The sender no longer knows the transfer.
    Unknown,
}

impl EndReason {
    /// Returns the stable lowercase name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Expired => "expired",
            Self::Verification => "verification",
            Self::Storage => "storage",
            Self::Unknown => "unknown",
        }
    }

    /// Returns the wire tag.
    const fn tag(self) -> u8 {
        match self {
            Self::User => 0,
            Self::Expired => 1,
            Self::Verification => 2,
            Self::Storage => 3,
            Self::Unknown => 4,
        }
    }

    /// Decodes a wire tag.
    const fn from_tag(tag: u8) -> Result<Self, ResourceError> {
        match tag {
            0 => Ok(Self::User),
            1 => Ok(Self::Expired),
            2 => Ok(Self::Verification),
            3 => Ok(Self::Storage),
            4 => Ok(Self::Unknown),
            _ => Err(ResourceError::InvalidEncoding("unknown end reason")),
        }
    }
}

/// Sender-supplied description shown before a receiver accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferDescriptor {
    /// Per-transfer identifier chosen by the sender.
    pub transfer: ResourceId,
    /// Why the resource is offered.
    pub purpose: TransferPurpose,
    /// File name without path separators.
    pub name: String,
    /// MIME type, possibly with parameters.
    pub mime: String,
    /// Message this resource belongs to, or empty.
    pub message_id: String,
}

/// Whether `c` may appear in descriptor text.
const fn printable(c: char) -> bool {
    !c.is_control()
        && !matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Whether `name` is a safe single path component.
#[must_use]
pub fn valid_file_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= MAX_DESCRIPTOR_NAME_BYTES
        && name.trim() == name
        && name != "."
        && name != ".."
        && name.chars().all(|c| printable(c) && c != '/' && c != '\\')
}

/// Whether `mime` looks like `type/subtype` with optional parameters.
#[must_use]
pub fn valid_mime(mime: &str) -> bool {
    let essence = mime.split(';').next().unwrap_or("").trim();
    let token = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$&^_.+-".contains(&b))
    };
    mime.len() <= MAX_DESCRIPTOR_MIME_BYTES
        && mime.bytes().all(|b| (0x20..0x7f).contains(&b))
        && essence
            .split_once('/')
            .is_some_and(|(kind, sub)| token(kind) && token(sub))
}

/// Whether `id` is an acceptable, possibly empty, message reference.
#[must_use]
pub fn valid_message_id(id: &str) -> bool {
    id.len() <= MAX_DESCRIPTOR_MESSAGE_BYTES
        && id.trim() == id
        && id.chars().all(|c| printable(c) && !c.is_whitespace())
}

impl OfferDescriptor {
    /// Validates every field.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error naming the rejected field.
    pub fn validate(&self) -> Result<(), ResourceError> {
        if !valid_file_name(&self.name) {
            return Err(ResourceError::InvalidEncoding("invalid file name"));
        }
        if !valid_mime(&self.mime) {
            return Err(ResourceError::InvalidEncoding("invalid MIME type"));
        }
        if !valid_message_id(&self.message_id) {
            return Err(ResourceError::InvalidEncoding("invalid message id"));
        }
        Ok(())
    }

    /// Appends the canonical encoding.
    fn write(&self, out: &mut Vec<u8>) -> Result<(), ResourceError> {
        self.validate()?;
        out.push(DESCRIPTOR_VERSION);
        out.extend_from_slice(self.transfer.as_bytes());
        out.push(self.purpose.tag());
        for field in [&self.name, &self.mime, &self.message_id] {
            let len = u8::try_from(field.len())
                .map_err(|_| ResourceError::LimitExceeded("descriptor field"))?;
            out.push(len);
            out.extend_from_slice(field.as_bytes());
        }
        Ok(())
    }

    /// Decodes and validates a descriptor.
    fn read(bytes: &[u8]) -> Result<Self, ResourceError> {
        if bytes.first() != Some(&DESCRIPTOR_VERSION) {
            return Err(ResourceError::InvalidEncoding(
                "unsupported descriptor version",
            ));
        }
        let transfer = decode_id(bytes, 1)?;
        let purpose = TransferPurpose::from_tag(byte_at(bytes, 17)?)?;
        let mut rest = bytes.get(18..).unwrap_or(&[]);
        let name = read_text(&mut rest)?;
        let mime = read_text(&mut rest)?;
        let message_id = read_text(&mut rest)?;
        if !rest.is_empty() {
            return Err(ResourceError::InvalidEncoding("trailing descriptor bytes"));
        }
        let descriptor = Self {
            transfer,
            purpose,
            name,
            mime,
            message_id,
        };
        descriptor.validate()?;
        Ok(descriptor)
    }
}

/// Reads one byte.
fn byte_at(bytes: &[u8], offset: usize) -> Result<u8, ResourceError> {
    bytes
        .get(offset)
        .copied()
        .ok_or(ResourceError::InvalidEncoding("truncated consent frame"))
}

/// Reads one length-prefixed UTF-8 field.
fn read_text(rest: &mut &[u8]) -> Result<String, ResourceError> {
    let len = usize::from(byte_at(rest, 0)?);
    let body = rest.get(1..).unwrap_or(&[]);
    let (field, tail) = body
        .split_at_checked(len)
        .ok_or(ResourceError::InvalidEncoding("truncated descriptor field"))?;
    *rest = tail;
    core::str::from_utf8(field)
        .map(String::from)
        .map_err(|_| ResourceError::InvalidEncoding("descriptor is not UTF-8"))
}

impl ResourceOffer {
    /// Verifies size, digest, and content identifier of assembled bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ResourceError::InvalidChunk`] for a wrong size and
    /// [`ResourceError::DigestMismatch`] for a wrong digest or identifier.
    pub fn verify(&self, content: &[u8]) -> Result<(), ResourceError> {
        if u64::try_from(content.len()).unwrap_or(u64::MAX) != self.total_size {
            return Err(ResourceError::InvalidChunk);
        }
        let digest = sha384(content)
            .map_err(|_| ResourceError::InvalidEncoding("resource digest failed"))?;
        if digest != self.digest || ResourceId::from_content(content)? != self.id {
            return Err(ResourceError::DigestMismatch);
        }
        Ok(())
    }
}

/// Starts a frame.
fn head(tag: u8, capacity: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(capacity.saturating_add(5));
    out.extend_from_slice(RESOURCE_MAGIC);
    out.push(tag);
    out
}

/// Encodes a consent control frame.
pub(super) fn encode_control(tag: u8, target: TransferRef, reason: Option<EndReason>) -> Vec<u8> {
    let mut out = head(tag, REF_BYTES.saturating_add(1));
    out.extend_from_slice(target.id.as_bytes());
    out.extend_from_slice(target.transfer.as_bytes());
    if let Some(reason) = reason {
        out.push(reason.tag());
    }
    out
}

/// Encodes a described offer.
pub(super) fn encode_offer(
    offer: &ResourceOffer,
    descriptor: &OfferDescriptor,
) -> Result<Vec<u8>, ResourceError> {
    offer.validate()?;
    let mut out = head(TAG_DESCRIBED_OFFER, 256);
    offer.write_encoded(&mut out);
    descriptor.write(&mut out)?;
    Ok(out)
}

/// Decodes a transfer reference with an exact body length.
fn decode_ref(body: &[u8], len: usize) -> Result<TransferRef, ResourceError> {
    if body.len() != len {
        return Err(ResourceError::InvalidEncoding(
            "invalid consent frame length",
        ));
    }
    Ok(TransferRef {
        id: decode_id(body, 0)?,
        transfer: decode_id(body, RESOURCE_ID_BYTES)?,
    })
}

/// Decodes a consent frame body.
pub(super) fn decode(kind: u8, body: &[u8]) -> Result<ResourceFrame, ResourceError> {
    let with_reason = || {
        let target = decode_ref(body, REF_BYTES.saturating_add(1))?;
        Ok::<_, ResourceError>((target, EndReason::from_tag(byte_at(body, REF_BYTES)?)?))
    };
    match kind {
        TAG_DESCRIBED_OFFER => {
            let (offer, descriptor) = body
                .split_at_checked(OFFER_BYTES)
                .ok_or(ResourceError::InvalidEncoding("truncated described offer"))?;
            Ok(ResourceFrame::DescribedOffer {
                offer: ResourceOffer::decode(offer)?,
                descriptor: OfferDescriptor::read(descriptor)?,
            })
        }
        TAG_ACCEPT => Ok(ResourceFrame::Accept(decode_ref(body, REF_BYTES)?)),
        TAG_DECLINE => {
            let (target, reason) = with_reason()?;
            Ok(ResourceFrame::Decline { target, reason })
        }
        TAG_CANCEL => {
            let (target, reason) = with_reason()?;
            Ok(ResourceFrame::Cancel { target, reason })
        }
        TAG_CANCEL_ACK => Ok(ResourceFrame::CancelAck(decode_ref(body, REF_BYTES)?)),
        TAG_OFFER_RECEIVED => Ok(ResourceFrame::OfferReceived(decode_ref(body, REF_BYTES)?)),
        _ => Err(ResourceError::InvalidEncoding(
            "unknown resource frame kind",
        )),
    }
}
