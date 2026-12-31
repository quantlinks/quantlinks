// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! `net-resource`: sans-io constrained resource offers, chunk framing,
//! retransmission tracking, and resumable reassembly.
//!
//! A resource is split into small content-addressed chunks that fit a mesh
//! `Link` packet payload. The receiver keeps received chunks across
//! interruptions, reports missing indices, and verifies the complete SHA-384
//! digest before releasing the assembled bytes. Encryption, link
//! authentication, airtime enforcement, and radio I/O remain outside this
//! crate.

#![forbid(unsafe_code)]
#![deny(missing_docs)]
#![allow(
    clippy::arbitrary_source_item_ordering,
    clippy::exhaustive_enums,
    clippy::exhaustive_structs,
    clippy::missing_errors_doc,
    clippy::module_name_repetitions,
    clippy::multiple_crate_versions,
    reason = "resource wire types are intentionally explicit for protocol matching; helpers are grouped by API role"
)]

extern crate alloc;

mod consent;

pub use consent::{
    EndReason, MAX_DESCRIPTOR_MESSAGE_BYTES, MAX_DESCRIPTOR_MIME_BYTES, MAX_DESCRIPTOR_NAME_BYTES,
    OfferDescriptor, TransferPurpose, TransferRef, valid_file_name, valid_message_id, valid_mime,
};

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::vec::Vec;
use core::fmt;

use net_crypto::hash::sha384;
use net_mesh::{MeshError, MeshPacket, PacketKind};

/// Resource frame wire magic.
const RESOURCE_MAGIC: &[u8; 4] = b"QLR1";
/// Maximum chunk bytes carried in one resource frame.
pub const MAX_RESOURCE_CHUNK_BYTES: usize = 192;
/// Maximum chunks in one resource.
pub const MAX_RESOURCE_CHUNKS: u32 = 65_536;
/// Maximum assembled resource bytes.
pub const MAX_RESOURCE_BYTES: u64 = 64 * 1024 * 1024;
/// Maximum missing-index entries in one request frame.
pub const MAX_MISSING_REQUEST_INDICES: usize = 256;
/// SHA-384 digest length.
const DIGEST_BYTES: usize = 48;
/// Resource identifier length.
const RESOURCE_ID_BYTES: usize = 16;
/// Domain separator for resource identifiers.
const RESOURCE_ID_DOMAIN: &[u8] = b"quantlinks.resource.id.v1";

/// Resource protocol, framing, or validation error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceError {
    /// Wire bytes were truncated, malformed, or had trailing data.
    InvalidEncoding(&'static str),
    /// A size, chunk count, chunk size, or list exceeded a protocol bound.
    LimitExceeded(&'static str),
    /// A resource offer failed consistency validation.
    InvalidOffer,
    /// A chunk index was outside the resource.
    UnknownChunk,
    /// A chunk had the wrong size, identifier, or conflicting duplicate data.
    InvalidChunk,
    /// The receiver does not yet hold every chunk.
    Incomplete {
        /// Number of chunks currently stored.
        received: usize,
        /// Total chunks required.
        total: u32,
    },
    /// The assembled bytes did not match the offer digest.
    DigestMismatch,
    /// A mesh packet could not carry or decode the resource frame.
    Mesh(MeshError),
}

impl fmt::Display for ResourceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidEncoding(reason) => {
                write!(formatter, "invalid resource encoding: {reason}")
            }
            Self::LimitExceeded(field) => write!(formatter, "resource {field} exceeds limit"),
            Self::InvalidOffer => write!(formatter, "invalid resource offer"),
            Self::UnknownChunk => write!(formatter, "unknown resource chunk"),
            Self::InvalidChunk => write!(formatter, "invalid resource chunk"),
            Self::Incomplete { received, total } => {
                write!(formatter, "resource incomplete: {received}/{total} chunks")
            }
            Self::DigestMismatch => write!(formatter, "resource digest mismatch"),
            Self::Mesh(error) => write!(formatter, "mesh packet error: {error}"),
        }
    }
}

impl core::error::Error for ResourceError {}

impl From<MeshError> for ResourceError {
    fn from(error: MeshError) -> Self {
        Self::Mesh(error)
    }
}

/// 128-bit resource identifier derived from the resource content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ResourceId([u8; RESOURCE_ID_BYTES]);

impl ResourceId {
    /// Derives a resource identifier from content bytes.
    ///
    /// # Errors
    ///
    /// Returns an error if the identity hash fails.
    pub fn from_content(content: &[u8]) -> Result<Self, ResourceError> {
        let mut input = Vec::with_capacity(RESOURCE_ID_DOMAIN.len().saturating_add(content.len()));
        input.extend_from_slice(RESOURCE_ID_DOMAIN);
        input.extend_from_slice(content);
        let digest = sha384(&input)
            .map_err(|_| ResourceError::InvalidEncoding("resource id hash failed"))?;
        let bytes: [u8; RESOURCE_ID_BYTES] = digest
            .get(..RESOURCE_ID_BYTES)
            .ok_or(ResourceError::InvalidEncoding("resource id digest short"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("resource id digest short"))?;
        Ok(Self(bytes))
    }

    /// Creates an identifier from raw bytes.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; RESOURCE_ID_BYTES]) -> Self {
        Self(bytes)
    }

    /// Returns raw identifier bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; RESOURCE_ID_BYTES] {
        &self.0
    }
}

impl fmt::Display for ResourceId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for byte in self.0 {
            write!(formatter, "{byte:02x}")?;
        }
        Ok(())
    }
}

/// Resource offer describing a whole content object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceOffer {
    /// Content-derived resource identifier.
    pub id: ResourceId,
    /// Total assembled bytes.
    pub total_size: u64,
    /// Maximum chunk bytes (last chunk may be shorter).
    pub chunk_size: u16,
    /// Number of chunks in the resource.
    pub chunk_count: u32,
    /// SHA-384 digest of the assembled content.
    pub digest: [u8; DIGEST_BYTES],
}

