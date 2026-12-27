// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! E0 parcel frame with 24-byte per-message overhead and a 6-byte SCHC header.
//!
//! Full overhead is a 6-byte metadata header, 2-byte ratchet counter, and
//! 16-byte fixed tag; stable links compress the header to 6 bytes. No
//! truncated-tag mode exists.
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::integer_division_remainder_used,
    reason = "frame slicing and nibble packing are bounded by fixed header lengths and validated lengths"
)]

use alloc::vec::Vec;

use crate::error::ConstrainedError;
use crate::wire::{WireReader, put_u16};

/// E0 frame version.
pub const E0_VERSION: u8 = 1;
/// Minimum E0 MTU in bytes.
pub const E0_MIN_MTU: usize = 64;
/// Maximum E0 MTU in bytes.
pub const E0_MAX_MTU: usize = 255;
/// Fixed E0 authentication tag length (128 bits).
pub const E0_TAG_LEN: usize = 16;
/// Ratchet counter length in bytes.
pub const RATCHET_COUNTER_LEN: usize = 2;
/// Metadata header length (version/type/flags, TTL/hop, link label, sequence).
pub const E0_METADATA_HEADER_LEN: usize = 6;
/// Full E0 per-message overhead: metadata + counter + fixed tag.
pub const E0_PARCEL_OVERHEAD: usize = E0_METADATA_HEADER_LEN + RATCHET_COUNTER_LEN + E0_TAG_LEN;
/// SCHC-style compressed header length on stable links.
pub const SCHC_HEADER_LEN: usize = 6;
/// SCHC compressed frame overhead: 6-byte header plus fixed 16-byte tag.
/// The 2-byte ratchet counter is derived from the stable-link context.
pub const SCHC_PARCEL_OVERHEAD: usize = SCHC_HEADER_LEN + E0_TAG_LEN;
/// Maximum E0 payload inside a full 255-byte MTU frame.
pub const E0_MAX_PAYLOAD: usize = E0_MAX_MTU - E0_PARCEL_OVERHEAD;
/// Flag bit: custody requested.
pub const FLAG_CUSTODY: u8 = 0x01;
/// Flag bit: more fragments follow.
pub const FLAG_MORE: u8 = 0x02;
/// Flag bit: acknowledgement requested.
pub const FLAG_ACK_REQUESTED: u8 = 0x04;
/// All defined flag bits.
pub const FLAG_RESERVED_MASK: u8 = 0x08;

/// E0 parcel frame type encoded in the metadata byte.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameType {
    /// Data parcel.
    Data,
    /// Custody/acknowledgement frame.
    Ack,
    /// On-demand path request.
    PathRequest,
    /// Cached path response.
    PathResponse,
}

impl FrameType {
    /// Returns the 2-bit wire value.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Data => 0,
            Self::Ack => 1,
            Self::PathRequest => 2,
            Self::PathResponse => 3,
        }
    }

    /// Parses the 2-bit wire value.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for values outside the defined range.
    pub const fn from_u8(value: u8) -> Result<Self, ConstrainedError> {
        match value {
            0 => Ok(Self::Data),
            1 => Ok(Self::Ack),
            2 => Ok(Self::PathRequest),
            3 => Ok(Self::PathResponse),
            _ => Err(ConstrainedError::InvalidEncoding("unknown frame type")),
        }
    }
}

/// E0 metadata header carrying version/type/flags, TTL/hop, link label, and
/// sequence. On-wire size: 6 bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParcelHeader {
    /// E0 version (must be 1).
    pub version: u8,
    /// Frame type.
    pub frame_type: FrameType,
    /// Flag bits (custody/more/ack-requested).
    pub flags: u8,
    /// Time-to-live nibble (0..=15).
    pub ttl: u8,
    /// Hop count nibble (0..=15).
    pub hop_count: u8,
    /// Two-byte link label; after association the label is the route.
    pub link_label: u16,
    /// Two-byte parcel sequence.
    pub sequence: u16,
}

