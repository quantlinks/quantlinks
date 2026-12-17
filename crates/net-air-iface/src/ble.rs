//! BLE length-prefixed GATT frame codec.
#![allow(
    clippy::arithmetic_side_effects,
    reason = "BLE frame length prefix arithmetic is bounded by max frame size"
)]

use alloc::vec::Vec;

use crate::error::IfaceError;

/// Maximum BLE frame payload bytes.
pub const MAX_BLE_FRAME: usize = 512;
/// BLE length prefix bytes.
pub const BLE_LENGTH_PREFIX_LEN: usize = 2;

/// BLE length-prefixed framer (2-byte little-endian length).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BleFramer {
    /// Maximum payload bytes.
    max_frame: usize,
}

impl Default for BleFramer {
    fn default() -> Self {
        Self {
            max_frame: MAX_BLE_FRAME,
        }
    }
}

impl BleFramer {
    /// Creates a BLE framer.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::InvalidConfig`] for zero or oversized limits.
    pub const fn new(max_frame: usize) -> Result<Self, IfaceError> {
        if max_frame == 0 || max_frame > MAX_BLE_FRAME {
            return Err(IfaceError::InvalidConfig(
                "BLE max frame must be in 1..=512",
            ));
        }
        Ok(Self { max_frame })
    }

    /// Encodes payload with a 2-byte little-endian length prefix.
    ///
    /// # Errors
    ///
    /// Returns [`IfaceError::FrameTooLarge`] if payload exceeds the limit.
    pub fn encode(&self, payload: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if payload.len() > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        let len = u16::try_from(payload.len()).map_err(|_| IfaceError::FrameTooLarge)?;
        let mut out = Vec::with_capacity(payload.len().saturating_add(BLE_LENGTH_PREFIX_LEN));
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(payload);
        Ok(out)
    }

    /// Decodes a BLE frame strictly.
    ///
    /// # Errors
    ///
    /// Returns encoding or frame-size errors for malformed input.
    pub fn decode(&self, wire: &[u8]) -> Result<Vec<u8>, IfaceError> {
        if wire.len() < BLE_LENGTH_PREFIX_LEN {
            return Err(IfaceError::InvalidEncoding("truncated BLE length prefix"));
        }
        let len_bytes: [u8; 2] = wire
            .get(..BLE_LENGTH_PREFIX_LEN)
            .ok_or(IfaceError::InvalidEncoding("truncated BLE length prefix"))?
            .try_into()
            .map_err(|_| IfaceError::InvalidEncoding("truncated BLE length prefix"))?;
        let len = usize::from(u16::from_le_bytes(len_bytes));
        if len > self.max_frame {
            return Err(IfaceError::FrameTooLarge);
        }
        if wire.len() != BLE_LENGTH_PREFIX_LEN.saturating_add(len) {
            return Err(IfaceError::InvalidEncoding(
                "BLE frame length does not match prefix",
            ));
        }
        Ok(wire
            .get(BLE_LENGTH_PREFIX_LEN..)
            .ok_or(IfaceError::InvalidEncoding("truncated BLE payload"))?
            .to_vec())
    }
}