impl ResourceOffer {
    /// Creates an offer for `content` split at `chunk_size`.
    ///
    /// # Errors
    ///
    /// Returns a limit error for empty/oversized content, invalid chunk size,
    /// or too many chunks.
    pub fn new(content: &[u8], chunk_size: u16) -> Result<Self, ResourceError> {
        if content.is_empty() {
            return Err(ResourceError::InvalidEncoding("empty resource"));
        }
        let total_size = u64::try_from(content.len())
            .map_err(|_| ResourceError::LimitExceeded("content length"))?;
        if total_size > MAX_RESOURCE_BYTES {
            return Err(ResourceError::LimitExceeded("content"));
        }
        if chunk_size == 0 || usize::from(chunk_size) > MAX_RESOURCE_CHUNK_BYTES {
            return Err(ResourceError::LimitExceeded("chunk size"));
        }
        let chunk_size_u64 = u64::from(chunk_size);
        let chunk_count = total_size.div_ceil(chunk_size_u64);
        let chunk_count_u32 =
            u32::try_from(chunk_count).map_err(|_| ResourceError::LimitExceeded("chunk count"))?;
        if chunk_count_u32 == 0 || chunk_count_u32 > MAX_RESOURCE_CHUNKS {
            return Err(ResourceError::LimitExceeded("chunk count"));
        }
        let digest = sha384(content)
            .map_err(|_| ResourceError::InvalidEncoding("resource digest failed"))?;
        let id = ResourceId::from_content(content)?;
        Ok(Self {
            id,
            total_size,
            chunk_size,
            chunk_count: chunk_count_u32,
            digest,
        })
    }

    /// Validates internal consistency of an untrusted offer.
    ///
    /// # Errors
    ///
    /// Returns an invalid-offer error or limit error for inconsistent fields.
    pub fn validate(&self) -> Result<(), ResourceError> {
        if self.total_size == 0 || self.total_size > MAX_RESOURCE_BYTES {
            return Err(ResourceError::InvalidOffer);
        }
        if self.chunk_size == 0 || usize::from(self.chunk_size) > MAX_RESOURCE_CHUNK_BYTES {
            return Err(ResourceError::InvalidOffer);
        }
        if self.chunk_count == 0 || self.chunk_count > MAX_RESOURCE_CHUNKS {
            return Err(ResourceError::InvalidOffer);
        }
        let chunk_size_u64 = u64::from(self.chunk_size);
        let expected_count = self.total_size.div_ceil(chunk_size_u64);
        if u64::from(self.chunk_count) != expected_count {
            return Err(ResourceError::InvalidOffer);
        }
        Ok(())
    }

    /// Returns the expected byte length of chunk `index`.
    fn expected_chunk_len(&self, index: u32) -> Result<usize, ResourceError> {
        if index >= self.chunk_count {
            return Err(ResourceError::UnknownChunk);
        }
        let chunk_size = u64::from(self.chunk_size);
        let start = u64::from(index)
            .checked_mul(chunk_size)
            .ok_or(ResourceError::UnknownChunk)?;
        let end = start
            .checked_add(chunk_size)
            .ok_or(ResourceError::UnknownChunk)?
            .min(self.total_size);
        let length = end.checked_sub(start).ok_or(ResourceError::UnknownChunk)?;
        usize::try_from(length).map_err(|_| ResourceError::UnknownChunk)
    }

    /// Encodes the offer canonically.
    ///
    /// # Errors
    ///
    /// Returns validation or limit errors for invalid offers.
    pub fn encode(&self) -> Result<Vec<u8>, ResourceError> {
        self.validate()?;
        let mut out = Vec::with_capacity(78);
        self.write_encoded(&mut out);
        Ok(out)
    }

    /// Appends the canonical offer fields to `out`.
    fn write_encoded(&self, out: &mut Vec<u8>) {
        out.extend_from_slice(self.id.as_bytes());
        out.extend_from_slice(&self.total_size.to_be_bytes());
        out.extend_from_slice(&self.chunk_size.to_be_bytes());
        out.extend_from_slice(&self.chunk_count.to_be_bytes());
        out.extend_from_slice(&self.digest);
    }