impl ParcelHeader {
    /// Creates a validated metadata header.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for unsupported versions,
    /// reserved flag bits, or TTL/hop values outside the nibble range.
    pub const fn new(
        frame_type: FrameType,
        flags: u8,
        ttl: u8,
        hop_count: u8,
        link_label: u16,
        sequence: u16,
    ) -> Result<Self, ConstrainedError> {
        if ttl > 15 || hop_count > 15 {
            return Err(ConstrainedError::InvalidEncoding(
                "TTL and hop count must fit in four bits",
            ));
        }
        if flags & !(FLAG_CUSTODY | FLAG_MORE | FLAG_ACK_REQUESTED) != 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "reserved frame flag bits are set",
            ));
        }
        Ok(Self {
            version: E0_VERSION,
            frame_type,
            flags,
            ttl,
            hop_count,
            link_label,
            sequence,
        })
    }

    /// Returns the packed version/type/flags byte.
    #[must_use]
    pub const fn version_type_flags(&self) -> u8 {
        ((self.version & 0x03) << 6) | (self.frame_type.to_u8() << 4) | (self.flags & 0x0f)
    }

    /// Returns the packed TTL/hop byte.
    #[must_use]
    pub const fn ttl_hop(&self) -> u8 {
        ((self.ttl & 0x0f) << 4) | (self.hop_count & 0x0f)
    }

    /// Encodes the 6-byte metadata header.
    #[must_use]
    pub fn encode(&self) -> [u8; E0_METADATA_HEADER_LEN] {
        let mut out = [0_u8; E0_METADATA_HEADER_LEN];
        out[0] = self.version_type_flags();
        out[1] = self.ttl_hop();
        out[2..4].copy_from_slice(&self.link_label.to_be_bytes());
        out[4..6].copy_from_slice(&self.sequence.to_be_bytes());
        out
    }

    /// Decodes a 6-byte metadata header strictly.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for malformed bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if bytes.len() != E0_METADATA_HEADER_LEN {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel metadata header must be 6 bytes",
            ));
        }
        let mut reader = WireReader::new(bytes);
        let packed = reader.u8()?;
        let version = (packed >> 6) & 0x03;
        if version != E0_VERSION {
            return Err(ConstrainedError::InvalidEncoding(
                "unsupported parcel frame version",
            ));
        }
        let frame_type = FrameType::from_u8((packed >> 4) & 0x03)?;
        let flags = packed & 0x0f;
        if flags & FLAG_RESERVED_MASK != 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "reserved frame flags are set",
            ));
        }
        let ttl_hop = reader.u8()?;
        let ttl = (ttl_hop >> 4) & 0x0f;
        let hop_count = ttl_hop & 0x0f;
        let link_label = reader.u16()?;
        let sequence = reader.u16()?;
        reader.finish()?;
        Ok(Self {
            version,
            frame_type,
            flags,
            ttl,
            hop_count,
            link_label,
            sequence,
        })
    }
}

/// SCHC-style 6-byte compressed header for stable links. The link label and
/// ratchet counter are resolved from the stable-link context; the full fixed
/// 16-byte authentication tag remains on wire.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SchcHeader {
    /// E0 version (must be 1).
    pub version: u8,
    /// Frame type.
    pub frame_type: FrameType,
    /// Flag bits.
    pub flags: u8,
    /// Time-to-live nibble.
    pub ttl: u8,
    /// Hop count nibble.
    pub hop_count: u8,
    /// Stable-link context identifier selecting link label and counter base.
    pub context_id: u16,
    /// Two-byte sequence.
    pub sequence: u16,
}

