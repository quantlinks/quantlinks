//! HDLC-like flag/escape framing with CRC-16 for serial and `RNode` paths.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "HDLC frame capacity and escapes are bounded by validated max frame limits"
)]

use alloc::vec::Vec;

use crate::crc::crc16_ccitt;
use crate::error::IfaceError;

/// HDLC flag delimiter.
pub const HDLC_FLAG: u8 = 0x7E;
/// HDLC escape byte.
pub const HDLC_ESC: u8 = 0x7D;
/// HDLC escape XOR mask.
pub const HDLC_XOR: u8 = 0x20;
/// Maximum HDLC payload bytes.
pub const MAX_HDLC_FRAME: usize = 4_096;

/// HDLC framer appending/verifying a CRC-16 and escaping flag/escape bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HdlcFramer {
    /// Maximum payload bytes (excluding CRC).
    max_frame: usize,
}

impl Default for HdlcFramer {
    fn default() -> Self {
        Self::new(MAX_HDLC_FRAME).unwrap_or(Self { max_frame: 1 })
    }
}

impl HdlcFramer {
    /// Creates an HDLC framer.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for zero or oversized limits.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        if max_frame == 0 || max_frame > MAX_HDLC_FRAME {
            return Err(IfaceError::InvalidConfig(
                "HDLC max frame must be in 1..=4096",
            ));
        }
        Ok(Self { max_frame })
    }

    /// Encodes payload + CRC-16 with flag delimiters and escaping.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if payload exceeds the limit.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if payload.len() > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let crc = crc16_ccitt(payload);
        let mut raw = Vec::with_capacity(payload.len().saturating_add(2));
        raw.extend_from_slice(payload);
        raw.extend_from_slice(&crc.to_be_bytes());
        let mut out = Vec::with_capacity(raw.len().saturating_add(2));
        out.push(HDLC_FLAG);
        for byte in raw {
            if byte == HDLC_FLAG || byte == HDLC_ESC {
                out.push(HDLC_ESC);
                out.push(byte ^ HDLC_XOR);
            } else {
                out.push(byte);
            }
        }
        out.push(HDLC_FLAG);
        Ok(out)
    }

    /// Decodes an HDLC frame strictly and verifies CRC-16.
    ///
    /// # Errors
    ///
    /// Returns escaping/encoding/CRC/size errors.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if wire.len() < 4 || wire.first() != Some(&HDLC_FLAG) || wire.last() != Some(&HDLC_FLAG) {
            return Err(IfaceError::InvalidEncoding(
                "HDLC frame must start and end with flag",
            ));
        }
        let body = wire
            .get(1..wire.len().saturating_sub(1))
            .ok_or(IfaceError::InvalidEncoding("truncated HDLC frame"))?;
        let mut unescaped = Vec::new();
        let mut escaped = false;
        for byte in body {
            if escaped {
                if *byte == HDLC_FLAG {
                    return Err(IfaceError::Escaping("flag inside HDLC escape sequence"));
                }
                unescaped.push(byte ^ HDLC_XOR);
                escaped = false;
            } else if *byte == HDLC_ESC {
                escaped = true;
            } else if *byte == HDLC_FLAG {
                return Err(IfaceError::Escaping("unescaped flag inside HDLC frame"));
            } else {
                unescaped.push(*byte);
            }
        }
        if escaped {
            return Err(IfaceError::Escaping("dangling HDLC escape byte"));
        }
        if unescaped.len() < 2 {
            return Err(IfaceError::InvalidEncoding("HDLC frame missing CRC"));
        }
        let payload_len = unescaped.len().saturating_sub(2);
        if payload_len > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let payload = unescaped
            .get(..payload_len)
            .ok_or(IfaceError::InvalidEncoding("truncated HDLC payload"))?;
        let crc_bytes: [u8; 2] = unescaped
            .get(payload_len..)
            .ok_or(IfaceError::InvalidEncoding("truncated HDLC CRC"))?
            .try_into()
            .map_err(|_| IfaceError::InvalidEncoding("truncated HDLC CRC"))?;
        let expected = u16::from_be_bytes(crc_bytes);
        if crc16_ccitt(payload) != expected {
            return Err(IfaceError::CrcMismatch);
        }
        Ok(payload.to_vec())
    }
}
