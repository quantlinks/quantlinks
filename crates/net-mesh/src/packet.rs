// SPDX-FileCopyrightText: 2026 quantlinks contributors
// SPDX-License-Identifier: AGPL-3.0-only
//! Compact mesh packet header and strict wire codec.

use alloc::vec::Vec;

use crate::address::{ENDPOINT_ID_BYTES, EndpointId};
use crate::error::MeshError;

/// Current mesh packet wire version.
pub const MESH_PACKET_VERSION: u8 = 1;
/// Maximum payload bytes carried in one mesh packet.
pub const MAX_MESH_PAYLOAD_BYTES: usize = 4_096;
/// Maximum hop limit accepted from the wire.
pub const MAX_MESH_HOP_LIMIT: u8 = 32;
/// Fixed header bytes before the payload.
const HEADER_BYTES: usize = 1 + 1 + ENDPOINT_ID_BYTES + ENDPOINT_ID_BYTES + 1 + 8 + 2;

/// Mesh packet type.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketKind {
    /// Endpoint announcement and route advertisement.
    Announce,
    /// Request a path to a destination.
    PathRequest,
    /// Response to a path request.
    PathResponse,
    /// Opaque application data.
    Data,
    /// Opaque link-control or link-data payload.
    Link,
}

impl PacketKind {
    /// Returns the stable wire tag.
    #[must_use]
    pub const fn to_u8(self) -> u8 {
        match self {
            Self::Announce => 1,
            Self::PathRequest => 2,
            Self::PathResponse => 3,
            Self::Data => 4,
            Self::Link => 5,
        }
    }

    /// Parses a wire tag strictly.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding error for an unknown tag.
    pub const fn from_u8(tag: u8) -> Result<Self, MeshError> {
        match tag {
            1 => Ok(Self::Announce),
            2 => Ok(Self::PathRequest),
            3 => Ok(Self::PathResponse),
            4 => Ok(Self::Data),
            5 => Ok(Self::Link),
            _ => Err(MeshError::InvalidEncoding("unknown packet kind")),
        }
    }
}

/// One mesh packet with an opaque application or link payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshPacket {
    /// Packet kind.
    pub kind: PacketKind,
    /// Originating endpoint.
    pub source: EndpointId,
    /// Final destination endpoint or [`broadcast_endpoint`].
    pub destination: EndpointId,
    /// Remaining forwarding hops; zero means the packet must not be forwarded.
    pub hop_limit: u8,
    /// Per-source monotonic sequence used for duplicate suppression.
    pub sequence: u64,
    /// Opaque payload.
    pub payload: Vec<u8>,
}

/// Returns the all-ones broadcast endpoint identifier.
#[must_use]
pub const fn broadcast_endpoint() -> EndpointId {
    EndpointId::from_bytes([0xff; ENDPOINT_ID_BYTES])
}

impl MeshPacket {
    /// Creates and validates a mesh packet.
    ///
    /// # Errors
    ///
    /// Returns a limit error when the payload, hop limit, or broadcast source
    /// violates mesh bounds.
    pub fn new(
        kind: PacketKind,
        source: EndpointId,
        destination: EndpointId,
        hop_limit: u8,
        sequence: u64,
        payload: Vec<u8>,
    ) -> Result<Self, MeshError> {
        if payload.len() > MAX_MESH_PAYLOAD_BYTES {
            return Err(MeshError::LimitExceeded("payload"));
        }
        if hop_limit == 0 || hop_limit > MAX_MESH_HOP_LIMIT {
            return Err(MeshError::LimitExceeded("hop limit"));
        }
        if source == broadcast_endpoint() {
            return Err(MeshError::InvalidEncoding("broadcast source"));
        }
        Ok(Self {
            kind,
            source,
            destination,
            hop_limit,
            sequence,
            payload,
        })
    }

    /// Decrements the hop limit for forwarding.
    ///
    /// # Errors
    ///
    /// Returns a limit error when no hop remains.
    pub fn forwarded(&self) -> Result<Self, MeshError> {
        let next_hop_limit = self.decremented_hop_limit()?;
        Ok(Self {
            kind: self.kind,
            source: self.source,
            destination: self.destination,
            hop_limit: next_hop_limit,
            sequence: self.sequence,
            payload: self.payload.clone(),
        })
    }

    /// Decrements the hop limit in place for forwarding without cloning the
    /// payload.
    ///
    /// # Errors
    ///
    /// Returns a limit error when no hop remains.
    pub fn into_forwarded(mut self) -> Result<Self, MeshError> {
        self.hop_limit = self.decremented_hop_limit()?;
        Ok(self)
    }

    /// Computes the forwarded hop limit or reports exhaustion.
    fn decremented_hop_limit(&self) -> Result<u8, MeshError> {
        let next_hop_limit = self
            .hop_limit
            .checked_sub(1)
            .ok_or(MeshError::LimitExceeded("hop limit"))?;
        if next_hop_limit == 0 {
            return Err(MeshError::LimitExceeded("hop limit"));
        }
        Ok(next_hop_limit)
    }