impl SchcHeader {
    /// Compresses a full header into a stable-link context header.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for reserved flags.
    pub const fn from_header(
        header: &ParcelHeader,
        context_id: u16,
    ) -> Result<Self, ConstrainedError> {
        if header.flags & FLAG_RESERVED_MASK != 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "reserved frame flag bits are set",
            ));
        }
        Ok(Self {
            version: header.version,
            frame_type: header.frame_type,
            flags: header.flags,
            ttl: header.ttl,
            hop_count: header.hop_count,
            context_id,
            sequence: header.sequence,
        })
    }

    /// Expands the compressed header using the link label resolved from context.
    #[must_use]
    pub const fn to_header(&self, link_label: u16) -> ParcelHeader {
        ParcelHeader {
            version: self.version,
            frame_type: self.frame_type,
            flags: self.flags,
            ttl: self.ttl,
            hop_count: self.hop_count,
            link_label,
            sequence: self.sequence,
        }
    }

    /// Returns the packed version/type/flags byte.
    #[must_use]
    pub const fn version_type_flags(&self) -> u8 {
        ((self.version & 0x03) << 6) | (self.frame_type.to_u8() << 4) | (self.flags & 0x0f)
    }

    /// Returns the packed TTL/hop byte.
    #[must_use]
    pub const fn ttl_hop(&self) -> u8 {
        ((self.ttl & 0x0f) << 4) | (self.hop_count & 0x0f)
    }

    /// Encodes the 6-byte compressed header.
    #[must_use]
    pub fn encode(&self) -> [u8; SCHC_HEADER_LEN] {
        let mut out = [0_u8; SCHC_HEADER_LEN];
        out[0] = self.version_type_flags();
        out[1] = self.ttl_hop();
        out[2..4].copy_from_slice(&self.sequence.to_be_bytes());
        out[4..6].copy_from_slice(&self.context_id.to_be_bytes());
        out
    }

    /// Decodes a 6-byte compressed header strictly.
    ///
    /// # Errors
    ///
    /// Returns an encoding error for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if bytes.len() != SCHC_HEADER_LEN {
            return Err(ConstrainedError::InvalidEncoding(
                "SCHC header must be 6 bytes",
            ));
        }
        let mut reader = WireReader::new(bytes);
        let packed = reader.u8()?;
        let version = (packed >> 6) & 0x03;
        if version != E0_VERSION {
            return Err(ConstrainedError::InvalidEncoding(
                "unsupported parcel frame version",
            ));
        }
        let frame_type = FrameType::from_u8((packed >> 4) & 0x03)?;
        let flags = packed & 0x0f;
        if flags & FLAG_RESERVED_MASK != 0 {
            return Err(ConstrainedError::InvalidEncoding(
                "reserved frame flags are set",
            ));
        }
        let ttl_hop = reader.u8()?;
        let ttl = (ttl_hop >> 4) & 0x0f;
        let hop_count = ttl_hop & 0x0f;
        let sequence = reader.u16()?;
        let context_id = reader.u16()?;
        reader.finish()?;
        Ok(Self {
            version,
            frame_type,
            flags,
            ttl,
            hop_count,
            context_id,
            sequence,
        })
    }
}

/// Full E0 parcel frame with fixed 128-bit tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParcelFrame {
    /// 6-byte metadata header.
    pub header: ParcelHeader,
    /// 2-byte ratchet counter.
    pub counter: u16,
    /// Ciphertext body (integrity-protected by `tag`).
    pub ciphertext: Vec<u8>,
    /// Fixed 16-byte authentication tag; never truncated.
    pub tag: [u8; E0_TAG_LEN],
}

impl ParcelFrame {
    /// Creates an E0 parcel frame.
    #[must_use]
    pub const fn new(
        header: ParcelHeader,
        counter: u16,
        ciphertext: Vec<u8>,
        tag: [u8; E0_TAG_LEN],
    ) -> Self {
        Self {
            header,
            counter,
            ciphertext,
            tag,
        }
    }

    /// Returns the per-message overhead bytes for this frame (24).
    #[must_use]
    pub const fn overhead() -> usize {
        E0_PARCEL_OVERHEAD
    }