    /// Decodes and validates an offer.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error for malformed or inconsistent offers.
    pub fn decode(bytes: &[u8]) -> Result<Self, ResourceError> {
        if bytes.len() != 78 {
            return Err(ResourceError::InvalidEncoding("invalid offer length"));
        }
        let id_bytes: [u8; RESOURCE_ID_BYTES] = bytes
            .get(..16)
            .ok_or(ResourceError::InvalidEncoding("missing resource id"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated resource id"))?;
        let total_bytes: [u8; 8] = bytes
            .get(16..24)
            .ok_or(ResourceError::InvalidEncoding("missing total size"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated total size"))?;
        let chunk_bytes: [u8; 2] = bytes
            .get(24..26)
            .ok_or(ResourceError::InvalidEncoding("missing chunk size"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated chunk size"))?;
        let count_bytes: [u8; 4] = bytes
            .get(26..30)
            .ok_or(ResourceError::InvalidEncoding("missing chunk count"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated chunk count"))?;
        let digest: [u8; DIGEST_BYTES] = bytes
            .get(30..78)
            .ok_or(ResourceError::InvalidEncoding("missing digest"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated digest"))?;
        let offer = Self {
            id: ResourceId::from_bytes(id_bytes),
            total_size: u64::from_be_bytes(total_bytes),
            chunk_size: u16::from_be_bytes(chunk_bytes),
            chunk_count: u32::from_be_bytes(count_bytes),
            digest,
        };
        offer.validate()?;
        Ok(offer)
    }
}

/// One resource data chunk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResourceChunk {
    /// Resource identifier.
    pub id: ResourceId,
    /// Zero-based chunk index.
    pub index: u32,
    /// Chunk bytes.
    pub data: Vec<u8>,
}

impl ResourceChunk {
    /// Encodes a chunk canonically.
    ///
    /// # Errors
    ///
    /// Returns a limit error for empty or oversized chunk data.
    pub fn encode(&self) -> Result<Vec<u8>, ResourceError> {
        let length = self.encoded_data_len()?;
        let mut out = Vec::with_capacity(22_usize.saturating_add(self.data.len()));
        self.write_encoded(&mut out, length);
        Ok(out)
    }

    /// Validates chunk data bounds and returns its wire length prefix.
    fn encoded_data_len(&self) -> Result<u16, ResourceError> {
        if self.data.is_empty() || self.data.len() > MAX_RESOURCE_CHUNK_BYTES {
            return Err(ResourceError::LimitExceeded("chunk data"));
        }
        u16::try_from(self.data.len()).map_err(|_| ResourceError::LimitExceeded("chunk data"))
    }

    /// Appends the canonical chunk fields to `out`.
    fn write_encoded(&self, out: &mut Vec<u8>, length: u16) {
        out.extend_from_slice(self.id.as_bytes());
        out.extend_from_slice(&self.index.to_be_bytes());
        out.extend_from_slice(&length.to_be_bytes());
        out.extend_from_slice(&self.data);
    }

    /// Decodes a chunk strictly.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error for malformed chunks.
    pub fn decode(bytes: &[u8]) -> Result<Self, ResourceError> {
        if bytes.len() < 22 || bytes.len() > 22_usize.saturating_add(MAX_RESOURCE_CHUNK_BYTES) {
            return Err(ResourceError::InvalidEncoding("invalid chunk length"));
        }
        let id_bytes: [u8; RESOURCE_ID_BYTES] = bytes
            .get(..16)
            .ok_or(ResourceError::InvalidEncoding("missing chunk resource id"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated chunk resource id"))?;
        let index_bytes: [u8; 4] = bytes
            .get(16..20)
            .ok_or(ResourceError::InvalidEncoding("missing chunk index"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated chunk index"))?;
        let length_bytes: [u8; 2] = bytes
            .get(20..22)
            .ok_or(ResourceError::InvalidEncoding("missing chunk length"))?
            .try_into()
            .map_err(|_| ResourceError::InvalidEncoding("truncated chunk length"))?;
        let length = usize::from(u16::from_be_bytes(length_bytes));
        let data = bytes
            .get(22..)
            .ok_or(ResourceError::InvalidEncoding("missing chunk data"))?;
        if data.len() != length {
            return Err(ResourceError::InvalidEncoding("chunk length mismatch"));
        }
        Ok(Self {
            id: ResourceId::from_bytes(id_bytes),
            index: u32::from_be_bytes(index_bytes),
            data: data.to_vec(),
        })
    }
}

/// Resource control and data frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResourceFrame {
    /// Whole-resource offer and digest.
    Offer(ResourceOffer),
    /// One chunk.
    Chunk(ResourceChunk),
    /// Receiver acknowledged one chunk.
    Ack {
        /// Resource identifier.
        id: ResourceId,
        /// Acknowledged chunk index.
        index: u32,
    },
    /// Receiver requests retransmission of missing chunks.
    RequestMissing {
        /// Resource identifier.
        id: ResourceId,
        /// Missing chunk indices, bounded by [`MAX_MISSING_REQUEST_INDICES`].
        indices: Vec<u32>,
    },
    /// Receiver verified the assembled resource.
    Complete {
        /// Resource identifier.
        id: ResourceId,
    },
    /// Offer that waits for the receiver's consent.
    DescribedOffer {
        /// Whole-resource offer and digest.
        offer: ResourceOffer,
        /// Description shown to the receiver.
        descriptor: OfferDescriptor,
    },
    /// Receiver holds the offer while its user decides.
    OfferReceived(TransferRef),
    /// Receiver accepted the offer.
    Accept(TransferRef),
    /// Receiver refused the offer.
    Decline {
        /// Refused transfer.
        target: TransferRef,
        /// Why it was refused.
        reason: EndReason,
    },
    /// Either side ended the transfer. Retried until acknowledged.
    Cancel {
        /// Cancelled transfer.
        target: TransferRef,
        /// Why it was cancelled.
        reason: EndReason,
    },
    /// The peer processed a cancellation.
    CancelAck(TransferRef),
}

impl ResourceFrame {
    /// Encodes a frame with the resource protocol magic and kind tag.
    ///
    /// # Errors
    ///
    /// Returns encoding or limit errors for invalid frames.
    pub fn encode(&self) -> Result<Vec<u8>, ResourceError> {
        match self {
            Self::Offer(offer) => {
                offer.validate()?;
                let mut out = Vec::with_capacity(5_usize.saturating_add(78));
                out.extend_from_slice(RESOURCE_MAGIC);
                out.push(1);
                offer.write_encoded(&mut out);
                Ok(out)
            }
            Self::Chunk(chunk) => {
                let length = chunk.encoded_data_len()?;
                let mut out = Vec::with_capacity(27_usize.saturating_add(chunk.data.len()));
                out.extend_from_slice(RESOURCE_MAGIC);
                out.push(2);
                chunk.write_encoded(&mut out, length);
                Ok(out)
            }
            Self::Ack { id, index } => {
                let mut out = Vec::with_capacity(25);
                out.extend_from_slice(RESOURCE_MAGIC);
                out.push(3);
                out.extend_from_slice(id.as_bytes());
                out.extend_from_slice(&index.to_be_bytes());
                Ok(out)
            }
            Self::RequestMissing { id, indices } => {
                if indices.is_empty() || indices.len() > MAX_MISSING_REQUEST_INDICES {
                    return Err(ResourceError::LimitExceeded("missing index list"));
                }
                let count = u16::try_from(indices.len())
                    .map_err(|_| ResourceError::LimitExceeded("missing index list"))?;
                let capacity = 23_usize.saturating_add(4_usize.saturating_mul(indices.len()));
                let mut out = Vec::with_capacity(capacity);
                out.extend_from_slice(RESOURCE_MAGIC);
                out.push(4);
                out.extend_from_slice(id.as_bytes());
                out.extend_from_slice(&count.to_be_bytes());
                for index in indices {
                    out.extend_from_slice(&index.to_be_bytes());
                }
                Ok(out)
            }
            Self::Complete { id } => {
                let mut out = Vec::with_capacity(21);
                out.extend_from_slice(RESOURCE_MAGIC);
                out.push(5);
                out.extend_from_slice(id.as_bytes());
                Ok(out)
            }
            Self::DescribedOffer { offer, descriptor } => consent::encode_offer(offer, descriptor),
            Self::OfferReceived(target) => Ok(consent::encode_control(
                consent::TAG_OFFER_RECEIVED,
                *target,
                None,
            )),
            Self::Accept(target) => Ok(consent::encode_control(consent::TAG_ACCEPT, *target, None)),
            Self::Decline { target, reason } => Ok(consent::encode_control(
                consent::TAG_DECLINE,
                *target,
                Some(*reason),
            )),
            Self::Cancel { target, reason } => Ok(consent::encode_control(
                consent::TAG_CANCEL,
                *target,
                Some(*reason),
            )),
            Self::CancelAck(target) => Ok(consent::encode_control(
                consent::TAG_CANCEL_ACK,
                *target,
                None,
            )),
        }
    }

    /// Decodes a frame strictly.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding or limit error for malformed frames.
    pub fn decode(bytes: &[u8]) -> Result<Self, ResourceError> {
        let magic = bytes
            .get(..4)
            .ok_or(ResourceError::InvalidEncoding("truncated resource frame"))?;
        if magic != RESOURCE_MAGIC {
            return Err(ResourceError::InvalidEncoding("invalid resource magic"));
        }
        let kind = *bytes.get(4).ok_or(ResourceError::InvalidEncoding(
            "missing resource frame kind",
        ))?;
        let body = bytes.get(5..).ok_or(ResourceError::InvalidEncoding(
            "missing resource frame body",
        ))?;
        match kind {
            1 => Ok(Self::Offer(ResourceOffer::decode(body)?)),
            2 => Ok(Self::Chunk(ResourceChunk::decode(body)?)),
            3 => {
                let id = decode_id(body, 0)?;
                let index = decode_u32(body, 16)?;
                if body.len() != 20 {
                    return Err(ResourceError::InvalidEncoding("invalid ack length"));
                }
                Ok(Self::Ack { id, index })
            }
            4 => {
                let id = decode_id(body, 0)?;
                let count = usize::from(decode_u16(body, 16)?);
                if count == 0 || count > MAX_MISSING_REQUEST_INDICES {
                    return Err(ResourceError::LimitExceeded("missing index list"));
                }
                let expected = 18_usize.saturating_add(count.saturating_mul(4));
                if body.len() != expected {
                    return Err(ResourceError::InvalidEncoding(
                        "invalid missing request length",
                    ));
                }
                let mut indices = Vec::with_capacity(count);
                for position in 0..count {
                    let offset = 18_usize.saturating_add(position.saturating_mul(4));
                    indices.push(decode_u32(body, offset)?);
                }
                Ok(Self::RequestMissing { id, indices })
            }
            5 => {
                if body.len() != 16 {
                    return Err(ResourceError::InvalidEncoding("invalid complete length"));
                }
                Ok(Self::Complete {
                    id: decode_id(body, 0)?,
                })
            }
            _ => consent::decode(kind, body),
        }
    }
}

/// Decodes a resource identifier at `offset`.
fn decode_id(body: &[u8], offset: usize) -> Result<ResourceId, ResourceError> {
    let end = offset
        .checked_add(RESOURCE_ID_BYTES)
        .ok_or(ResourceError::InvalidEncoding(
            "resource id offset overflow",
        ))?;
    let bytes: [u8; RESOURCE_ID_BYTES] = body
        .get(offset..end)
        .ok_or(ResourceError::InvalidEncoding("truncated resource id"))?
        .try_into()
        .map_err(|_| ResourceError::InvalidEncoding("truncated resource id"))?;
    Ok(ResourceId::from_bytes(bytes))
}

/// Decodes a big-endian `u16` at `offset`.
fn decode_u16(body: &[u8], offset: usize) -> Result<u16, ResourceError> {
    let end = offset
        .checked_add(2)
        .ok_or(ResourceError::InvalidEncoding("u16 offset overflow"))?;
    let bytes: [u8; 2] = body
        .get(offset..end)
        .ok_or(ResourceError::InvalidEncoding("truncated u16"))?
        .try_into()
        .map_err(|_| ResourceError::InvalidEncoding("truncated u16"))?;
    Ok(u16::from_be_bytes(bytes))
}

/// Decodes a big-endian `u32` at `offset`.
fn decode_u32(body: &[u8], offset: usize) -> Result<u32, ResourceError> {
    let end = offset
        .checked_add(4)
        .ok_or(ResourceError::InvalidEncoding("u32 offset overflow"))?;
    let bytes: [u8; 4] = body
        .get(offset..end)
        .ok_or(ResourceError::InvalidEncoding("truncated u32"))?
        .try_into()
        .map_err(|_| ResourceError::InvalidEncoding("truncated u32"))?;
    Ok(u32::from_be_bytes(bytes))
}

/// Wraps a resource frame in a mesh `Link` packet.
///
/// # Errors
///
/// Returns a frame encoding error or a mesh packet limit error.
pub fn frame_to_mesh_packet(
    source: net_mesh::EndpointId,
    destination: net_mesh::EndpointId,
    sequence: u64,
    hop_limit: u8,
    frame: &ResourceFrame,
) -> Result<MeshPacket, ResourceError> {
    let payload = frame.encode()?;
    MeshPacket::new(
        PacketKind::Link,
        source,
        destination,
        hop_limit,
        sequence,
        payload,
    )
    .map_err(ResourceError::Mesh)
}

/// Extracts a resource frame from a mesh `Link` packet.
///
/// # Errors
///
/// Returns an invalid-encoding error for a non-link packet or malformed frame.
pub fn frame_from_mesh_packet(packet: &MeshPacket) -> Result<ResourceFrame, ResourceError> {
    if packet.kind != PacketKind::Link {
        return Err(ResourceError::InvalidEncoding(
            "mesh packet is not a link frame",
        ));
    }
    ResourceFrame::decode(&packet.payload)
}

/// Sender-side resource chunk and acknowledgement tracker.
#[derive(Debug, Clone)]
pub struct ResourceSender {
    /// Offer describing the resource.
    offer: ResourceOffer,
    /// Source content bytes.
    content: Vec<u8>,
    /// Acknowledged chunk indices.
    acknowledged: BTreeSet<u32>,
}

impl ResourceSender {
    /// Creates a sender for content split at `chunk_size`.
    ///
    /// # Errors
    ///
    /// Returns a resource offer validation error.
    pub fn new(content: Vec<u8>, chunk_size: u16) -> Result<Self, ResourceError> {
        let offer = ResourceOffer::new(&content, chunk_size)?;
        Ok(Self {
            offer,
            content,
            acknowledged: BTreeSet::new(),
        })
    }

    /// Returns the resource offer.
    #[must_use]
    pub const fn offer(&self) -> &ResourceOffer {
        &self.offer
    }

    /// Returns the source content bytes held for chunking.
    #[must_use]
    pub fn content(&self) -> &[u8] {
        &self.content
    }

    /// Builds the offer frame.
    ///
    /// # Errors
    ///
    /// Returns an offer encoding error.
    pub fn offer_frame(&self) -> Result<ResourceFrame, ResourceError> {
        Ok(ResourceFrame::Offer(self.offer.clone()))
    }

    /// Builds the chunk frame for `index`.
    ///
    /// # Errors
    ///
    /// Returns an unknown-chunk or encoding error.
    pub fn chunk_frame(&self, index: u32) -> Result<ResourceFrame, ResourceError> {
        let expected = self.offer.expected_chunk_len(index)?;
        let chunk_size = u64::from(self.offer.chunk_size);
        let start_u64 = u64::from(index)
            .checked_mul(chunk_size)
            .ok_or(ResourceError::UnknownChunk)?;
        let start = usize::try_from(start_u64).map_err(|_| ResourceError::UnknownChunk)?;
        let end = start
            .checked_add(expected)
            .ok_or(ResourceError::UnknownChunk)?;
        let data = self
            .content
            .get(start..end)
            .ok_or(ResourceError::UnknownChunk)?
            .to_vec();
        Ok(ResourceFrame::Chunk(ResourceChunk {
            id: self.offer.id,
            index,
            data,
        }))
    }

    /// Records acknowledgement of chunk `index`; returns whether it was new.
    ///
    /// # Errors
    ///
    /// Returns an unknown-chunk error for an out-of-range index.
    pub fn acknowledge(&mut self, index: u32) -> Result<bool, ResourceError> {
        if index >= self.offer.chunk_count {
            return Err(ResourceError::UnknownChunk);
        }
        Ok(self.acknowledged.insert(index))
    }

    /// Returns indices not yet acknowledged, in ascending order.
    #[must_use]
    pub fn missing_indices(&self) -> Vec<u32> {
        (0..self.offer.chunk_count)
            .filter(|index| !self.acknowledged.contains(index))
            .collect()
    }

    /// Returns how many chunks were acknowledged.
    #[must_use]
    pub fn acknowledged_count(&self) -> usize {
        self.acknowledged.len()
    }

    /// Returns whether every chunk was acknowledged.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        usize::try_from(self.offer.chunk_count).is_ok_and(|count| self.acknowledged.len() == count)
    }
}

/// Receiver-side chunk store with retransmission and resume support.
#[derive(Debug, Clone)]
pub struct ResourceReceiver {
    /// Accepted resource offer.
    offer: ResourceOffer,
    /// Stored chunks keyed by index.
    chunks: BTreeMap<u32, Vec<u8>>,
    /// Total stored bytes.
    bytes_received: u64,
}

impl ResourceReceiver {
    /// Creates a receiver for a validated offer.
    ///
    /// # Errors
    ///
    /// Returns an invalid-offer error for inconsistent offers.
    pub fn new(offer: ResourceOffer) -> Result<Self, ResourceError> {
        offer.validate()?;
        Ok(Self {
            offer,
            chunks: BTreeMap::new(),
            bytes_received: 0,
        })
    }

    /// Returns the accepted offer.
    #[must_use]
    pub const fn offer(&self) -> &ResourceOffer {
        &self.offer
    }

    /// Stores a chunk if valid; returns whether it was newly added.
    ///
    /// Duplicate chunks with identical bytes are idempotent. A conflicting
    /// duplicate or wrong-sized chunk is rejected.
    ///
    /// # Errors
    ///
    /// Returns chunk validation errors.
    pub fn accept_chunk(&mut self, chunk: &ResourceChunk) -> Result<bool, ResourceError> {
        self.check_chunk(chunk)?;
        if let Some(existing) = self.chunks.get(&chunk.index) {
            return if existing.as_slice() == chunk.data.as_slice() {
                Ok(false)
            } else {
                Err(ResourceError::InvalidChunk)
            };
        }
        let length = u64::try_from(chunk.data.len())
            .map_err(|_| ResourceError::LimitExceeded("chunk bytes"))?;
        self.bytes_received = self.bytes_received.saturating_add(length);
        let _previous = self.chunks.insert(chunk.index, chunk.data.clone());
        Ok(true)
    }

    /// Stores an owned chunk if valid; returns whether it was newly added.
    ///
    /// This is equivalent to [`Self::accept_chunk`] but moves the chunk bytes
    /// into storage instead of cloning them.
    ///
    /// # Errors
    ///
    /// Returns chunk validation errors.
    pub fn accept_owned_chunk(&mut self, chunk: ResourceChunk) -> Result<bool, ResourceError> {
        self.check_chunk(&chunk)?;
        if let Some(existing) = self.chunks.get(&chunk.index) {
            return if existing.as_slice() == chunk.data.as_slice() {
                Ok(false)
            } else {
                Err(ResourceError::InvalidChunk)
            };
        }
        let length = u64::try_from(chunk.data.len())
            .map_err(|_| ResourceError::LimitExceeded("chunk bytes"))?;
        self.bytes_received = self.bytes_received.saturating_add(length);
        let _previous = self.chunks.insert(chunk.index, chunk.data);
        Ok(true)
    }

    /// Validates a chunk's identifier, index, and byte length against the offer.
    fn check_chunk(&self, chunk: &ResourceChunk) -> Result<(), ResourceError> {
        if chunk.id != self.offer.id {
            return Err(ResourceError::InvalidChunk);
        }
        let expected = self.offer.expected_chunk_len(chunk.index)?;
        if chunk.data.len() != expected {
            return Err(ResourceError::InvalidChunk);
        }
        Ok(())
    }

    /// Returns how many chunks have been stored.
    #[must_use]
    pub fn received_count(&self) -> usize {
        self.chunks.len()
    }

    /// Returns stored byte count.
    #[must_use]
    pub const fn bytes_received(&self) -> u64 {
        self.bytes_received
    }

    /// Returns stored chunks keyed by index for persistence/resume adapters.
    #[must_use]
    pub const fn chunks(&self) -> &BTreeMap<u32, Vec<u8>> {
        &self.chunks
    }

    /// Returns whether every chunk is stored.
    #[must_use]
    pub fn is_complete(&self) -> bool {
        usize::try_from(self.offer.chunk_count).is_ok_and(|count| self.chunks.len() == count)
    }

    /// Returns up to `limit` missing chunk indices in ascending order.
    #[must_use]
    pub fn missing_batch(&self, limit: usize) -> Vec<u32> {
        (0..self.offer.chunk_count)
            .filter(|index| !self.chunks.contains_key(index))
            .take(limit)
            .collect()
    }

    /// Returns missing chunk indices in ascending order.
    #[must_use]
    pub fn missing_indices(&self) -> Vec<u32> {
        (0..self.offer.chunk_count)
            .filter(|index| !self.chunks.contains_key(index))
            .collect()
    }

    /// Builds a missing-chunk request frame for up to
    /// [`MAX_MISSING_REQUEST_INDICES`] missing indices.
    ///
    /// # Errors
    ///
    /// Returns an error when the resource is already complete.
    pub fn missing_request(&self) -> Result<ResourceFrame, ResourceError> {
        let missing = self.missing_indices();
        if missing.is_empty() {
            return Ok(ResourceFrame::Complete { id: self.offer.id });
        }
        let indices = missing
            .into_iter()
            .take(MAX_MISSING_REQUEST_INDICES)
            .collect();
        Ok(ResourceFrame::RequestMissing {
            id: self.offer.id,
            indices,
        })
    }

    /// Assembles and verifies the complete resource.
    ///
    /// # Errors
    ///
    /// Returns an incomplete, digest, or size error.
    pub fn assemble(&self) -> Result<Vec<u8>, ResourceError> {
        if !self.is_complete() {
            return Err(ResourceError::Incomplete {
                received: self.chunks.len(),
                total: self.offer.chunk_count,
            });
        }
        let total = usize::try_from(self.offer.total_size)
            .map_err(|_| ResourceError::LimitExceeded("total size"))?;
        let mut out = Vec::with_capacity(total);
        for index in 0..self.offer.chunk_count {
            let chunk = self.chunks.get(&index).ok_or(ResourceError::Incomplete {
                received: self.chunks.len(),
                total: self.offer.chunk_count,
            })?;
            out.extend_from_slice(chunk);
        }
        if u64::try_from(out.len()).unwrap_or(u64::MAX) != self.offer.total_size {
            return Err(ResourceError::InvalidChunk);
        }
        let digest =
            sha384(&out).map_err(|_| ResourceError::InvalidEncoding("resource digest failed"))?;
        if digest != self.offer.digest {
            return Err(ResourceError::DigestMismatch);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::assert_is_empty,
        clippy::shadow_unrelated,
        clippy::shadow_reuse,
        clippy::integer_division_remainder_used,
        reason = "resource tests use fixed content, bounded chunk sizes, shadowed fixtures, and direct vector assertions"
    )]

    use super::*;
    use net_mesh::{EndpointId, InterfaceId, MAX_MESH_HOP_LIMIT, MeshRouter, PathTable};

    fn content() -> Vec<u8> {
        (0..1_000_u32)
            .map(|value| u8::try_from(value % 251).unwrap())
            .collect()
    }

    #[test]
    fn offer_and_frame_codecs_reject_malformed_input() {
        let offer = ResourceOffer::new(&content(), 96).unwrap();
        let encoded = offer.encode().unwrap();
        assert_eq!(ResourceOffer::decode(&encoded).unwrap(), offer);
        assert!(ResourceOffer::decode(&encoded[..77]).is_err());

        let chunk = ResourceChunk {
            id: offer.id,
            index: 0,
            data: vec![1, 2, 3],
        };
        let frame = ResourceFrame::Chunk(chunk);
        let encoded_frame = frame.encode().unwrap();
        assert_eq!(ResourceFrame::decode(&encoded_frame).unwrap(), frame);
        assert!(ResourceFrame::decode(&[b'X', b'Q', b'L', b'R', 2]).is_err());
        let request = ResourceFrame::RequestMissing {
            id: offer.id,
            indices: vec![1, 4, 9],
        };
        assert_eq!(
            ResourceFrame::decode(&request.encode().unwrap()).unwrap(),
            request
        );
    }

    #[test]
    fn retransmits_missing_chunks_and_resumes_after_interruption() {
        let data = content();
        let mut sender = ResourceSender::new(data.clone(), 96).unwrap();
        let mut receiver = ResourceReceiver::new(sender.offer().clone()).unwrap();
        let total = sender.offer().chunk_count;

        // Initial pass: deliver 0, 2, 3, ... but drop chunks 1 and 4.
        for index in 0..total {
            if index == 1 || index == 4 {
                continue;
            }
            let frame = sender.chunk_frame(index).unwrap();
            let ResourceFrame::Chunk(chunk) = frame else {
                panic!("expected chunk frame");
            };
            assert!(receiver.accept_chunk(&chunk).unwrap());
            assert!(sender.acknowledge(index).unwrap());
        }
        assert!(!receiver.is_complete());
        assert_eq!(receiver.missing_indices(), vec![1, 4]);
        assert_eq!(sender.missing_indices(), vec![1, 4]);
        let request = receiver.missing_request().unwrap();
        let ResourceFrame::RequestMissing { indices, .. } = request else {
            panic!("expected missing request");
        };
        assert_eq!(indices, vec![1, 4]);

        // Resume: retransmit only requested chunks, duplicate chunk is idempotent.
        for index in indices {
            let ResourceFrame::Chunk(chunk) = sender.chunk_frame(index).unwrap() else {
                panic!("expected chunk frame");
            };
            assert!(receiver.accept_chunk(&chunk).unwrap());
            assert!(!receiver.accept_chunk(&chunk).unwrap());
            assert!(sender.acknowledge(index).unwrap());
        }
        assert!(sender.is_complete());
        assert!(receiver.is_complete());
        assert_eq!(receiver.assemble().unwrap(), data);
        assert!(matches!(
            receiver.missing_request().unwrap(),
            ResourceFrame::Complete { .. }
        ));
    }

    #[test]
    fn rejects_tampered_digest_missing_chunks_and_wrong_sizes() {
        let data = content();
        let sender = ResourceSender::new(data, 96).unwrap();
        let mut offer = sender.offer().clone();
        offer.digest[0] ^= 0xff;
        let receiver = ResourceReceiver::new(offer).unwrap();
        assert!(matches!(
            receiver.assemble(),
            Err(ResourceError::Incomplete { .. })
        ));

        let mut receiver = ResourceReceiver::new(sender.offer().clone()).unwrap();
        let ResourceFrame::Chunk(chunk) = sender.chunk_frame(0).unwrap() else {
            panic!("expected chunk");
        };
        assert!(receiver.accept_chunk(&chunk).unwrap());
        let mut bad = chunk.clone();
        bad.index = 99_999;
        assert_eq!(
            receiver.accept_chunk(&bad),
            Err(ResourceError::UnknownChunk)
        );
        let mut bad_size = chunk;
        bad_size.data.pop();
        assert_eq!(
            receiver.accept_chunk(&bad_size),
            Err(ResourceError::InvalidChunk)
        );
    }

    #[test]
    fn frames_flow_over_mesh_link_packets() {
        let a = EndpointId::from_bytes([1; 16]);
        let c = EndpointId::from_bytes([3; 16]);
        let mut router =
            MeshRouter::new(c, PathTable::new(8).unwrap(), 64, 60_000, 10_000).unwrap();
        let data = content();
        let mut sender = ResourceSender::new(data.clone(), 128).unwrap();
        let mut receiver = ResourceReceiver::new(sender.offer().clone()).unwrap();
        let offer_frame = sender.offer_frame().unwrap();
        let offer_packet = frame_to_mesh_packet(a, c, 1, MAX_MESH_HOP_LIMIT, &offer_frame).unwrap();
        let actions = router.route(offer_packet, a, InterfaceId(1), 100);
        let delivered = match &actions[0] {
            net_mesh::RouteAction::Deliver(packet) => packet.clone(),
            _ => panic!("expected local delivery"),
        };
        assert_eq!(
            frame_from_mesh_packet(&delivered).unwrap(),
            ResourceFrame::Offer(receiver.offer().clone())
        );

        let total = sender.offer().chunk_count;
        let mut dropped = false;
        for index in 0..total {
            if index == 2 && !dropped {
                dropped = true;
                continue;
            }
            let frame = sender.chunk_frame(index).unwrap();
            let packet =
                frame_to_mesh_packet(a, c, 2 + u64::from(index), MAX_MESH_HOP_LIMIT, &frame)
                    .unwrap();
            let actions = router.route(packet, a, InterfaceId(1), 200);
            let delivered = match &actions[0] {
                net_mesh::RouteAction::Deliver(packet) => packet.clone(),
                _ => panic!("expected delivery"),
            };
            let ResourceFrame::Chunk(chunk) = frame_from_mesh_packet(&delivered).unwrap() else {
                panic!("expected chunk frame");
            };
            assert!(receiver.accept_chunk(&chunk).unwrap());
            assert!(sender.acknowledge(index).unwrap());
        }
        assert_eq!(receiver.missing_indices(), vec![2]);
        let ResourceFrame::Chunk(chunk) = sender.chunk_frame(2).unwrap() else {
            panic!("expected chunk");
        };
        assert!(receiver.accept_chunk(&chunk).unwrap());
        assert!(sender.acknowledge(2).unwrap());
        assert!(sender.is_complete());
        assert_eq!(receiver.assemble().unwrap(), data);
    }

    #[test]
    fn offer_derives_expected_digest_and_id() {
        let data = content();
        let offer = ResourceOffer::new(&data, 96).unwrap();
        assert_eq!(offer.digest, sha384(&data).unwrap());
        assert_eq!(offer.id, ResourceId::from_content(&data).unwrap());
        assert_eq!(offer.total_size, u64::try_from(data.len()).unwrap());
        assert_eq!(offer.chunk_count, 11);
    }

    #[test]
    fn frame_encoding_matches_canonical_wire_layout() {
        let data = content();
        let offer = ResourceOffer::new(&data, 96).unwrap();
        let chunk = ResourceChunk {
            id: offer.id,
            index: 3,
            data: data[..96].to_vec(),
        };

        let mut expected_offer = b"QLR1".to_vec();
        expected_offer.push(1);
        expected_offer.extend_from_slice(&offer.encode().unwrap());
        assert_eq!(
            ResourceFrame::Offer(offer.clone()).encode().unwrap(),
            expected_offer
        );

        let mut expected_chunk = b"QLR1".to_vec();
        expected_chunk.push(2);
        expected_chunk.extend_from_slice(&chunk.encode().unwrap());
        assert_eq!(
            ResourceFrame::Chunk(chunk).encode().unwrap(),
            expected_chunk
        );

        let mut expected_ack = b"QLR1".to_vec();
        expected_ack.push(3);
        expected_ack.extend_from_slice(offer.id.as_bytes());
        expected_ack.extend_from_slice(&7_u32.to_be_bytes());
        assert_eq!(
            ResourceFrame::Ack {
                id: offer.id,
                index: 7,
            }
            .encode()
            .unwrap(),
            expected_ack
        );

        let indices = vec![1_u32, 42];
        let mut expected_missing = b"QLR1".to_vec();
        expected_missing.push(4);
        expected_missing.extend_from_slice(offer.id.as_bytes());
        expected_missing.extend_from_slice(&2_u16.to_be_bytes());
        for index in &indices {
            expected_missing.extend_from_slice(&index.to_be_bytes());
        }
        assert_eq!(
            ResourceFrame::RequestMissing {
                id: offer.id,
                indices,
            }
            .encode()
            .unwrap(),
            expected_missing
        );

        let mut expected_complete = b"QLR1".to_vec();
        expected_complete.push(5);
        expected_complete.extend_from_slice(offer.id.as_bytes());
        assert_eq!(
            ResourceFrame::Complete { id: offer.id }.encode().unwrap(),
            expected_complete
        );
    }

    #[test]
    fn owned_chunk_acceptance_is_idempotent_and_rejects_conflicts() {
        let data = content();
        let sender = ResourceSender::new(data, 96).unwrap();
        let mut receiver = ResourceReceiver::new(sender.offer().clone()).unwrap();

        let ResourceFrame::Chunk(first) = sender.chunk_frame(0).unwrap() else {
            panic!("expected chunk");
        };
        let ResourceFrame::Chunk(second) = sender.chunk_frame(1).unwrap() else {
            panic!("expected chunk");
        };
        assert!(receiver.accept_owned_chunk(first.clone()).unwrap());
        assert!(!receiver.accept_owned_chunk(first).unwrap());
        assert!(receiver.accept_owned_chunk(second.clone()).unwrap());
        assert_eq!(receiver.received_count(), 2);
        assert_eq!(receiver.bytes_received(), 192);

        let mut conflict = second;
        conflict.data[0] ^= 0xff;
        assert_eq!(
            receiver.accept_owned_chunk(conflict),
            Err(ResourceError::InvalidChunk)
        );
        assert_eq!(receiver.received_count(), 2);
        assert_eq!(receiver.bytes_received(), 192);
    }

    fn descriptor() -> OfferDescriptor {
        OfferDescriptor {
            transfer: ResourceId::from_bytes(core::array::from_fn(|i| u8::try_from(i).unwrap())),
            purpose: TransferPurpose::VoiceNote,
            name: String::from("note.ogg"),
            mime: String::from("audio/ogg; codecs=opus"),
            message_id: String::from("abc123"),
        }
    }

    #[test]
    fn consent_frames_round_trip_and_reject_damage() {
        let offer = ResourceOffer::new(&content(), 128).unwrap();
        let target = TransferRef {
            id: offer.id,
            transfer: descriptor().transfer,
        };
        let frames = [
            ResourceFrame::DescribedOffer {
                offer,
                descriptor: descriptor(),
            },
            ResourceFrame::OfferReceived(target),
            ResourceFrame::Accept(target),
            ResourceFrame::Decline {
                target,
                reason: EndReason::Expired,
            },
            ResourceFrame::Cancel {
                target,
                reason: EndReason::Verification,
            },
            ResourceFrame::CancelAck(target),
        ];
        for frame in frames {
            let mut bytes = frame.encode().unwrap();
            assert_eq!(ResourceFrame::decode(&bytes).unwrap(), frame);
            assert!(ResourceFrame::decode(&bytes[..bytes.len() - 1]).is_err());
            bytes.push(0);
            assert!(ResourceFrame::decode(&bytes).is_err());
        }
    }

    #[test]
    fn descriptors_reject_unsafe_text() {
        for name in ["", "..", "../x", "a\\b", "a\nb", "x\u{202e}gpj.exe"] {
            let mut bad = descriptor();
            bad.name = String::from(name);
            assert!(bad.validate().is_err(), "{name:?}");
        }
        let mut long = descriptor();
        long.name = "n".repeat(MAX_DESCRIPTOR_NAME_BYTES + 1);
        assert!(long.validate().is_err());
        assert!(!valid_mime("text"));
        assert!(!valid_mime("text/html\r\n"));
        assert!(!valid_message_id("a b"));
        for purpose in ["file", "attachment", "voice_note", "video_note"] {
            assert_eq!(TransferPurpose::parse(purpose).unwrap().as_str(), purpose);
        }
    }

    #[test]
    fn verification_covers_size_digest_and_identifier() {
        let data = content();
        let offer = ResourceOffer::new(&data, 128).unwrap();
        assert!(offer.verify(&data).is_ok());
        assert!(offer.verify(&data[1..]).is_err());
        let mut forged = offer;
        forged.id = ResourceId::from_content(b"other").unwrap();
        assert_eq!(forged.verify(&data), Err(ResourceError::DigestMismatch));
    }
}