    /// Encodes the packet canonically.
    ///
    /// # Errors
    ///
    /// Returns a limit error when the payload exceeds the packet budget.
    pub fn encode(&self) -> Result<Vec<u8>, MeshError> {
        if self.payload.len() > MAX_MESH_PAYLOAD_BYTES {
            return Err(MeshError::LimitExceeded("payload"));
        }
        if self.hop_limit == 0 || self.hop_limit > MAX_MESH_HOP_LIMIT {
            return Err(MeshError::LimitExceeded("hop limit"));
        }
        let payload_length =
            u16::try_from(self.payload.len()).map_err(|_| MeshError::LimitExceeded("payload"))?;
        let mut out = Vec::with_capacity(HEADER_BYTES.saturating_add(self.payload.len()));
        out.push(MESH_PACKET_VERSION);
        out.push(self.kind.to_u8());
        out.extend_from_slice(self.source.as_bytes());
        out.extend_from_slice(self.destination.as_bytes());
        out.push(self.hop_limit);
        out.extend_from_slice(&self.sequence.to_be_bytes());
        out.extend_from_slice(&payload_length.to_be_bytes());
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a packet strictly, rejecting truncation, trailing bytes, and
    /// oversized payloads.
    ///
    /// # Errors
    ///
    /// Returns an invalid-encoding or limit error for malformed input.
    pub fn decode(bytes: &[u8]) -> Result<Self, MeshError> {
        if bytes.len() < HEADER_BYTES {
            return Err(MeshError::InvalidEncoding("truncated mesh header"));
        }
        if bytes.len() > HEADER_BYTES.saturating_add(MAX_MESH_PAYLOAD_BYTES) {
            return Err(MeshError::LimitExceeded("packet"));
        }
        let version = *bytes
            .first()
            .ok_or(MeshError::InvalidEncoding("missing version"))?;
        if version != MESH_PACKET_VERSION {
            return Err(MeshError::InvalidEncoding("unsupported packet version"));
        }
        let kind = PacketKind::from_u8(
            *bytes
                .get(1)
                .ok_or(MeshError::InvalidEncoding("missing kind"))?,
        )?;
        let source_bytes: [u8; ENDPOINT_ID_BYTES] = bytes
            .get(2..18)
            .ok_or(MeshError::InvalidEncoding("missing source"))?
            .try_into()
            .map_err(|_| MeshError::InvalidEncoding("truncated source"))?;
        let destination_bytes: [u8; ENDPOINT_ID_BYTES] = bytes
            .get(18..34)
            .ok_or(MeshError::InvalidEncoding("missing destination"))?
            .try_into()
            .map_err(|_| MeshError::InvalidEncoding("truncated destination"))?;
        let hop_limit = *bytes
            .get(34)
            .ok_or(MeshError::InvalidEncoding("missing hop limit"))?;
        if hop_limit == 0 || hop_limit > MAX_MESH_HOP_LIMIT {
            return Err(MeshError::LimitExceeded("hop limit"));
        }
        let sequence_bytes: [u8; 8] = bytes
            .get(35..43)
            .ok_or(MeshError::InvalidEncoding("missing sequence"))?
            .try_into()
            .map_err(|_| MeshError::InvalidEncoding("truncated sequence"))?;
        let length_bytes: [u8; 2] = bytes
            .get(43..45)
            .ok_or(MeshError::InvalidEncoding("missing payload length"))?
            .try_into()
            .map_err(|_| MeshError::InvalidEncoding("truncated payload length"))?;
        let payload_length = usize::from(u16::from_be_bytes(length_bytes));
        let payload_bytes = bytes
            .get(45..)
            .ok_or(MeshError::InvalidEncoding("missing payload"))?;
        if payload_bytes.len() != payload_length {
            return Err(MeshError::InvalidEncoding("payload length mismatch"));
        }
        let source = EndpointId::from_bytes(source_bytes);
        if source == broadcast_endpoint() {
            return Err(MeshError::InvalidEncoding("broadcast source"));
        }
        Ok(Self {
            kind,
            source,
            destination: EndpointId::from_bytes(destination_bytes),
            hop_limit,
            sequence: u64::from_be_bytes(sequence_bytes),
            payload: payload_bytes.to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        reason = "packet tests use fixed fixtures and bounded header offsets"
    )]

    use super::*;

    fn endpoint(byte: u8) -> EndpointId {
        EndpointId::from_bytes([byte; ENDPOINT_ID_BYTES])
    }

    #[test]
    fn round_trips_packet() {
        let packet = MeshPacket::new(
            PacketKind::Data,
            endpoint(1),
            endpoint(2),
            8,
            42,
            vec![1_u8, 2, 3],
        )
        .unwrap();
        let bytes = packet.encode().unwrap();
        assert_eq!(MeshPacket::decode(&bytes).unwrap(), packet);
    }

    #[test]
    fn rejects_trailing_oversized_and_zero_hop_packets() {
        let packet =
            MeshPacket::new(PacketKind::Data, endpoint(1), endpoint(2), 1, 1, vec![1_u8]).unwrap();
        let mut bytes = packet.encode().unwrap();
        bytes.push(0);
        assert!(MeshPacket::decode(&bytes).is_err());
        let mut oversized = bytes.clone();
        let oversized_length = u16::try_from(MAX_MESH_PAYLOAD_BYTES.saturating_add(1)).unwrap();
        oversized[43..45].copy_from_slice(&oversized_length.to_be_bytes());
        assert!(MeshPacket::decode(&oversized).is_err());
        assert!(packet.forwarded().is_err());
    }
}