    /// Encodes the frame into 24-byte overhead + ciphertext, capped at 255 bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] if the frame exceeds the
    /// E0 MTU or header is invalid.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let header = ParcelHeader::decode(&self.header.encode())?;
        if header != self.header {
            return Err(ConstrainedError::InvalidEncoding(
                "invalid parcel header for encoding",
            ));
        }
        let total = E0_PARCEL_OVERHEAD
            .checked_add(self.ciphertext.len())
            .ok_or(ConstrainedError::InvalidEncoding("parcel length overflow"))?;
        if total > E0_MAX_MTU {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel frame exceeds E0 MTU",
            ));
        }
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&self.header.encode());
        put_u16(&mut out, self.counter);
        out.extend_from_slice(&self.ciphertext);
        out.extend_from_slice(&self.tag);
        Ok(out)
    }

    /// Decodes a frame strictly from untrusted bytes.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for bad magic/version,
    /// reserved flags, or lengths outside the E0 MTU.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if !(E0_PARCEL_OVERHEAD..=E0_MAX_MTU).contains(&bytes.len()) {
            return Err(ConstrainedError::InvalidEncoding(
                "parcel frame length outside E0 bounds",
            ));
        }
        let header_bytes = bytes
            .get(..E0_METADATA_HEADER_LEN)
            .ok_or(ConstrainedError::InvalidEncoding("truncated parcel header"))?;
        let header = ParcelHeader::decode(header_bytes)?;
        let counter_bytes: [u8; RATCHET_COUNTER_LEN] = bytes
            .get(E0_METADATA_HEADER_LEN..E0_METADATA_HEADER_LEN + RATCHET_COUNTER_LEN)
            .ok_or(ConstrainedError::InvalidEncoding(
                "truncated ratchet counter",
            ))?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated ratchet counter"))?;
        let counter = u16::from_be_bytes(counter_bytes);
        let ciphertext_end = bytes
            .len()
            .checked_sub(E0_TAG_LEN)
            .ok_or(ConstrainedError::InvalidEncoding("parcel tag missing"))?;
        let ciphertext = bytes
            .get(E0_METADATA_HEADER_LEN + RATCHET_COUNTER_LEN..ciphertext_end)
            .ok_or(ConstrainedError::InvalidEncoding(
                "truncated parcel ciphertext",
            ))?
            .to_vec();
        let tag: [u8; E0_TAG_LEN] = bytes
            .get(ciphertext_end..)
            .ok_or(ConstrainedError::InvalidEncoding("truncated parcel tag"))?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated parcel tag"))?;
        Ok(Self {
            header,
            counter,
            ciphertext,
            tag,
        })
    }
}

/// SCHC-compressed parcel frame: 6-byte header + ciphertext + fixed 16-byte tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchcParcelFrame {
    /// Compressed header.
    pub header: SchcHeader,
    /// Ciphertext body.
    pub ciphertext: Vec<u8>,
    /// Fixed 16-byte authentication tag.
    pub tag: [u8; E0_TAG_LEN],
}

impl SchcParcelFrame {
    /// Encodes the compressed frame.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] if the frame exceeds MTU.
    pub fn encode(&self) -> Result<Vec<u8>, ConstrainedError> {
        let total = SCHC_PARCEL_OVERHEAD
            .checked_add(self.ciphertext.len())
            .ok_or(ConstrainedError::InvalidEncoding("parcel length overflow"))?;
        if total > E0_MAX_MTU {
            return Err(ConstrainedError::InvalidEncoding(
                "SCHC parcel frame exceeds E0 MTU",
            ));
        }
        let mut out = Vec::with_capacity(total);
        out.extend_from_slice(&self.header.encode());
        out.extend_from_slice(&self.ciphertext);
        out.extend_from_slice(&self.tag);
        Ok(out)
    }

    /// Decodes a compressed frame strictly.
    ///
    /// # Errors
    ///
    /// Returns [`ConstrainedError::InvalidEncoding`] for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, ConstrainedError> {
        if !(SCHC_PARCEL_OVERHEAD..=E0_MAX_MTU).contains(&bytes.len()) {
            return Err(ConstrainedError::InvalidEncoding(
                "SCHC parcel frame length outside E0 bounds",
            ));
        }
        let header = SchcHeader::decode(
            bytes
                .get(..SCHC_HEADER_LEN)
                .ok_or(ConstrainedError::InvalidEncoding("truncated SCHC header"))?,
        )?;
        let ciphertext_end = bytes
            .len()
            .checked_sub(E0_TAG_LEN)
            .ok_or(ConstrainedError::InvalidEncoding("SCHC tag missing"))?;
        let ciphertext = bytes
            .get(SCHC_HEADER_LEN..ciphertext_end)
            .ok_or(ConstrainedError::InvalidEncoding(
                "truncated SCHC ciphertext",
            ))?
            .to_vec();
        let tag: [u8; E0_TAG_LEN] = bytes
            .get(ciphertext_end..)
            .ok_or(ConstrainedError::InvalidEncoding("truncated SCHC tag"))?
            .try_into()
            .map_err(|_| ConstrainedError::InvalidEncoding("truncated SCHC tag"))?;
        Ok(Self {
            header,
            ciphertext,
            tag,
        })
    }
}
